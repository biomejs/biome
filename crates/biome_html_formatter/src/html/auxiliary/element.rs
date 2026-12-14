use crate::html::lists::element_list::{FormatHtmlElementListOptions, HtmlChildListLayout};
use crate::utils::css_display::{CssDisplay, get_css_display_from_tag};
use crate::utils::markdown::starts_markdown_block;
use crate::utils::metadata::{get_css_whitespace, get_element_css_display};
use crate::verbatim::{
    FormatHtmlVerbatimElementChildren, format_html_leading_comments,
    format_html_leading_comments_for_block,
};
use crate::{html::lists::element_list::FormatHtmlElementList, prelude::*};
use biome_formatter::{CstFormatContext, FormatRefWithRule, FormatRuleWithOptions, write};
use biome_html_syntax::{
    AnyHtmlContent, AnyHtmlElement, AnyHtmlTagName, HtmlElement, HtmlElementFields,
    HtmlElementList, HtmlRoot, HtmlSelfClosingElement,
    HtmlSyntaxKind::{
        self, AUDIO_KW, BODY_KW, HEAD_KW, HTML_KW, OBJECT_KW, OL_KW, SCRIPT_KW, SELECT_KW,
        STYLE_KW, TEMPLATE_KW, UL_KW, VIDEO_KW,
    },
    HtmlSyntaxToken, inner_string_text,
};
use biome_parser::{TokenSet, token_set};

use super::{
    closing_element::{FormatHtmlClosingElement, FormatHtmlClosingElementOptions},
    opening_element::{FormatHtmlOpeningElement, FormatHtmlOpeningElementOptions},
};

/// Whether the content of `tag_name` has to be printed exactly as it appears in the source.
///
/// Returns true for `script` and `style` because they hold an embedded language, and
/// for any tag that has a `white-space` value that preserves content, as defined by
/// browser user-agent CSS.
///
/// See also: <https://developer.mozilla.org/en-US/docs/Web/CSS/Reference/Properties/white-space>
fn is_verbatim_tag(tag_name: &AnyHtmlTagName) -> bool {
    matches!(tag_name.tag_name_kind(), Some(SCRIPT_KW | STYLE_KW))
        || get_css_whitespace(tag_name).preserves_content()
}

/// Returns whether the `lang` or `type` attribute of `element` names a language other than
/// HTML, such as `lang="pug"` or `type="text/pug"`.
fn names_another_template_language(element: &HtmlElement) -> bool {
    let names_another_language = |attribute_name: &str, markup: &str| {
        element
            .find_attribute_by_name(attribute_name)
            .and_then(|attribute| {
                attribute
                    .as_html_attribute()?
                    .initializer()?
                    .value()
                    .ok()?
                    .as_html_string()?
                    .value_token()
                    .ok()
            })
            .is_some_and(|token| {
                let value = inner_string_text(&token);
                let value = value.trim();
                !value.is_empty() && !value.eq_ignore_ascii_case(markup)
            })
    };
    names_another_language("lang", "html") || names_another_language("type", "text/html")
}

const STRUCTURAL_FALLBACK_ELEMENTS: TokenSet<HtmlSyntaxKind> =
    token_set!(AUDIO_KW, OBJECT_KW, VIDEO_KW);

const FORCE_BREAK_CHILDREN_ELEMENTS: TokenSet<HtmlSyntaxKind> =
    token_set!(HTML_KW, HEAD_KW, UL_KW, OL_KW, SELECT_KW);

#[derive(Debug, Clone, Default)]
pub(crate) struct FormatHtmlElement {
    /// Whether the closing `>` should be borrowed by an adjacent sibling element.
    /// When true, this element will not print its closing `>`, which will instead
    /// be printed by the next sibling element.
    closing_r_angle_borrowed: bool,
    /// A `>` token borrowed from the previous sibling element's closing tag.
    /// This is printed at the start of this element's opening tag group.
    borrowed_sibling_r_angle: Option<HtmlSyntaxToken>,
    /// Whether comments adjacent to this element are formatted by the containing child list.
    comments_as_children: bool,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct FormatHtmlElementOptions {
    /// Whether the closing `>` should be borrowed by an adjacent sibling element.
    pub closing_r_angle_borrowed: bool,
    /// A `>` token borrowed from the previous sibling element's closing tag.
    pub borrowed_sibling_r_angle: Option<HtmlSyntaxToken>,
    /// Whether comments adjacent to this element are formatted by the containing child list.
    pub comments_as_children: bool,
}

impl FormatRuleWithOptions<HtmlElement> for FormatHtmlElement {
    type Options = FormatHtmlElementOptions;

    fn with_options(mut self, options: Self::Options) -> Self {
        self.closing_r_angle_borrowed = options.closing_r_angle_borrowed;
        self.borrowed_sibling_r_angle = options.borrowed_sibling_r_angle;
        self.comments_as_children = options.comments_as_children;
        self
    }
}

impl FormatNodeRule<HtmlElement> for FormatHtmlElement {
    fn fmt_fields(&self, node: &HtmlElement, f: &mut HtmlFormatter) -> FormatResult<()> {
        let formatted_element = format_with(|f| self.fmt_inner(node, f));

        let surrounding_group_id = f.group_id("element");
        write!(
            f,
            [group(&formatted_element).with_group_id(Some(surrounding_group_id))]
        )?;

        Ok(())
    }

    fn fmt_leading_comments(&self, node: &HtmlElement, f: &mut HtmlFormatter) -> FormatResult<()> {
        if self.comments_as_children {
            // handled by element list formatter
            return Ok(());
        }

        // For block elements, use hard line break after leading comments even if
        // there's no newline in the source. This ensures proper formatting like:
        // <!-- comment -->
        // <div>...</div>
        // Instead of:
        // <!-- comment --> <div>...</div>
        let css_display = node
            .name()
            .as_ref()
            .map_or(CssDisplay::Block, get_css_display_from_tag);

        if css_display.is_block_like() {
            format_html_leading_comments_for_block(node.syntax()).fmt(f)
        } else {
            format_html_leading_comments(node.syntax()).fmt(f)
        }
    }

    fn fmt_trailing_comments(&self, node: &HtmlElement, f: &mut HtmlFormatter) -> FormatResult<()> {
        if self.comments_as_children {
            // handled by element list formatter
            return Ok(());
        }

        // If there is leading whitespace before a leading comment, we need to preserve it because it's probably indentation.
        // See prettier test case: crates/biome_html_formatter/tests/specs/prettier/html/comments/hidden.html
        // The current implementation for `biome_formatter::FormatTrailingComments` actually has a ton of js specific behavior that we don't want in the html formatter.

        let comments = f.context().comments().clone();
        let trailing_comments = comments.trailing_comments(node.syntax());
        for comment in trailing_comments {
            let format_comment = FormatRefWithRule::new(
                comment,
                <HtmlFormatContext as CstFormatContext>::CommentRule::default(),
            );
            match comment.lines_before() {
                0 => {}
                1 => write!(f, [hard_line_break()])?,
                _ => write!(f, [empty_line()])?,
            }
            write!(f, [format_comment])?;
            comment.mark_formatted();
        }

        Ok(())
    }
}

impl FormatHtmlElement {
    fn fmt_inner(&self, node: &HtmlElement, f: &mut HtmlFormatter) -> FormatResult<()> {
        let HtmlElementFields {
            opening_element,
            children,
            closing_element,
        } = node.as_fields();

        let closing_element = closing_element?;
        let opening_element = opening_element?;
        let tag_name = opening_element.name()?;
        let css_display = get_css_display_from_tag(&tag_name);
        let should_force_break_content =
            should_force_break_content(node, tag_name.tag_name_kind(), css_display);
        let is_element_internally_whitespace_sensitive =
            css_display.is_internally_whitespace_sensitive(f);
        let is_root_element_list = node
            .syntax()
            .ancestors()
            // get the third element (index 2)
            // because the first one is Self (`HtmlElement`), 2nd one is the `HtmlElementList`
            // third one is either `HtmlRoot` or another `HtmlElement`
            .nth(2)
            .is_some_and(|ancestor| HtmlRoot::can_cast(ancestor.kind()));
        let tag_name_kind = tag_name.tag_name_kind();
        let is_template_element = tag_name_kind == Some(TEMPLATE_KW);
        // Although audio, video, and object are inline elements, their children describe
        // resources or fallback content and retain their own display layout. Borrowing a tag
        // boundary across a block-like edge child would incorrectly make it hug the parent tag.
        let has_structural_fallback_children =
            tag_name_kind.is_some_and(|kind| STRUCTURAL_FALLBACK_ELEMENTS.contains(kind));
        // Media fallback content and a root template describe document structure rather than
        // phrasing content, so their block-like edge children must remain visually separate
        // from the container tags.
        let preserves_edge_child_layout =
            has_structural_fallback_children || (is_root_element_list && is_template_element);
        // The parser hands us a single `HtmlEmbeddedContent` child whenever it
        // read the content as raw text, which covers the tags below as well as
        // the blocks of a Vue single-file component, whose names are arbitrary.
        let has_embedded_content = children.iter().any(|child| {
            matches!(
                child,
                AnyHtmlElement::AnyHtmlContent(AnyHtmlContent::HtmlEmbeddedContent(_))
            )
        });
        // A Svelte preprocessor replaces such a template with markup before Svelte reads the
        // component, so its content isn't markup, and its indentation can carry meaning, as in
        // Pug.
        let is_preprocessed_template = is_root_element_list
            && is_template_element
            && f.options().file_source().is_svelte()
            && names_another_template_language(node);
        let should_be_verbatim =
            has_embedded_content || is_preprocessed_template || is_verbatim_tag(&tag_name);

        let should_format_embedded_nodes = if f.context().should_delegate_fmt_embedded_nodes() {
            // Only delegate for supported <script> or <style> content
            node.is_supported_script_tag() || node.is_supported_style_tag()
        } else {
            false
        };

        let content_has_leading_whitespace = children
            .syntax()
            .first_token()
            .is_some_and(|tok| tok.has_leading_whitespace_or_newline())
            || opening_element
                .r_angle_token()
                .is_ok_and(|tok| tok.has_trailing_whitespace());
        let content_has_trailing_whitespace = children
            .syntax()
            .last_token()
            .is_some_and(|tok| tok.has_trailing_whitespace())
            || closing_element
                .l_angle_token()
                .is_ok_and(|tok| tok.has_leading_whitespace_or_newline());

        // Check if there is a newline between the opening tag and the first child.
        // This is distinct from `content_has_leading_whitespace` which also matches spaces.
        let content_has_leading_newline = opening_element
            .r_angle_token()
            .is_ok_and(|tok| tok.trailing_trivia().pieces().any(|p| p.is_newline()))
            || children
                .syntax()
                .first_token()
                .is_some_and(|tok| tok.leading_trivia().pieces().any(|p| p.is_newline()));

        let starts_markdown_block = starts_markdown_block(node.syntax(), f);

        let forces_break_children = (starts_markdown_block && content_has_leading_newline)
            || should_force_break_content
            // If `<template>` is at the root level, always force multiline formatting of its children.
            || (is_root_element_list && is_template_element)
            // Elements with a leading newline and direct element children should force
            // multiline unless they mix text with element children. Without a leading
            // newline (e.g. `<span><em>foo</em></span>`), the children stay inline.
            || (content_has_leading_newline
                && has_non_text_child(&children)
                && !has_text_child(&children));

        // "Borrowing" in this context refers to tokens in nodes that would normally be
        // formatted by that node's formatter, but are instead formatted by a sibling
        // formatter. In this case, the opening tag's `>` and the closing tag can be
        // borrowed by the children of the element.
        //
        // This is necessary because of HTML's whitespace sensitivity. As a consequence
        // of this, the formatter must format blocks that look like this (assume a small line width, <20):
        // ```html
        // <span>really long content</span>
        // ```
        // as this, where the content hugs the tags:
        // ```html
        // <span
        //    >really long content</span
        // >
        // ```
        //
        // This formatter is responsible for making the determination of whether or not
        // to borrow, while the child formatters are responsible for actually printing
        // the tokens. `HtmlElementList` prints them if they are borrowed, otherwise
        // they are printed by their original formatter.
        //
        // Elements that force break children (like `select`, `ul`, `ol`, table elements)
        // should NOT borrow tokens because their children are always multiline.
        let should_borrow_opening_r_angle = is_element_internally_whitespace_sensitive
            && !children.is_empty()
            && (!preserves_edge_child_layout
                || children.iter().next().is_none_or(|child| {
                    get_element_css_display(&child).is_externally_whitespace_sensitive(f)
                }))
            && !content_has_leading_whitespace
            && !should_be_verbatim
            && !should_format_embedded_nodes;
        let should_borrow_closing_tag = is_element_internally_whitespace_sensitive
            && !children.is_empty()
            && (!preserves_edge_child_layout
                || children.iter().next_back().is_none_or(|child| {
                    get_element_css_display(&child).is_externally_whitespace_sensitive(f)
                }))
            && !content_has_trailing_whitespace
            && !should_be_verbatim
            && !should_format_embedded_nodes;

        let borrowed_r_angle = if should_borrow_opening_r_angle {
            opening_element.r_angle_token().ok()
        } else {
            None
        };
        let borrowed_closing_tag = if should_borrow_closing_tag {
            Some(closing_element.clone())
        } else {
            None
        };

        let attr_group_id = f.group_id("element-attr-group-id");
        FormatNodeRule::fmt(
            &FormatHtmlOpeningElement::default().with_options(FormatHtmlOpeningElementOptions {
                r_angle_is_borrowed: borrowed_r_angle.is_some(),
                attr_group_id,
                borrowed_sibling_r_angle: self.borrowed_sibling_r_angle.clone(),
                is_single_line: starts_markdown_block,
                verbatim_children: should_be_verbatim && !should_format_embedded_nodes,
            }),
            &opening_element,
            f,
        )?;
        // The order here is important. First, we must check if we can delegate the formatting
        // of embedded nodes, then we check if we should format them verbatim.
        if should_format_embedded_nodes {
            write!(f, [children.format()])?;
        } else if should_be_verbatim {
            write!(
                f,
                [FormatHtmlVerbatimElementChildren {
                    node,
                    preserve_line_endings: has_embedded_content,
                }]
            )?;
        } else {
            // Use BestFitting layout to allow the formatter to choose between
            // flat and expanded versions. The `if_group_breaks`/`if_group_fits_on_line`
            // logic below will handle breaking children when attributes break.
            // The layout is only forced to Multiline when children contain block elements.
            let layout = if forces_break_children {
                HtmlChildListLayout::Multiline
            } else {
                HtmlChildListLayout::BestFitting
            };
            FormatHtmlElementList::default()
                .with_options(FormatHtmlElementListOptions {
                    layout,
                    is_container_whitespace_sensitive: is_element_internally_whitespace_sensitive,
                    borrowed_r_angle,
                    borrowed_closing_tag,
                    opening_tag_group: Some(attr_group_id),
                })
                .fmt(&children, f)?;
        }
        FormatNodeRule::fmt(
            &FormatHtmlClosingElement::default().with_options(FormatHtmlClosingElementOptions {
                tag_borrowed: should_borrow_closing_tag,
                verbatim_children: should_be_verbatim && !should_format_embedded_nodes,
                r_angle_borrowed: self.closing_r_angle_borrowed,
            }),
            &closing_element,
            f,
        )?;

        Ok(())
    }
}

/// Determines if an element should force line breaks between all its children.
///
/// Elements that force break children should NOT borrow tokens because their
/// children are always formatted on multiple lines, not inline.
///
/// This is equivalent to Prettier's `function forceBreakChildren()`.
///
/// Prettier source: src/language-html/utilities/index.js:271-278
fn should_force_break_children(
    tag_name_kind: Option<HtmlSyntaxKind>,
    css_display: CssDisplay,
) -> bool {
    if tag_name_kind.is_some_and(|kind| FORCE_BREAK_CHILDREN_ELEMENTS.contains(kind)) {
        return true;
    }

    // Table-related elements (except table-cell) break children
    css_display.is_table_like() && !matches!(css_display, CssDisplay::TableCell)
}

/// Determines if the content of an element should be forcefully broken into multiple lines.
///
/// This is equivalent to Prettier's `function forceBreakContent()`.
fn should_force_break_content(
    node: &HtmlElement,
    tag_name_kind: Option<HtmlSyntaxKind>,
    css_display: CssDisplay,
) -> bool {
    if should_force_break_children(tag_name_kind, css_display) {
        return true;
    }

    // prettier also considers `<script>` and `<style>` here, but we handle those elsewhere.
    // if its a `<body>` or if the grandchildren contain non-text nodes
    if !node.children().is_empty() && tag_name_kind == Some(BODY_KW)
        || node.children().iter().any(|child| {
            if let Some(element) = child.as_html_element() {
                has_non_text_child(&element.children())
            } else {
                false
            }
        })
    {
        return true;
    }

    // at this point, prettier would do some additional checks related to whitespace sensitivity,
    // but I'm pretty sure we handle that elsewhere. Remains to be seen.

    false
}

fn has_non_text_child(node: &HtmlElementList) -> bool {
    node.iter().any(|child| {
        HtmlElement::can_cast(child.syntax().kind())
            || HtmlSelfClosingElement::can_cast(child.syntax().kind())
    })
}

fn has_text_child(node: &HtmlElementList) -> bool {
    node.iter().any(|child| {
        let AnyHtmlElement::AnyHtmlContent(AnyHtmlContent::HtmlContent(content)) = child else {
            return false;
        };

        content
            .value_token()
            .is_ok_and(|token| !token.text_trimmed().is_empty())
    })
}
