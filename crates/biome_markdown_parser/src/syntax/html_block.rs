//! HTML block parsing for Markdown.
//!
//! HTML content is captured as raw text rather than fully parsed. This keeps
//! the markdown parser simple; full HTML parsing can be added via workspace
//! snippets integration in the future (similar to how `<script>`/`<style>` are
//! handled in the HTML parser).
//!
//! **Note:** Not 100% CommonMark §4.6 compliant. All HTML blocks terminate at
//! blank lines, whereas CommonMark types 1-5 have specific terminators (`-->`, `?>`, etc.).

use crate::lexer::MarkdownReLexContext;
use crate::syntax::MAX_BLOCK_PREFIX_INDENT;
use crate::syntax::quote::{consume_quote_prefix_without_virtual, has_quote_prefix};
use crate::{MarkdownParser, MarkdownSyntaxFeatures};
use biome_markdown_syntax::MarkdownSyntaxKind::*;
use biome_parser::prelude::ParsedSyntax::{self, *};
use biome_parser::{Parser, SyntaxFeature};
use biome_rowan::TextSize;

/// Check if we're at an HTML block (line start, up to 3 spaces indent, then `<`).
pub(crate) fn at_html_block(p: &mut MarkdownParser) -> bool {
    if !p.is_at_line_start() || p.line_start_leading_indent() > MAX_BLOCK_PREFIX_INDENT {
        return false;
    }

    is_html_like_content(p)
}

/// Check if content after `<` looks like HTML (tag, comment, declaration, etc.).
fn is_html_like_content(p: &MarkdownParser) -> bool {
    html_block_kind(p).is_some()
}

#[derive(Clone, Copy)]
enum HtmlBlockKind {
    /// CommonMark HTML block type 1: raw `<script>`, `<pre>`, `<style>`, `<textarea>`.
    Type1(Type1Tag),
    /// CommonMark HTML block type 2: HTML comment (`<!-- ... -->`).
    Type2,
    /// CommonMark HTML block type 3: processing instruction (`<? ... ?>`).
    Type3,
    /// CommonMark HTML block type 4: declaration (`<![A-Z] ... >`).
    Type4,
    /// CommonMark HTML block type 5: CDATA section (`<![CDATA[ ... ]]>`).
    Type5,
    /// CommonMark HTML block type 6: block-level tag (e.g. `<div>`).
    Type6,
    /// CommonMark HTML block type 7: any other tag on its own line.
    Type7,
}

#[derive(Clone, Copy)]
enum Type1Tag {
    /// `<script>` raw HTML block.
    Script,
    /// `<pre>` raw HTML block.
    Pre,
    /// `<style>` raw HTML block.
    Style,
    /// `<textarea>` raw HTML block.
    Textarea,
}

/// Determine HTML block type using raw source to match line-based CommonMark rules.
/// Token lookahead is insufficient here because lexer contexts can split or merge
/// tokens across `<...>` boundaries, and we need the exact line text.
///
/// MDX has no HTML: there, `<` starts JSX.
fn html_block_kind(p: &MarkdownParser) -> Option<HtmlBlockKind> {
    if MarkdownSyntaxFeatures::Mdx.is_supported(p) {
        return None;
    }
    let remaining = p.source_after_current();
    // Skip whitespace trivia that may precede the '<' token
    let remaining = remaining.trim_start_matches([' ', '\t']);
    if !remaining.starts_with('<') {
        return None;
    }

    let after_angle = &remaining[1..];

    // Comment
    if after_angle.starts_with("!--") {
        return Some(HtmlBlockKind::Type2);
    }

    // Processing instruction
    if after_angle.starts_with('?') {
        return Some(HtmlBlockKind::Type3);
    }

    // CDATA
    if after_angle.starts_with("![CDATA[") {
        return Some(HtmlBlockKind::Type5);
    }

    // Declaration: <!LETTER
    if let Some(rest) = after_angle.strip_prefix('!')
        && rest.chars().next().is_some_and(|c| c.is_ascii_uppercase())
    {
        return Some(HtmlBlockKind::Type4);
    }

    let is_closing = after_angle.starts_with('/');
    let tag_name = html_tag_name(after_angle)?;
    if !is_closing && let Some(tag) = type1_tag(tag_name) {
        return Some(HtmlBlockKind::Type1(tag));
    }

    if BLOCK_TAGS.iter().any(|t| t.eq_ignore_ascii_case(tag_name)) {
        return Some(HtmlBlockKind::Type6);
    }

    let line = first_line(remaining);
    if line_has_only_tag(line) {
        Some(HtmlBlockKind::Type7)
    } else {
        None
    }
}

fn html_tag_name(after_angle: &str) -> Option<&str> {
    let tag_start = after_angle.strip_prefix('/').unwrap_or(after_angle);
    let bytes = tag_start.as_bytes();
    let first = *bytes.first()?;
    if !first.is_ascii_alphabetic() {
        return None;
    }

    let tag_end = bytes
        .iter()
        .position(|b| !b.is_ascii_alphanumeric() && *b != b'-')
        .unwrap_or(tag_start.len());
    let tag_name = &tag_start[..tag_end];

    let boundary = tag_start.as_bytes().get(tag_end).copied();
    if matches!(
        boundary,
        None | Some(b' ' | b'\t' | b'\n' | b'\r' | b'\x0c' | b'>' | b'/')
    ) {
        Some(tag_name)
    } else {
        None
    }
}

fn type1_tag(tag_name: &str) -> Option<Type1Tag> {
    if tag_name.eq_ignore_ascii_case("script") {
        Some(Type1Tag::Script)
    } else if tag_name.eq_ignore_ascii_case("pre") {
        Some(Type1Tag::Pre)
    } else if tag_name.eq_ignore_ascii_case("style") {
        Some(Type1Tag::Style)
    } else if tag_name.eq_ignore_ascii_case("textarea") {
        Some(Type1Tag::Textarea)
    } else {
        None
    }
}

fn first_line(text: &str) -> &str {
    text.split_once(['\n', '\r']).map_or(text, |(line, _)| line)
}

/// Check if a line contains only a valid HTML open or close tag (for type 7 HTML blocks).
/// Uses the same validation as inline HTML (CommonMark §6.8) to ensure proper tag structure.
fn line_has_only_tag(line: &str) -> bool {
    let bytes = line.as_bytes();
    if !bytes.starts_with(b"<") {
        return false;
    }

    // Use inline HTML validator which properly checks tag name, attributes, etc.
    let Some(html_len) = super::inline::is_inline_html(line) else {
        return false;
    };

    // After the tag, only whitespace is allowed
    line[html_len..].chars().all(|c| c == ' ' || c == '\t')
}

/// Block-level tags that can interrupt paragraphs.
const BLOCK_TAGS: &[&str] = &[
    "address",
    "article",
    "aside",
    "base",
    "basefont",
    "blockquote",
    "body",
    "caption",
    "center",
    "col",
    "colgroup",
    "dd",
    "details",
    "dialog",
    "dir",
    "div",
    "dl",
    "dt",
    "fieldset",
    "figcaption",
    "figure",
    "footer",
    "form",
    "frame",
    "frameset",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "head",
    "header",
    "hr",
    "html",
    "iframe",
    "legend",
    "li",
    "link",
    "main",
    "menu",
    "menuitem",
    "nav",
    "noframes",
    "ol",
    "optgroup",
    "option",
    "p",
    "param",
    "search",
    "section",
    "summary",
    "table",
    "tbody",
    "td",
    "tfoot",
    "th",
    "thead",
    "title",
    "tr",
    "track",
    "ul",
];

/// Only block-level HTML and special constructs interrupt paragraphs.
pub(crate) fn at_html_block_interrupt(p: &mut MarkdownParser) -> bool {
    if p.line_start_leading_indent() > MAX_BLOCK_PREFIX_INDENT {
        return false;
    }

    let Some(kind) = html_block_kind(p) else {
        return false;
    };

    matches!(
        kind,
        HtmlBlockKind::Type1 { .. }
            | HtmlBlockKind::Type2
            | HtmlBlockKind::Type3
            | HtmlBlockKind::Type4
            | HtmlBlockKind::Type5
            | HtmlBlockKind::Type6
    )
}

/// Parse HTML block as raw text until blank line.
pub(crate) fn parse_html_block(p: &mut MarkdownParser) -> ParsedSyntax {
    let m = p.start();
    // `at_html_block` has already limited the indentation to three columns,
    // expanding tabs to tab stops. `emit_line_indent` counts every tab as four
    // columns, so it would leave a tab after `> ` unconsumed.
    if p.is_at_line_start() {
        let indent_bytes = p
            .source_after_current()
            .bytes()
            .take_while(|byte| matches!(byte, b' ' | b'\t'))
            .count();
        p.parse_indent_token_list_bytes(indent_bytes);
    } else {
        p.parse_indent_token_list(0);
    }

    if !p.at(L_ANGLE) {
        m.abandon(p);
        return Absent;
    }

    let Some(kind) = html_block_kind(p) else {
        m.abandon(p);
        return Absent;
    };

    let terminator = match kind {
        HtmlBlockKind::Type1(Type1Tag::Script) => Some(("</script>", true)),
        HtmlBlockKind::Type1(Type1Tag::Pre) => Some(("</pre>", true)),
        HtmlBlockKind::Type1(Type1Tag::Style) => Some(("</style>", true)),
        HtmlBlockKind::Type1(Type1Tag::Textarea) => Some(("</textarea>", true)),
        HtmlBlockKind::Type2 => Some(("-->", false)),
        HtmlBlockKind::Type3 => Some(("?>", false)),
        HtmlBlockKind::Type4 => Some((">", false)),
        HtmlBlockKind::Type5 => Some(("]]>", false)),
        HtmlBlockKind::Type6 | HtmlBlockKind::Type7 => None,
    };

    // Measure where the content ends, then store the whole content in a
    // single MD_HTML_LITERAL token — whitespace, inner newlines, and
    // container prefixes included. The newline that terminates the block's last line stays
    // outside the literal.
    let end = p.lookahead(|p| match terminator {
        Some((needle, case_insensitive)) => advance_until_terminator(p, needle, case_insensitive),
        None => advance_until_blank_line(p),
    });

    let content_m = p.start();
    p.re_lex_span(end, MD_HTML_LITERAL);
    p.source_mut().record_html_comment_trivia();
    p.bump(MD_HTML_LITERAL);
    content_m.complete(p, MD_HTML_CONTENT);

    let block = m.complete(p, MD_HTML_BLOCK);

    // The newline that terminates the block's last line follows the block as
    // its own newline node. Blank lines after it are further newline blocks.
    if p.at(NEWLINE) {
        let newline_m = p.start();
        p.bump(NEWLINE);
        newline_m.complete(p, MD_NEWLINE);
    }

    Present(block)
}

/// Advance past HTML block content that ends before a blank line, without
/// producing nodes. Runs inside a lookahead to measure the content end.
///
/// Returns the end offset of the content: the position after the last
/// content line, excluding the newline that terminates it.
fn advance_until_blank_line(p: &mut MarkdownParser) -> TextSize {
    let start = p.cur_range().start();
    let mut end = start;

    while !p.at(EOF) {
        if p.at(NEWLINE) {
            if p.is_at_blank_line() {
                break;
            }
            // Consume the newline first, then check if the next line exits the container
            p.bump_any();
            if at_container_boundary(p) {
                break;
            }
            skip_container_prefixes(p);
            continue;
        }

        // For non-newline tokens, check container boundary (handles virtual line start).
        // The block's first token is content even when indentation before it
        // was consumed after the container prefixes.
        if p.cur_range().start() != start && at_container_boundary(p) {
            break;
        }

        // Content is literal text: consume the whole rest of the line at once.
        p.re_lex(MarkdownReLexContext::CodeInfoString);
        p.bump_any();
        end = p.cur_range().start();
    }

    end
}

/// Advance past HTML block content that ends on the line containing
/// `terminator`, without producing nodes. Runs inside a lookahead to
/// measure the content end.
///
/// Returns the end offset of the content: the position after the line
/// containing the terminator, excluding the newline that terminates it.
fn advance_until_terminator(
    p: &mut MarkdownParser,
    terminator: &str,
    case_insensitive: bool,
) -> TextSize {
    let mut end = p.cur_range().start();

    while !p.at(EOF) {
        if p.at(NEWLINE) {
            p.bump_any();
            // Check container boundary after consuming newline
            if at_container_boundary(p) {
                break;
            }
            skip_container_prefixes(p);
            continue;
        }

        // Content is literal text: consume the whole rest of the line at once.
        p.re_lex(MarkdownReLexContext::CodeInfoString);
        let has_terminator = line_contains(p.cur_text(), terminator, case_insensitive);
        p.bump_any();
        end = p.cur_range().start();
        if has_terminator {
            break;
        }
    }

    end
}

fn line_contains(line: &str, needle: &str, case_insensitive: bool) -> bool {
    if !case_insensitive {
        return line.contains(needle);
    }

    let hay = line.as_bytes();
    let needle = needle.as_bytes();
    if needle.is_empty() || hay.len() < needle.len() {
        return false;
    }

    for i in 0..=hay.len() - needle.len() {
        if hay[i..i + needle.len()]
            .iter()
            .zip(needle.iter())
            .all(|(a, b)| a.eq_ignore_ascii_case(b))
        {
            return true;
        }
    }

    false
}

fn skip_container_prefixes(p: &mut MarkdownParser) {
    let quote_depth = p.state().block_quote_depth;
    if quote_depth > 0 && consume_quote_prefix_without_virtual(p, quote_depth) {
        p.state_mut().virtual_line_start = Some(p.cur_range().start());
    }

    let required_indent = p.state().list_item_required_indent;
    if required_indent > 0 {
        p.emit_indent_tokens(required_indent);
        p.state_mut().virtual_line_start = Some(p.cur_range().start());
    }
}

fn at_container_boundary(p: &mut MarkdownParser) -> bool {
    let quote_depth = p.state().block_quote_depth;
    if quote_depth > 0 && p.is_at_line_start() && !has_quote_prefix(p, quote_depth) {
        // Skip if at virtual line start — the quote prefix was already consumed
        // by the container parser that set this virtual start position.
        if p.state()
            .virtual_line_start
            .is_none_or(|vls| vls != p.cur_range().start())
        {
            return true;
        }
    }

    let required_indent = p.state().list_item_required_indent;
    if required_indent > 0 && p.is_at_line_start() {
        // Skip if at virtual line start — the list indent was already
        // consumed by check_continuation_indent.
        if p.state()
            .virtual_line_start
            .is_none_or(|vls| vls != p.cur_range().start())
        {
            let indent = p.line_start_leading_indent();
            if indent < required_indent {
                return true;
            }
        }
    }

    false
}
