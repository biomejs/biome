use biome_js_syntax::{
    JsStringLiteralExpression, JsSyntaxNode, JsTemplateChunkElement, JsTemplateElement,
};
use biome_rowan::{AstNode, NodeCache, TextRange, TextSize, TokenText};
use biome_tailwind_logic::syntax_service::TailwindSyntax;
use biome_tailwind_logic::tailwind_v4::TailwindDesignSystem;
use biome_tailwind_logic::use_tailwind_sorted_classes::sort_class_list;
use biome_tailwind_parser::parse_tailwind_with_options;

use crate::tailwind::{AnyTailwindClassString, concatenated_edges};

/// Sorts the classes of the queried class string. Returns `None` when the
/// classes can't be parsed.
pub(crate) fn sort_classes(
    query: &TailwindSyntax<AnyTailwindClassString>,
    class_name: &TokenText,
    template_literal_space_context: Option<&TemplateLiteralSpaceContext>,
    design: &TailwindDesignSystem,
) -> Option<String> {
    let template = template_literal_space_context.copied().unwrap_or_default();
    let (ignore_prefix, ignore_postfix) = template.get_ignore_flags();

    let mut result = if ignore_prefix || ignore_postfix {
        // A class glued to an interpolation can be a fragment, such as `bg-` in
        // `` `bg-${color}` ``, so it stays in place and only the classes between
        // the glued ones are parsed and sorted.
        let mut classes = class_name.split_ascii_whitespace();
        let prefix = if ignore_prefix { classes.next() } else { None };
        let postfix = if ignore_postfix {
            classes.next_back()
        } else {
            None
        };
        let middle = classes.collect::<Vec<_>>().join(" ");
        let parse = parse_tailwind_with_options(
            &middle,
            &mut NodeCache::default(),
            design.parser_options(),
        );
        if parse.has_errors() {
            return None;
        }
        let sorted_middle = sort_class_list(&parse.tree(), design);
        prefix
            .into_iter()
            .chain((!sorted_middle.is_empty()).then_some(sorted_middle.as_str()))
            .chain(postfix)
            .collect::<Vec<_>>()
            .join(" ")
    } else {
        if query.tailwind_has_errors() {
            return None;
        }
        sort_class_list(&query.tailwind_root(), design)
    };

    // A space next to another operand or interpolation can separate two classes.
    let (leading_space, trailing_space) = edge_whitespace(class_name);
    if !result.is_empty() && (leading_space || trailing_space) {
        let (leading, trailing) = concatenated_edges(query.node());
        if leading_space && (leading || template.prefix_is_var) {
            result.insert(0, ' ');
        }
        if trailing_space && (trailing || template.postfix_is_var) {
            result.push(' ');
        }
    }

    Some(result)
}

fn edge_whitespace(value: &str) -> (bool, bool) {
    let bytes = value.as_bytes();
    (
        bytes.first().is_some_and(u8::is_ascii_whitespace),
        bytes.last().is_some_and(u8::is_ascii_whitespace),
    )
}

// Get the range of the class name to be sorted.
pub fn get_sort_class_name_range(
    class_name: &TokenText,
    range: &TextRange,
    template_literal_space_context: &Option<TemplateLiteralSpaceContext>,
) -> Option<TextRange> {
    let mut class_iter = class_name.split_ascii_whitespace();
    let first_class_len = class_iter.next().map_or(0, |s| s.len()) as u32;
    let last_class_len = class_iter.next_back().map_or(0, |s| s.len()) as u32;

    let (ignore_prefix, ignore_postfix) = template_literal_space_context
        .as_ref()
        .map_or((false, false), |ctx| ctx.get_ignore_flags());
    let offset_prefix = if ignore_prefix { first_class_len } else { 0 };
    let offset_postfix = if ignore_postfix { last_class_len } else { 0 };

    let start = range.start() + TextSize::from(offset_prefix);
    let end = range.end() - TextSize::from(offset_postfix);

    if end < start {
        return None;
    }

    Some(TextRange::new(start, end))
}

#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct TemplateLiteralSpaceContext {
    pub(crate) prefix_is_var: bool,
    pub(crate) postfix_is_var: bool,
    pub(crate) leading_space: bool,
    pub(crate) trailing_space: bool,
}

impl TemplateLiteralSpaceContext {
    pub(crate) fn from_chunk(chunk: &JsTemplateChunkElement) -> Option<Self> {
        let token = chunk.template_chunk_token().ok()?;
        let value = token.text_trimmed();
        if value.trim_ascii().is_empty() {
            return None;
        }

        let syntax = chunk.syntax();
        let prefix_is_var = syntax
            .prev_sibling()
            .is_some_and(|s| JsTemplateElement::can_cast(s.kind()));
        let postfix_is_var = syntax
            .next_sibling()
            .is_some_and(|s| JsTemplateElement::can_cast(s.kind()));

        let (leading_space, trailing_space) = edge_whitespace(value);
        Some(Self {
            prefix_is_var,
            postfix_is_var,
            leading_space,
            trailing_space,
        })
    }

    pub(crate) fn from_string_literal(string_literal: &JsStringLiteralExpression) -> Option<Self> {
        let value = string_literal.inner_string_text().ok()?;
        let value = value.text();
        if value.trim().is_empty() {
            return None;
        }

        let template_element = string_literal
            .syntax()
            .ancestors()
            .find_map(JsTemplateElement::cast)?;
        let syntax = template_element.syntax();

        let prefix_is_var = syntax
            .prev_sibling()
            .is_some_and(Self::needs_leading_boundary_protection);
        let postfix_is_var = syntax
            .next_sibling()
            .is_some_and(Self::needs_trailing_boundary_protection);

        if !prefix_is_var && !postfix_is_var {
            return None;
        }

        Some(Self {
            prefix_is_var,
            postfix_is_var,
            leading_space: value.starts_with(' '),
            trailing_space: value.ends_with(' '),
        })
    }

    fn needs_leading_boundary_protection(sibling: JsSyntaxNode) -> bool {
        if JsTemplateElement::can_cast(sibling.kind()) {
            return true;
        }

        JsTemplateChunkElement::cast(sibling).is_some_and(|chunk| {
            chunk.template_chunk_token().is_ok_and(|token| {
                let value = token.text_trimmed();
                if value.is_empty() {
                    return chunk
                        .syntax()
                        .prev_sibling()
                        .is_some_and(|sibling| JsTemplateElement::can_cast(sibling.kind()));
                }
                !value.ends_with(' ')
            })
        })
    }

    fn needs_trailing_boundary_protection(sibling: JsSyntaxNode) -> bool {
        if JsTemplateElement::can_cast(sibling.kind()) {
            return true;
        }

        JsTemplateChunkElement::cast(sibling).is_some_and(|chunk| {
            chunk.template_chunk_token().is_ok_and(|token| {
                let value = token.text_trimmed();
                if value.is_empty() {
                    return chunk
                        .syntax()
                        .next_sibling()
                        .is_some_and(|sibling| JsTemplateElement::can_cast(sibling.kind()));
                }
                !value.starts_with(' ')
            })
        })
    }

    /// Skip first class from sorting when it's connected to a variable: `${var}px-2 m-4`
    #[inline]
    pub(crate) fn ignore_prefix(&self) -> bool {
        self.prefix_is_var && !self.leading_space
    }
    /// Skip last class from sorting when it's connected to a variable: `p-2 m-4${var}`
    #[inline]
    pub(crate) fn ignore_postfix(&self) -> bool {
        self.postfix_is_var && !self.trailing_space
    }

    /// Returns (ignore_prefix, ignore_postfix) for sorting
    #[inline]
    pub(crate) fn get_ignore_flags(&self) -> (bool, bool) {
        (self.ignore_prefix(), self.ignore_postfix())
    }
}

/// Returns the template space context for the given node
pub(crate) fn get_template_literal_space_context(
    node: &AnyTailwindClassString,
) -> Option<TemplateLiteralSpaceContext> {
    match node {
        AnyTailwindClassString::JsStringLiteralExpression(string_literal) => {
            TemplateLiteralSpaceContext::from_string_literal(string_literal)
        }
        AnyTailwindClassString::JsTemplateChunkElement(chunk) => {
            TemplateLiteralSpaceContext::from_chunk(chunk)
        }
        _ => None,
    }
}
