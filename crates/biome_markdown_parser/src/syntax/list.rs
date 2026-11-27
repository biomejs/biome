//! List parsing for Markdown (CommonMark §5.2-5.3).
//!
//! Supports bullet lists (`-`, `*`, `+`) and ordered lists (`1.`, `2.`, etc.).
//! Also supports multi-line list items via continuation lines and nested lists.
//!
//! # CommonMark Specification References
//!
//! - **§5.2 List items**: A list item is a sequence of blocks that belong to a
//!   single list marker. Items can span multiple lines with proper indentation.
//! - **§5.3 Lists**: A list is a sequence of list items of the same type (bullet
//!   or ordered) that are not separated by blank lines (tight) or are (loose).
//!
//! ## Bullet List Markers (§5.2)
//! - `-` (hyphen-minus)
//! - `*` (asterisk)
//! - `+` (plus sign)
//!
//! ## Ordered List Markers (§5.2)
//! - `1.` through `999999999.` (1-9 digits followed by `.`)
//! - `1)` through `999999999)` (1-9 digits followed by `)`)
//!
//! ## Depth Limits
//!
//! To prevent stack overflow from pathological input (deeply nested lists),
//! nesting depth is limited by `MarkdownParserOptions::max_nesting_depth`
//! (default: 100). Deeper nesting emits a diagnostic and treats additional
//! list markers as content.
//!
//! ## Current Limitations
//!
//! - **List interruption rules**: Some constructs can interrupt lists; not all
//!   rules from CommonMark are implemented.

use biome_markdown_syntax::T;
use biome_markdown_syntax::kind::MarkdownSyntaxKind::{self, *};
use biome_parser::parse_lists::ParseNodeList;
use biome_parser::parse_recovery::{ParseRecoveryTokenSet, RecoveryResult};
use biome_parser::prelude::ParsedSyntax::{self, *};
use biome_parser::prelude::{CompletedMarker, Marker, ParseDiagnostic, TokenSet};
use biome_parser::{Parser, SyntaxFeature, token_set};
use biome_unicode_table::{
    Dispatch::{BTO, DIG, HAS, IDT, LSS, MIN, MOR, MUL, PLS, TLD, TPL, ZER},
    lookup_byte,
};

use crate::lexer::MarkdownReLexContext;
use crate::parser::OpenListItem;
use crate::syntax::fenced_code_block::parse_fenced_code_block;
use crate::syntax::header::parse_header;
use crate::syntax::html_block::{at_html_block, parse_html_block};
use crate::syntax::link_block::{at_link_block, at_link_block_start, parse_link_block};
use crate::syntax::parse_error::list_nesting_too_deep;
use crate::syntax::quote::{
    at_quote_indented_code_start, consume_quote_prefix, consume_quote_prefix_without_virtual,
    emit_optional_marker_space, has_quote_prefix, line_has_quote_prefix_at_current, open_quote,
    parse_quote_block_list, parse_quote_in_container,
};
use crate::syntax::thematic_break_block::parse_thematic_break_block;
use crate::syntax::with_virtual_line_start;
use crate::syntax::{
    INDENT_CODE_BLOCK_SPACES, MAX_BLOCK_PREFIX_INDENT, MAX_ORDERED_LIST_MARKER_DIGITS,
    MIN_FENCE_RUN_LENGTH, MIN_THEMATIC_BREAK_RUN, TAB_STOP_SPACES, at_block_interrupt,
    at_indent_code_block, first_non_indent_byte, is_paragraph_like, is_whitespace_only,
    parse_empty_paragraph,
};
use crate::syntax::{parse_any_block_with_indent_code_policy, parse_paragraph};
use crate::{MarkdownParser, MarkdownSyntaxFeatures};
use biome_rowan::{TextRange, TextSize};
use std::rc::Rc;

/// Tokens that start a new block (used for recovery)
const BLOCK_RECOVERY_SET: TokenSet<MarkdownSyntaxKind> = token_set![
    T![-],
    T![*],
    T![+],
    T![>],
    T![#],
    TRIPLE_BACKTICK,
    TRIPLE_TILDE,
    MD_ORDERED_LIST_MARKER
];
/// Compute the marker indent for list parsing.
///
/// For normal cases, this returns the leading whitespace count from
/// `line_start_leading_indent()`. For virtual line start cases (nested list
/// detection), we compute the actual column position from the source text
/// to ensure correct indented code block detection in nested lists.
///
/// Raw source scan is required because leading whitespace may be consumed
/// as trivia during list parsing, so token-based lookahead loses the true
/// column needed for CommonMark's indent rules.
fn compute_marker_indent(p: &MarkdownParser) -> usize {
    if p.state().virtual_line_start == Some(p.cur_range().start()) {
        // Quote prefixes set the column origin; continuation indentation may
        // already have been consumed before the marker.
        if p.state().block_quote_depth > 0 {
            return if super::quote::line_has_quote_prefix_at_current(p, p.state().block_quote_depth)
            {
                super::real_line_indent_from_source(p).max(p.line_start_leading_indent())
            } else {
                p.line_start_leading_indent()
            };
        }

        let source = p.source().source_text();
        let pos: usize = p.cur_range().start().into();

        // Find the start of the current line
        let line_start = source[..pos].rfind('\n').map_or(0, |i| i + 1);

        // Whether the line's leading whitespace (the run before the first
        // non-whitespace character) contains a tab. This is true both when the
        // tab sits before the cursor and when it is the current token itself.
        let leading_has_tab = source[line_start..]
            .chars()
            .take_while(|c| matches!(c, ' ' | '\t'))
            .any(|c| c == '\t');

        if !leading_has_tab {
            // Pure-space indentation: keep the original behavior. When the
            // current token still carries the pre-marker indentation, measure
            // to the first non-whitespace via the standard helper; otherwise
            // count characters up to the cursor (no tabs means each one
            // advances the column by one).
            if p.at(MD_TEXTUAL_LITERAL) && is_whitespace_only(p.cur_text()) {
                return p.line_start_leading_indent();
            }
            return source[line_start..pos].chars().count();
        }

        // Leading whitespace contains a tab: compute the marker column across
        // the full run, because part of the whitespace may already be consumed
        // as trivia. For ` \t- foo`, the tab expands to column 4 regardless of
        // the consumed space, so the marker indent is 4, not 1.
        let mut column = 0;
        for c in source[line_start..].chars() {
            match c {
                '\t' => column += TAB_STOP_SPACES - (column % TAB_STOP_SPACES),
                ' ' => column += 1,
                _ => break,
            }
        }
        column
    } else {
        // Normal case: use the standard leading indent count
        p.source().line_start_leading_indent()
    }
}

/// Check if we're at the start of a bullet list item (`-`, `*`, or `+`).
///
/// A bullet list marker at line start followed by content is a list item.
/// We check that it's at line start and not a thematic break.
pub(crate) fn at_bullet_list_item(p: &mut MarkdownParser) -> bool {
    at_bullet_list_item_with_base_indent(p, list_marker_base_indent(p))
}

fn list_marker_base_indent(p: &MarkdownParser) -> usize {
    match p.state().open_list_item.as_deref() {
        Some(item) if item.block_quote_depth < p.state().block_quote_depth => 0,
        _ => p.state().list_item_required_indent,
    }
}

/// Record the list item whose content is about to be parsed as the innermost
/// open item, using the already-updated `list_item_required_indent`.
///
/// Returns the previous innermost item, which the caller restores once the
/// item's content is parsed.
fn open_list_item(p: &mut MarkdownParser) -> Option<Rc<OpenListItem>> {
    let parent = p.state().open_list_item.clone();
    let item = OpenListItem {
        required_indent: p.state().list_item_required_indent,
        block_quote_depth: p.state().block_quote_depth,
        parent: parent.clone(),
    };
    p.state_mut().open_list_item = Some(Rc::new(item));
    parent
}

/// Content column of the deepest open list item that a line indented by
/// `indent` columns still continues, or 0 when it continues none.
///
/// A list marker on such a line starts a new list item only when it sits at
/// most three columns past this column. Further right, the line is lazy
/// paragraph continuation text (CommonMark §5.2).
pub(crate) fn enclosing_list_content_indent(p: &MarkdownParser, indent: usize) -> usize {
    let quote_depth = p.state().block_quote_depth;
    let mut line_bounds = None;
    let mut item = p.state().open_list_item.as_deref();
    while let Some(current) = item {
        if current.required_indent > indent {
            item = current.parent.as_deref();
            continue;
        }
        let in_line_container = current.block_quote_depth == quote_depth
            || (current.block_quote_depth < quote_depth && {
                let (line_start, line_end) = *line_bounds.get_or_insert_with(|| {
                    let source = p.source().source_text();
                    let current: usize = p.cur_range().start().into();
                    let line_start = source[..current].rfind(['\n', '\r']).map_or(0, |i| i + 1);
                    let line_end = source[current..]
                        .find(['\n', '\r'])
                        .map_or(source.len(), |i| current + i);
                    (line_start, line_end)
                });
                super::quote::skip_quote_prefixes_in_line(
                    p,
                    line_start,
                    line_end,
                    current.block_quote_depth + 1,
                )
                .is_none()
            });
        if in_line_container {
            return current.required_indent;
        }
        item = current.parent.as_deref();
    }
    0
}

/// Content column of the deepest open list item outside the innermost block
/// quote that a line indented by `indent` columns still continues, or 0 when
/// it continues none.
///
/// Use for a line without the innermost quote's prefix: containers match from
/// the outside in (CommonMark §5.1), so items inside that quote cannot continue
/// the line. When no quote prefix remains, only list items outside every quote
/// can continue the line. Partially prefixed lines whose nearest outer list
/// item is quoted are not handled yet and return 0.
pub(crate) fn list_content_indent_outside_quote(p: &MarkdownParser, indent: usize) -> usize {
    let quote_depth = p.state().block_quote_depth;
    let mut line_has_outer_quote_prefix = None;
    let mut item = p.state().open_list_item.as_deref();
    while let Some(current) = item {
        if current.block_quote_depth > 0
            && current.block_quote_depth < quote_depth
            && *line_has_outer_quote_prefix
                .get_or_insert_with(|| line_has_quote_prefix_at_current(p, 1))
        {
            return 0;
        }
        if current.block_quote_depth == 0 && current.required_indent <= indent {
            return current.required_indent;
        }
        item = current.parent.as_deref();
    }
    0
}

fn list_item_within_indent(p: &mut MarkdownParser, base_indent: usize) -> bool {
    if !p.is_at_line_start() {
        return false;
    }

    let indent = p.line_start_leading_indent();
    // A virtual line start past the line's content start means the base
    // indent was already consumed, so `indent` is relative to it.
    let base_indent = if p.state().virtual_line_start == Some(p.cur_range().start())
        && base_indent > 0
        && !at_line_content_start(p)
    {
        0
    } else {
        base_indent
    };

    if base_indent == 0 {
        indent <= MAX_BLOCK_PREFIX_INDENT
    } else {
        indent >= base_indent && indent <= base_indent + MAX_BLOCK_PREFIX_INDENT
    }
}

/// Byte offset of the current line's content start: the line start, moved
/// past the block quote prefixes before the cursor.
///
/// Scans the source because the prefixes are already consumed as tokens and
/// lookahead cannot walk back to them.
fn line_content_start_before_cursor(p: &MarkdownParser) -> usize {
    let source = p.source().source_text();
    let current: usize = p.cur_range().start().into();
    let line_start = source[..current].rfind(['\n', '\r']).map_or(0, |i| i + 1);
    super::quote::skip_quote_prefixes_in_line(p, line_start, current, p.state().block_quote_depth)
        .unwrap_or(line_start)
}

/// Whether the cursor sits at the start of the current line, or directly
/// after its block quote prefixes, with no indentation consumed yet.
fn at_line_content_start(p: &MarkdownParser) -> bool {
    line_content_start_before_cursor(p) == usize::from(p.cur_range().start())
}

fn skip_leading_whitespace_tokens(p: &mut MarkdownParser) {
    while p.at(MD_TEXTUAL_LITERAL) && is_whitespace_only(p.cur_text()) {
        p.bump(MD_TEXTUAL_LITERAL);
    }
}

/// Detect a sibling list item at the enclosing item's marker indent.
///
/// `at_bullet_list_item` and `at_order_list_item` check from the content indent,
/// which suits child detection but misses siblings when the marker is followed
/// by more than one space or a tab, since the marker indent then sits below the
/// content indent.
///
/// Returns true only when an enclosing list item exists and a bullet or ordered
/// marker sits on the current line at that indent.
pub(crate) fn at_sibling_list_marker(p: &mut MarkdownParser) -> bool {
    let marker_indent = p.state().list_item_marker_indent;
    if marker_indent == 0 {
        return false;
    }
    p.lookahead(|p| {
        if !p.is_at_line_start() {
            return false;
        }
        let indent = p.line_start_leading_indent();
        if indent != marker_indent {
            return false;
        }
        skip_leading_whitespace_tokens(p);

        if p.at(MD_SETEXT_UNDERLINE_LITERAL) {
            if !is_single_dash_setext_marker(p.cur_text()) {
                return false;
            }
            p.bump_remap(T![-]);
            return marker_followed_by_whitespace_or_eol(p);
        }
        if p.at(MD_TEXTUAL_LITERAL) && is_textual_bullet_marker(p.cur_text()) {
            let text = p.cur_text();
            p.bump_remap(if text == "-" {
                T![-]
            } else if text == "*" {
                T![*]
            } else {
                T![+]
            });
            return marker_followed_by_whitespace_or_eol(p);
        }
        if p.at(T![-]) || p.at(T![*]) || p.at(T![+]) {
            p.bump(p.cur());
            return marker_followed_by_whitespace_or_eol(p);
        }
        if p.at(MD_ORDERED_LIST_MARKER) {
            p.bump(MD_ORDERED_LIST_MARKER);
            return marker_followed_by_whitespace_or_eol(p);
        }
        false
    })
}

fn skip_list_marker_indent(p: &mut MarkdownParser) {
    // Consume whitespace as whitespace trivia (structural, no skipped trivia).
    while p.at(MD_TEXTUAL_LITERAL) && is_whitespace_only(p.cur_text()) {
        p.consume_as_whitespace_trivia();
    }
}

/// Consume the first whitespace token after the list marker as MD_LIST_POST_MARKER_SPACE.
/// Returns true if a space/tab separator was recognized.
fn emit_list_post_marker_space(p: &mut MarkdownParser, preserve_tab: bool) -> bool {
    if !p.at(MD_TEXTUAL_LITERAL) {
        return false;
    }
    let text = p.cur_text();
    if text == " " {
        p.bump_remap(MD_LIST_POST_MARKER_SPACE);
        true
    } else if text == "\t" {
        if !preserve_tab {
            p.bump_remap(MD_LIST_POST_MARKER_SPACE);
        }
        true
    } else if text.starts_with(' ') || text.starts_with('\t') {
        // The lexer bundled whitespace with content into one token (e.g. " Foo").
        // Re-lex in ListPostMarker context to split out leading whitespace.
        p.re_lex(MarkdownReLexContext::ListPostMarker);
        let split_text = p.cur_text();
        if split_text.bytes().all(|b| b == b' ' || b == b'\t') {
            if !preserve_tab || split_text == " " {
                p.bump_remap(MD_LIST_POST_MARKER_SPACE);
            }
            p.force_relex_regular();
            true
        } else {
            p.force_relex_regular();
            false
        }
    } else {
        false
    }
}

/// Check if the remaining content forms a thematic break pattern.
///
/// Per CommonMark §4.1, a thematic break is 3 or more matching characters
/// (`*`, `-`, or `_`) on a line by itself, optionally with spaces between them.
///
/// This function checks the source text directly since the lexer may not
/// produce MD_THEMATIC_BREAK_LITERAL in all contexts (e.g., after list markers).
/// Token lookahead is insufficient here because the marker may be lexed as
/// textual content within list item contexts.
fn is_thematic_break_pattern(p: &mut MarkdownParser) -> bool {
    // Get the remaining text on the current line
    let source = p.source_after_current();

    // Find the end of the line
    let line_end = source.find('\n').unwrap_or(source.len());
    let line = &source[..line_end];

    // Determine which character to check for
    let first_char = line.trim_start().chars().next();
    let break_char = match first_char {
        Some(c @ ('*' | '-' | '_')) => c,
        _ => return false,
    };

    // Count the break characters (must be at least 3)
    let mut count = 0usize;
    for c in line.chars() {
        if c == break_char {
            count += 1;
        } else if c != ' ' && c != '\t' {
            // Non-whitespace, non-break character - not a thematic break
            return false;
        }
    }

    count >= MIN_THEMATIC_BREAK_RUN
}

fn at_bullet_list_item_with_base_indent(p: &mut MarkdownParser, base_indent: usize) -> bool {
    let is_candidate = match p.cur() {
        MD_SETEXT_UNDERLINE_LITERAL => is_single_dash_setext_marker(p.cur_text()),
        MD_TEXTUAL_LITERAL => {
            is_whitespace_only(p.cur_text()) || is_textual_bullet_marker(p.cur_text())
        }
        T![-] | T![*] | T![+] => true,
        _ => false,
    };
    if !is_candidate || !list_item_within_indent(p, base_indent) {
        return false;
    }
    let marker = first_non_whitespace_token(p);
    let is_bullet = match p.nth(marker) {
        MD_SETEXT_UNDERLINE_LITERAL => p.nth_text(marker).is_some_and(is_single_dash_setext_marker),
        MD_TEXTUAL_LITERAL => p.nth_text(marker).is_some_and(is_textual_bullet_marker),
        T![-] | T![*] | T![+] => true,
        _ => false,
    };
    is_bullet && marker_followed_by_whitespace_or_eol_at(p, marker + 1)
}

fn first_non_whitespace_token(p: &mut MarkdownParser) -> usize {
    let mut offset = 0;
    while p.nth_at(offset, MD_TEXTUAL_LITERAL) && p.nth_text(offset).is_some_and(is_whitespace_only)
    {
        offset += 1;
    }
    offset
}

pub(crate) fn marker_followed_by_whitespace_or_eol(p: &mut MarkdownParser) -> bool {
    marker_followed_by_whitespace_or_eol_at(p, 0)
}

pub(crate) fn marker_followed_by_whitespace_or_eol_at(p: &mut MarkdownParser, n: usize) -> bool {
    if p.nth_at(n, NEWLINE) || p.nth_at(n, T![EOF]) {
        return true;
    }

    if p.nth_at(n, MD_HARD_LINE_LITERAL) {
        return true;
    }

    if p.nth_at(n, MD_TEXTUAL_LITERAL)
        && let Some(text) = p.nth_text(n)
    {
        return text.starts_with(' ') || text.starts_with('\t');
    }

    false
}

/// Tracks blank-line information for a list item.
#[derive(Default)]
struct ListItemBlankInfo {
    /// True if a blank line occurred anywhere within the item content.
    has_blank_line: bool,
    /// True if the item ended with a blank line.
    ends_with_blank_line: bool,
}

fn update_list_tightness(
    blank_info: ListItemBlankInfo,
    is_tight: &mut bool,
    last_item_ends_with_blank: &mut bool,
) {
    // Blank line between items makes the list loose
    if *last_item_ends_with_blank {
        *is_tight = false;
    }

    // Blank line inside an item makes the list loose
    if blank_info.has_blank_line {
        *is_tight = false;
    }

    *last_item_ends_with_blank = blank_info.ends_with_blank_line;
}

fn parse_list_element_common<M, FMarker, FParse>(
    p: &mut MarkdownParser,
    marker_state: &mut Option<M>,
    current_marker: FMarker,
    parse_item: FParse,
    is_tight: &mut bool,
    last_item_ends_with_blank: &mut bool,
) -> ParsedSyntax
where
    FMarker: Fn(&mut MarkdownParser) -> Option<M>,
    FParse: Fn(&mut MarkdownParser) -> (ParsedSyntax, ListItemBlankInfo),
{
    let prev_is_tight = *is_tight;
    let prev_last_item_ends_with_blank = *last_item_ends_with_blank;

    // Separator blank lines between items are consumed by the preceding item
    // (see `consume_all_blank_lines`), so they live inside that item's block
    // rather than as `MdBulletList` children, per the grammar
    // `MdBulletList = MdBullet*`. By the time we get here the parser is
    // positioned at the next marker, never at a blank line. List looseness from
    // those blanks is recorded by `update_list_tightness` via the preceding
    // item's `ListItemBlankInfo`.

    if marker_state.is_none() {
        *marker_state = current_marker(p);
    }

    let (parsed, blank_info) = parse_item(p);

    if parsed.is_absent() {
        // No valid item here, so any preceding blank lines belong to a parent
        // context. Restore tightness as it was before this attempt.
        *is_tight = prev_is_tight;
        *last_item_ends_with_blank = prev_last_item_ends_with_blank;
    } else {
        update_list_tightness(blank_info, is_tight, last_item_ends_with_blank);
    }

    parsed
}

fn is_at_list_end_common<M, FAt, FMarker, FNewline>(
    p: &mut MarkdownParser,
    marker_state: Option<M>,
    at_list_item: FAt,
    current_marker: FMarker,
    has_item_after_blank_lines: fn(&mut MarkdownParser) -> bool,
    handle_newline: FNewline,
) -> bool
where
    M: Copy + PartialEq,
    FAt: Fn(&mut MarkdownParser) -> bool,
    FMarker: Fn(&mut MarkdownParser) -> Option<M>,
    FNewline: Fn(&mut MarkdownParser, Option<M>) -> Option<bool>,
{
    let quote_depth = p.state().block_quote_depth;
    let at_virtual_line_start = p.state().virtual_line_start == Some(p.cur_range().start());
    if quote_depth > 0
        && !at_virtual_line_start
        && (p.is_at_line_start() || p.has_preceding_line_break())
        && !has_quote_prefix(p, quote_depth)
    {
        return true;
    }

    // Check if we're directly at a list marker
    if at_list_item(p) {
        if let (Some(current), Some(next)) = (marker_state, current_marker(p))
            && current != next
        {
            return true;
        }
        return false;
    }

    // If at a blank line, look ahead to see if there's another list item.
    // Per CommonMark §5.3, blank lines between items make the list loose,
    // but don't end the list.
    if p.is_at_line_start() && at_blank_line_start(p) {
        return !has_item_after_blank_lines(p);
    }

    // Also check if we're directly AT a NEWLINE token (blank line)
    // This handles the case where we're at the newline itself, not after it
    if p.at(NEWLINE) {
        if let Some(result) = handle_newline(p, marker_state) {
            return result;
        }
        return !has_item_after_blank_lines(p);
    }

    // Not at a marker and not at a blank line with continuation
    true
}

/// Struct implementing `ParseNodeList` for bullet lists.
struct BulletList {
    /// A list is tight if there are no blank lines between items or inside items.
    is_tight: bool,
    /// Whether the last parsed item ended with a blank line.
    last_item_ends_with_blank: bool,
    /// The marker kind for this list (`-`, `*`, or `+`).
    marker_kind: Option<MarkdownSyntaxKind>,
    /// The indentation level of the list marker (0 for top-level).
    marker_indent: usize,
}

impl BulletList {
    fn new(marker_indent: usize) -> Self {
        Self {
            is_tight: true,
            last_item_ends_with_blank: false,
            marker_kind: None,
            marker_indent,
        }
    }
}

impl ParseNodeList for BulletList {
    type Kind = MarkdownSyntaxKind;
    type Parser<'source> = MarkdownParser<'source>;

    const LIST_KIND: Self::Kind = MD_BULLET_LIST;

    fn parse_element(&mut self, p: &mut Self::Parser<'_>) -> ParsedSyntax {
        // Detect marker before setting state so first-item content parsing
        // knows its parent marker kind for boundary detection.
        if self.marker_kind.is_none() {
            self.marker_kind = current_bullet_marker(p);
        }
        let prev_marker_kind = p.state().list_item_marker_kind;
        let prev_ordered_delim = p.state().list_item_ordered_delim;
        p.state_mut().list_item_marker_kind = self.marker_kind;
        p.state_mut().list_item_ordered_delim = None;
        let result = parse_list_element_common(
            p,
            &mut self.marker_kind,
            current_bullet_marker,
            parse_bullet,
            &mut self.is_tight,
            &mut self.last_item_ends_with_blank,
        );
        p.state_mut().list_item_marker_kind = prev_marker_kind;
        p.state_mut().list_item_ordered_delim = prev_ordered_delim;
        result
    }

    fn is_at_list_end(&self, p: &mut Self::Parser<'_>) -> bool {
        let marker_indent = self.marker_indent;

        // Check blank line at line start with indent awareness BEFORE
        // delegating to is_at_list_end_common (which uses non-indent-aware check).
        if p.is_at_line_start() && at_blank_line_start(p) {
            let has_item = has_bullet_item_after_blank_lines_at_indent(p, marker_indent);
            if !has_item {
                return true;
            }
            // Per CommonMark §5.3, a change in bullet marker across a blank line
            // starts a new list — even when the first item's content was a heading,
            // thematic break, setext heading, or fenced code block.
            if marker_changes_after_blank_lines(p, self.marker_kind) {
                return true;
            }
            return false;
        }

        is_at_list_end_common(
            p,
            self.marker_kind,
            at_bullet_list_item,
            current_bullet_marker,
            has_bullet_item_after_blank_lines,
            |p, marker_kind| {
                let next_is_bullet_at_indent = p.lookahead(|p| {
                    p.bump(NEWLINE);
                    // Don't set virtual_line_start here — it would cause
                    // list_item_within_indent to zero out base_indent,
                    // making the inner list claim items at outer indent.
                    at_bullet_list_item_with_base_indent(p, marker_indent)
                });
                if next_is_bullet_at_indent {
                    // Per CommonMark §5.3, a change in bullet marker across
                    // a blank line starts a new list.
                    Some(marker_changes_after_newline(p, marker_kind))
                } else {
                    // Check if bullet after blank lines is at correct indent
                    let has_item = p.lookahead(|p| {
                        has_bullet_item_after_blank_lines_at_indent(p, marker_indent)
                    });
                    if has_item && marker_changes_after_blank_lines(p, marker_kind) {
                        return Some(true);
                    }
                    Some(!has_item)
                }
            },
        )
    }

    fn recover(
        &mut self,
        p: &mut Self::Parser<'_>,
        parsed_element: ParsedSyntax,
    ) -> RecoveryResult {
        parsed_element.or_recover_with_token_set(
            p,
            &ParseRecoveryTokenSet::new(MD_BOGUS_BULLET, BLOCK_RECOVERY_SET)
                .enable_recovery_on_line_break(),
            expected_bullet,
        )
    }

    fn finish_list(&mut self, p: &mut Self::Parser<'_>, m: Marker) -> CompletedMarker {
        let completed = m.complete(p, Self::LIST_KIND);
        let range = completed.range(p);

        p.record_list_tightness(range, self.is_tight);
        p.set_last_list_ends_with_blank(self.last_item_ends_with_blank);
        completed
    }
}

fn current_bullet_marker(p: &mut MarkdownParser) -> Option<MarkdownSyntaxKind> {
    p.lookahead(|p| {
        if !p.is_at_line_start() {
            return None;
        }

        skip_leading_whitespace_tokens(p);

        if p.at(MD_SETEXT_UNDERLINE_LITERAL) {
            if is_single_dash_setext_marker(p.cur_text()) {
                return Some(T![-]);
            }
            return None;
        }

        if p.at(MD_TEXTUAL_LITERAL) {
            return match p.cur_text() {
                "-" => Some(T![-]),
                "*" => Some(T![*]),
                "+" => Some(T![+]),
                _ => None,
            };
        }

        if p.at(T![-]) {
            return Some(T![-]);
        }
        if p.at(T![*]) {
            return Some(T![*]);
        }
        if p.at(T![+]) {
            return Some(T![+]);
        }

        None
    })
}

/// Check if the bullet marker on the next line differs from the current list's marker.
fn marker_changes_after_newline(
    p: &mut MarkdownParser,
    marker_kind: Option<MarkdownSyntaxKind>,
) -> bool {
    let Some(current) = marker_kind else {
        return false;
    };
    let next = p.lookahead(|p| {
        p.bump(NEWLINE);
        current_bullet_marker(p)
    });
    matches!(next, Some(next) if current != next)
}

/// Check if the bullet marker after blank lines differs from the current list's marker.
fn marker_changes_after_blank_lines(
    p: &mut MarkdownParser,
    marker_kind: Option<MarkdownSyntaxKind>,
) -> bool {
    let Some(current) = marker_kind else {
        return false;
    };
    let next = p.lookahead(|p| {
        // Skip blank lines
        loop {
            if !p.at(NEWLINE) {
                break;
            }
            p.bump(NEWLINE);
            // Skip whitespace-only lines
            while p.at(MD_TEXTUAL_LITERAL)
                && p.cur_text().bytes().all(|b| {
                    biome_unicode_table::lookup_byte(b) == biome_unicode_table::Dispatch::WHS
                })
            {
                p.bump(MD_TEXTUAL_LITERAL);
            }
            if !p.at(NEWLINE) {
                break;
            }
        }
        current_bullet_marker(p)
    });
    matches!(next, Some(next) if current != next)
}

/// Check if the ordered delimiter after blank lines differs from the current list's delimiter.
fn delim_changes_after_blank_lines(p: &mut MarkdownParser, marker_delim: Option<char>) -> bool {
    let Some(current) = marker_delim else {
        return false;
    };
    let next = p.lookahead(|p| {
        // Skip blank lines (same pattern as marker_changes_after_blank_lines)
        loop {
            if !p.at(NEWLINE) {
                break;
            }
            p.bump(NEWLINE);
            while p.at(MD_TEXTUAL_LITERAL) && p.cur_text().chars().all(|c| c == ' ' || c == '\t') {
                p.bump(MD_TEXTUAL_LITERAL);
            }
            if !p.at(NEWLINE) {
                break;
            }
        }
        current_ordered_delim(p)
    });
    matches!(next, Some(next) if current != next)
}

/// Error builder for bullet list recovery
fn expected_bullet(p: &MarkdownParser, range: TextRange) -> ParseDiagnostic {
    p.err_builder("Expected a list item", range)
        .with_hint("List items start with `-`, `*`, or `+` at the beginning of a line")
}

/// Parse a bullet list item.
///
/// Grammar:
/// MdBulletListItem = MdBulletList
/// MdBulletList = MdBullet*
/// MdBullet = bullet: ('-' | '*') content: MdBlockList
///
/// Parses consecutive bullet items into a single list.
///
/// Nesting is limited to `MarkdownParserOptions::max_nesting_depth` to prevent stack overflow.
pub(crate) fn parse_bullet_list_item(p: &mut MarkdownParser) -> ParsedSyntax {
    if !at_bullet_list_item(p) {
        return Absent;
    }

    // Check depth limit before parsing
    let max_nesting_depth = p.options().max_nesting_depth;
    if p.state().list_nesting_depth >= max_nesting_depth {
        // Wrap recovery tokens in MdBogusBlock (a valid AnyMdBlock child)
        // so they don't attach as Skipped trivia on normal content nodes.
        let range = p.cur_range();
        p.error(list_nesting_too_deep(p, range, max_nesting_depth));
        let bogus_m = p.start();
        skip_list_marker_indent(p);
        if p.at(MD_SETEXT_UNDERLINE_LITERAL) {
            p.bump_remap(T![-]);
        } else if p.at(MD_TEXTUAL_LITERAL) {
            let text = p.cur_text();
            if text == "-" {
                p.bump_remap(T![-]);
            } else if text == "*" {
                p.bump_remap(T![*]);
            } else if text == "+" {
                p.bump_remap(T![+]);
            }
        } else if p.at(T![-]) || p.at(T![*]) || p.at(T![+]) {
            p.bump_any();
        }
        if p.at(MD_TEXTUAL_LITERAL) {
            let text = p.cur_text();
            if text.starts_with(' ') || text.starts_with('\t') {
                p.bump(MD_TEXTUAL_LITERAL);
            }
        }
        return Present(bogus_m.complete(p, MD_BOGUS_BLOCK));
    }

    let item_m = p.start();

    // Increment list depth
    p.state_mut().list_nesting_depth += 1;

    // Compute the marker indent (leading whitespace before the first marker)
    let marker_indent = compute_marker_indent(p);

    // Use ParseNodeList to parse the list with proper recovery
    let mut list_helper = BulletList::new(marker_indent);
    list_helper.parse_list(p);

    // Decrement list depth
    p.state_mut().list_nesting_depth -= 1;

    Present(item_m.complete(p, MD_BULLET_LIST_ITEM))
}

/// Parse a single bullet (marker + content).
///
/// Returns `Present` if a bullet was successfully parsed, `Absent` otherwise.
/// Also returns blank-line information for the list item.
fn parse_bullet(p: &mut MarkdownParser) -> (ParsedSyntax, ListItemBlankInfo) {
    // Must be at a bullet marker at line start
    if !at_bullet_list_item(p) {
        return (Absent, ListItemBlankInfo::default());
    }

    let m = p.start();

    // Compute the marker indent, handling both normal and virtual line start cases.
    let marker_indent = compute_marker_indent(p);

    // #region MdListMarkerPrefix
    let prefix_m = p.start();

    // Pre-marker indent: consume all whitespace before the marker.
    // The 0-3 column rule is enforced by at_bullet_list_item(); no cap needed here.
    // Nested contexts may leave more than 3 columns before the marker.
    p.parse_indent_token_list(usize::MAX);

    // Bullet marker is 1 character (-, *, or +)
    let marker_width = 1;

    // Bump the bullet marker
    if p.at(MD_SETEXT_UNDERLINE_LITERAL) && is_single_dash_setext_marker(p.cur_text()) {
        p.bump_remap(T![-]);
    } else if p.at(MD_TEXTUAL_LITERAL) && is_textual_bullet_marker(p.cur_text()) {
        let text = p.cur_text();
        if text == "-" {
            p.bump_remap(T![-]);
        } else if text == "*" {
            p.bump_remap(T![*]);
        } else {
            p.bump_remap(T![+]);
        }
    } else if p.at(T![-]) {
        p.bump(T![-]);
    } else if p.at(T![*]) {
        p.bump(T![*]);
    } else {
        p.bump(T![+]);
    }

    // Count spaces BEFORE consuming (peek from source text)
    let spaces_after_marker =
        count_spaces_after_marker(p.source_after_current(), current_absolute_column(p));

    let first_line_empty = p.lookahead(|p| {
        while p.at(MD_TEXTUAL_LITERAL) && is_whitespace_only(p.cur_text()) {
            p.bump(MD_TEXTUAL_LITERAL);
        }
        p.at(NEWLINE) || p.at(T![EOF])
    });

    // Post-marker space (first whitespace token after marker)
    emit_list_post_marker_space(p, spaces_after_marker > INDENT_CODE_BLOCK_SPACES);

    // Content indent (remaining whitespace tokens on first line).
    // For first-line indented code, only the 4-column code indent is consumed
    // here so any additional padding remains in the code content.
    // Tabs bundled with code stay in content for column-based expansion.
    if spaces_after_marker > 1 && is_whitespace_only(p.cur_text()) {
        let max_columns = if spaces_after_marker > INDENT_CODE_BLOCK_SPACES {
            INDENT_CODE_BLOCK_SPACES
        } else {
            usize::MAX
        };
        p.parse_indent_token_list(max_columns);
    } else {
        p.parse_indent_token_list(0);
    }

    prefix_m.complete(p, MD_LIST_MARKER_PREFIX);
    // #endregion

    let prev_required_indent = p.state().list_item_required_indent;
    let prev_marker_indent = p.state().list_item_marker_indent;
    let prev_task_list_item_allowed = p.state().task_list_item_allowed;

    let effective_spaces = spaces_after_marker;

    p.state_mut().list_item_required_indent =
        if effective_spaces > INDENT_CODE_BLOCK_SPACES || first_line_empty {
            marker_indent + marker_width + 1
        } else {
            marker_indent + marker_width + effective_spaces.max(1)
        };
    p.state_mut().list_item_marker_indent = marker_indent;
    p.state_mut().task_list_item_allowed = true;
    let prev_open_list_item = open_list_item(p);

    // Parse block content (MD_BLOCK_LIST)
    let blank_info = parse_list_item_block_content(p, effective_spaces);

    // Restore previous required indent
    p.state_mut().open_list_item = prev_open_list_item;
    p.state_mut().list_item_required_indent = prev_required_indent;
    p.state_mut().list_item_marker_indent = prev_marker_indent;
    p.state_mut().task_list_item_allowed = prev_task_list_item_allowed;

    let completed = m.complete(p, MD_BULLET);
    let range = completed.range(p);
    let indent = marker_indent + marker_width + effective_spaces.max(1);
    p.record_list_item_indent(range, indent, marker_indent, marker_width, effective_spaces);
    (Present(completed), blank_info)
}

/// Check if we're at the start of an ordered list item (e.g., "1.", "2)").
///
/// An ordered list marker is a sequence of 1-9 digits followed by `.` or `)`,
/// at the start of a line.
pub(crate) fn at_order_list_item(p: &mut MarkdownParser) -> bool {
    at_order_list_item_with_base_indent(p, list_marker_base_indent(p))
}

fn at_order_list_item_with_base_indent(p: &mut MarkdownParser, base_indent: usize) -> bool {
    let is_candidate = p.at(MD_ORDERED_LIST_MARKER)
        || (p.at(MD_TEXTUAL_LITERAL) && is_whitespace_only(p.cur_text()));
    if !is_candidate || !list_item_within_indent(p, base_indent) {
        return false;
    }
    let marker = first_non_whitespace_token(p);
    p.nth_at(marker, MD_ORDERED_LIST_MARKER)
        && marker_followed_by_whitespace_or_eol_at(p, marker + 1)
}

fn at_list_item_with_base_indent(p: &mut MarkdownParser, base_indent: usize) -> bool {
    let is_candidate = match p.cur() {
        MD_SETEXT_UNDERLINE_LITERAL => is_single_dash_setext_marker(p.cur_text()),
        MD_ORDERED_LIST_MARKER | T![-] | T![*] | T![+] => true,
        MD_TEXTUAL_LITERAL => {
            let text = p.cur_text();
            is_whitespace_only(text)
                || is_textual_bullet_marker(text)
                || textual_starts_with_ordered_marker(text)
        }
        _ => false,
    };
    if !is_candidate || !list_item_within_indent(p, base_indent) {
        return false;
    }

    let source = p.source_after_current().trim_start_matches([' ', '\t']);
    let bytes = source.as_bytes();
    let is_bullet = matches!(bytes.first(), Some(b'-' | b'*' | b'+'))
        && bytes
            .get(1)
            .is_none_or(|byte| matches!(byte, b' ' | b'\t' | b'\r' | b'\n'));
    is_bullet || textual_starts_with_ordered_marker(source)
}

enum ContinuationListMarker {
    Bullet,
    Ordered,
    TextualOrdered,
}

fn continuation_list_marker_with_base_indent(
    p: &mut MarkdownParser,
    base_indent: usize,
) -> Option<ContinuationListMarker> {
    let is_candidate = match p.cur() {
        MD_SETEXT_UNDERLINE_LITERAL => is_single_dash_setext_marker(p.cur_text()),
        MD_ORDERED_LIST_MARKER | T![-] | T![*] | T![+] => true,
        MD_TEXTUAL_LITERAL => {
            let text = p.cur_text();
            is_whitespace_only(text)
                || is_textual_bullet_marker(text)
                || textual_starts_with_ordered_marker(text)
        }
        _ => false,
    };
    if !is_candidate || !list_item_within_indent(p, base_indent) {
        return None;
    }

    let marker = first_non_whitespace_token(p);
    match p.nth(marker) {
        MD_SETEXT_UNDERLINE_LITERAL
            if p.nth_text(marker).is_some_and(is_single_dash_setext_marker)
                && marker_followed_by_whitespace_or_eol_at(p, marker + 1) =>
        {
            Some(ContinuationListMarker::Bullet)
        }
        MD_TEXTUAL_LITERAL => {
            let (is_bullet, is_ordered) = p.nth_text(marker).map(|text| {
                (
                    is_textual_bullet_marker(text),
                    textual_starts_with_ordered_marker(text),
                )
            })?;
            if is_bullet && marker_followed_by_whitespace_or_eol_at(p, marker + 1) {
                Some(ContinuationListMarker::Bullet)
            } else if is_ordered {
                Some(ContinuationListMarker::TextualOrdered)
            } else {
                None
            }
        }
        T![-] | T![*] | T![+] if marker_followed_by_whitespace_or_eol_at(p, marker + 1) => {
            Some(ContinuationListMarker::Bullet)
        }
        MD_ORDERED_LIST_MARKER if marker_followed_by_whitespace_or_eol_at(p, marker + 1) => {
            Some(ContinuationListMarker::Ordered)
        }
        _ => None,
    }
}

/// Struct implementing `ParseNodeList` for ordered lists.
struct OrderedList {
    /// A list is tight if there are no blank lines between items or inside items.
    is_tight: bool,
    /// Whether the last parsed item ended with a blank line.
    last_item_ends_with_blank: bool,
    /// The delimiter for this ordered list (`.` or `)`).
    marker_delim: Option<char>,
    /// The indentation level of the list marker (0 for top-level).
    marker_indent: usize,
}

impl OrderedList {
    fn new(marker_indent: usize) -> Self {
        Self {
            is_tight: true,
            last_item_ends_with_blank: false,
            marker_delim: None,
            marker_indent,
        }
    }
}

impl ParseNodeList for OrderedList {
    type Kind = MarkdownSyntaxKind;
    type Parser<'source> = MarkdownParser<'source>;

    // The Markdown grammar defines a single MdBulletList node kind for both
    // bullet and ordered lists — the marker type distinguishes them, not the
    // CST node kind. This keeps the grammar simpler and avoids duplicating
    // the entire list/item node hierarchy.
    const LIST_KIND: Self::Kind = MD_BULLET_LIST;

    fn parse_element(&mut self, p: &mut Self::Parser<'_>) -> ParsedSyntax {
        // Detect delimiter before setting state so first-item content parsing
        // knows its parent ordered delim for boundary detection.
        if self.marker_delim.is_none() {
            self.marker_delim = current_ordered_delim(p);
        }
        let prev_marker_kind = p.state().list_item_marker_kind;
        let prev_ordered_delim = p.state().list_item_ordered_delim;
        p.state_mut().list_item_marker_kind = None;
        p.state_mut().list_item_ordered_delim = self.marker_delim;
        let result = parse_list_element_common(
            p,
            &mut self.marker_delim,
            current_ordered_delim,
            parse_ordered_bullet,
            &mut self.is_tight,
            &mut self.last_item_ends_with_blank,
        );
        p.state_mut().list_item_marker_kind = prev_marker_kind;
        p.state_mut().list_item_ordered_delim = prev_ordered_delim;
        result
    }

    fn is_at_list_end(&self, p: &mut Self::Parser<'_>) -> bool {
        let marker_indent = self.marker_indent;
        let marker_delim = self.marker_delim;

        if p.is_at_line_start() && at_blank_line_start(p) {
            // Check if there's an ordered item after blank lines
            let has_item = has_ordered_item_after_blank_lines_at_indent(p, marker_indent);
            if has_item {
                // Per CommonMark §5.3, a delimiter change across blank lines
                // starts a new list.
                if delim_changes_after_blank_lines(p, marker_delim) {
                    return true;
                }
                return false;
            }
            return true;
        }

        is_at_list_end_common(
            p,
            self.marker_delim,
            at_order_list_item,
            current_ordered_delim,
            has_ordered_item_after_blank_lines,
            |p, marker_delim| {
                let next_is_ordered = p.lookahead(|p| {
                    p.bump(NEWLINE);
                    at_order_list_item_with_base_indent(p, marker_indent)
                });
                if next_is_ordered {
                    // Check delimiter after bumping past the NEWLINE
                    let next_delim = p.lookahead(|p| {
                        p.bump(NEWLINE);
                        current_ordered_delim(p)
                    });
                    if let (Some(current_delim), Some(next_delim)) = (marker_delim, next_delim)
                        && current_delim != next_delim
                    {
                        return Some(true);
                    }
                    return Some(false);
                }
                // Check if there's an ordered item after blank lines
                let has_item = has_ordered_item_after_blank_lines_at_indent(p, marker_indent);
                if has_item {
                    if delim_changes_after_blank_lines(p, marker_delim) {
                        return Some(true);
                    }
                    return Some(false);
                }
                Some(true)
            },
        )
    }

    fn recover(
        &mut self,
        p: &mut Self::Parser<'_>,
        parsed_element: ParsedSyntax,
    ) -> RecoveryResult {
        parsed_element.or_recover_with_token_set(
            p,
            &ParseRecoveryTokenSet::new(MD_BOGUS_BULLET, BLOCK_RECOVERY_SET)
                .enable_recovery_on_line_break(),
            expected_ordered_item,
        )
    }

    fn finish_list(&mut self, p: &mut Self::Parser<'_>, m: Marker) -> CompletedMarker {
        let completed = m.complete(p, Self::LIST_KIND);
        let range = completed.range(p);
        p.record_list_tightness(range, self.is_tight);
        p.set_last_list_ends_with_blank(self.last_item_ends_with_blank);
        completed
    }
}

fn current_ordered_delim(p: &mut MarkdownParser) -> Option<char> {
    p.lookahead(|p| {
        if !p.is_at_line_start() {
            return None;
        }

        skip_leading_whitespace_tokens(p);

        if !p.at(MD_ORDERED_LIST_MARKER) {
            return None;
        }

        let text = p.cur_text();
        text.chars().last().filter(|c| *c == '.' || *c == ')')
    })
}

/// Error builder for ordered list recovery
fn expected_ordered_item(p: &MarkdownParser, range: TextRange) -> ParseDiagnostic {
    p.err_builder("Expected an ordered list item", range)
        .with_hint("Ordered list items start with a number followed by `.` or `)` at the beginning of a line")
}

/// Parse an ordered list item.
///
/// Grammar:
/// MdOrderListItem = MdBulletList (reusing bullet list structure)
///
/// Parses consecutive ordered items into a single list.
///
/// Nesting is limited to `MarkdownParserOptions::max_nesting_depth` to prevent stack overflow.
pub(crate) fn parse_order_list_item(p: &mut MarkdownParser) -> ParsedSyntax {
    if !at_order_list_item(p) {
        return Absent;
    }

    // Check depth limit before parsing
    let max_nesting_depth = p.options().max_nesting_depth;
    if p.state().list_nesting_depth >= max_nesting_depth {
        // Wrap recovery tokens in MdBogusBlock (a valid AnyMdBlock child)
        // so they don't attach as Skipped trivia on normal content nodes.
        let range = p.cur_range();
        p.error(list_nesting_too_deep(p, range, max_nesting_depth));
        let bogus_m = p.start();
        skip_list_marker_indent(p);
        if p.at(MD_ORDERED_LIST_MARKER) {
            p.bump(MD_ORDERED_LIST_MARKER);
        }
        if p.at(MD_TEXTUAL_LITERAL) {
            let text = p.cur_text();
            if text.starts_with(' ') || text.starts_with('\t') {
                p.bump(MD_TEXTUAL_LITERAL);
            }
        }
        return Present(bogus_m.complete(p, MD_BOGUS_BLOCK));
    }

    let item_m = p.start();

    // Increment list depth
    p.state_mut().list_nesting_depth += 1;

    // Use ParseNodeList to parse the list with proper recovery
    let marker_indent = compute_marker_indent(p);
    let mut list_helper = OrderedList::new(marker_indent);
    list_helper.parse_list(p);

    // Decrement list depth
    p.state_mut().list_nesting_depth -= 1;

    Present(item_m.complete(p, MD_ORDERED_LIST_ITEM))
}

/// Parse a single ordered item (marker + content).
fn parse_ordered_bullet(p: &mut MarkdownParser) -> (ParsedSyntax, ListItemBlankInfo) {
    if !at_order_list_item(p) {
        return (Absent, ListItemBlankInfo::default());
    }

    let m = p.start();
    let marker_indent = compute_marker_indent(p);

    // #region MdListMarkerPrefix
    let prefix_m = p.start();

    // Pre-marker indent: consume all whitespace before the marker.
    // The 0-3 column rule is enforced by at_order_list_item(); no cap needed here.
    // Nested contexts may leave more than 3 columns before the marker.
    p.parse_indent_token_list(usize::MAX);

    // Ordered marker (variable width: "1." = 2, "10." = 3, etc.)
    let marker_width = p.cur_text().len();
    p.bump(MD_ORDERED_LIST_MARKER);

    // Count spaces (peek from source text BEFORE consuming)
    let spaces_after_marker =
        count_spaces_after_marker(p.source_after_current(), current_absolute_column(p));

    let first_line_empty = p.lookahead(|p| {
        while p.at(MD_TEXTUAL_LITERAL) && is_whitespace_only(p.cur_text()) {
            p.bump(MD_TEXTUAL_LITERAL);
        }
        // MD_HARD_LINE_LITERAL is spaces+newline produced by the lexer when
        // 2+ trailing spaces precede a newline (hard line break in inline
        // context). In list-marker context it means the first line is empty.
        p.at(NEWLINE) || p.at(T![EOF]) || p.at(MD_HARD_LINE_LITERAL)
    });

    // Post-marker space
    emit_list_post_marker_space(p, spaces_after_marker > INDENT_CODE_BLOCK_SPACES);

    // Content indent.
    // For first-line indented code, only the 4-column code indent is consumed
    // here so any additional padding remains in the code content.
    // Tabs bundled with code stay in content for column-based expansion.
    if spaces_after_marker > 1 && is_whitespace_only(p.cur_text()) {
        let max_columns = if spaces_after_marker > INDENT_CODE_BLOCK_SPACES {
            INDENT_CODE_BLOCK_SPACES
        } else {
            usize::MAX
        };
        p.parse_indent_token_list(max_columns);
    } else {
        p.parse_indent_token_list(0);
    }

    prefix_m.complete(p, MD_LIST_MARKER_PREFIX);
    // #endregion

    let prev_required_indent = p.state().list_item_required_indent;
    let prev_marker_indent = p.state().list_item_marker_indent;
    let prev_task_list_item_allowed = p.state().task_list_item_allowed;
    p.state_mut().list_item_required_indent =
        if spaces_after_marker > INDENT_CODE_BLOCK_SPACES || first_line_empty {
            marker_indent + marker_width + 1
        } else {
            marker_indent + marker_width + spaces_after_marker.max(1)
        };
    p.state_mut().list_item_marker_indent = marker_indent;
    p.state_mut().task_list_item_allowed = true;
    let prev_open_list_item = open_list_item(p);

    let blank_info = parse_list_item_block_content(p, spaces_after_marker);

    p.state_mut().open_list_item = prev_open_list_item;
    p.state_mut().list_item_required_indent = prev_required_indent;
    p.state_mut().list_item_marker_indent = prev_marker_indent;
    p.state_mut().task_list_item_allowed = prev_task_list_item_allowed;

    let completed = m.complete(p, MD_BULLET);
    let range = completed.range(p);
    let indent = marker_indent + marker_width + spaces_after_marker.max(1);
    p.record_list_item_indent(
        range,
        indent,
        marker_indent,
        marker_width,
        spaces_after_marker,
    );
    (Present(completed), blank_info)
}

/// Absolute column of the current token, with tabs expanded from the line
/// start. Tab stops are absolute, so measuring a tab after a list marker
/// needs this column even when the marker follows a block quote prefix.
fn current_absolute_column(p: &MarkdownParser) -> usize {
    p.cached_absolute_column_at(p.cur_range().start().into())
}

/// Count the leading whitespace columns from an absolute column.
fn count_spaces_after_marker(s: &str, start_column: usize) -> usize {
    let mut column = start_column;

    for c in s.chars() {
        match c {
            ' ' => column += 1,
            '\t' => column += TAB_STOP_SPACES - (column % TAB_STOP_SPACES),
            _ => break,
        }
    }

    column.saturating_sub(start_column)
}

fn is_single_dash_setext_marker(text: &str) -> bool {
    let trimmed = text.trim_matches(|c| c == ' ' || c == '\t');
    trimmed == "-"
}

fn is_textual_bullet_marker(text: &str) -> bool {
    text == "-" || text == "*" || text == "+"
}

pub(crate) fn textual_starts_with_ordered_marker(text: &str) -> bool {
    let trimmed = text.trim_start_matches([' ', '\t']);
    let mut chars = trimmed.chars().peekable();
    let mut digit_count = 0;

    while let Some(c) = chars.peek().copied() {
        if c.is_ascii_digit() {
            digit_count += 1;
            if digit_count > MAX_ORDERED_LIST_MARKER_DIGITS {
                return false;
            }
            chars.next();
        } else {
            break;
        }
    }

    if digit_count == 0 {
        return false;
    }

    match chars.next() {
        Some('.' | ')') => {}
        _ => return false,
    }

    matches!(chars.peek(), None | Some(' ' | '\t' | '\n' | '\r'))
}

fn line_indent_from_current(p: &MarkdownParser) -> usize {
    // Tab expansion is column-relative (CommonMark §2.2). When the current
    // position sits past a container prefix such as `> `, treating column 0
    // as the tab origin overstates the indent and makes tab-indented bullets
    // appear deeper than they actually are.
    let rest = p.source_after_current();
    let bytes = rest.as_bytes();
    // Fast path: pure-space indentation needs no column-relative tab math.
    if !bytes
        .iter()
        .take_while(|b| matches!(b, b' ' | b'\t'))
        .any(|b| *b == b'\t')
    {
        return bytes.iter().take_while(|b| **b == b' ').count();
    }
    let cur: usize = p.cur_range().start().into();
    let start_col = p.cached_absolute_column_at(cur);
    let mut column = start_col;
    for c in rest.chars() {
        match c {
            ' ' => column += 1,
            '\t' => column += TAB_STOP_SPACES - (column % TAB_STOP_SPACES),
            _ => break,
        }
    }
    column - start_col
}

/// Measure indentation between the current virtual line start and cursor.
///
/// This is needed after consuming a quote prefix: the lexer can leave the
/// remaining indentation bundled with the following marker token, so token
/// walking alone cannot recover the already-consumed quote-prefix boundary.
fn virtual_line_indent_before_current(p: &MarkdownParser) -> Option<usize> {
    let virtual_start: usize = p.state().virtual_line_start?.into();
    let current: usize = p.cur_range().start().into();
    if virtual_start >= current {
        return None;
    }

    let source = p.source().source_text();
    let text = source.get(virtual_start..current)?;
    if !text.chars().all(|c| c == ' ' || c == '\t') {
        return None;
    }

    let mut column = 0usize;
    for c in text.chars() {
        match c {
            ' ' => column += 1,
            '\t' => column += TAB_STOP_SPACES - (column % TAB_STOP_SPACES),
            _ => return None,
        }
    }
    Some(column)
}

fn quote_only_line_indent_at_current(p: &MarkdownParser, depth: usize) -> Option<usize> {
    if depth == 0 {
        return None;
    }

    let mut start: usize = p.cur_range().start().into();
    let source = p.source().source_text();
    let bytes = source.as_bytes();
    while start > 0 && bytes[start - 1] != b'\n' && bytes[start - 1] != b'\r' {
        start -= 1;
    }
    let line_end = source[start..]
        .find('\n')
        .map_or(source.len(), |offset| start + offset);

    let mut i = super::quote::skip_quote_prefixes_in_line(p, start, line_end, depth)?;

    let start_column = p.cached_absolute_column_at(i);
    let mut column = start_column;
    while i < line_end {
        match bytes[i] {
            b' ' => {
                column += 1;
                i += 1;
            }
            b'\t' => {
                column += TAB_STOP_SPACES - (column % TAB_STOP_SPACES);
                i += 1;
            }
            _ => return None,
        }
    }

    Some(column - start_column)
}

fn next_quote_content_indent(p: &MarkdownParser, depth: usize) -> Option<usize> {
    if depth == 0 {
        return None;
    }

    let source = p.source().source_text();
    let bytes = source.as_bytes();
    let mut line_start: usize = p.cur_range().start().into();
    while line_start > 0 && bytes[line_start - 1] != b'\n' && bytes[line_start - 1] != b'\r' {
        line_start -= 1;
    }

    loop {
        let newline_index = source[line_start..]
            .find('\n')
            .map(|offset| line_start + offset);
        let mut line_end = newline_index.unwrap_or(source.len());
        if line_end > line_start && bytes[line_end - 1] == b'\r' {
            line_end -= 1;
        }

        let mut i = super::quote::skip_quote_prefixes_in_line(p, line_start, line_end, depth)?;

        let start_column = p.cached_absolute_column_at(i);
        let mut column = start_column;
        while i < line_end {
            match bytes[i] {
                b' ' => {
                    column += 1;
                    i += 1;
                }
                b'\t' => {
                    column += TAB_STOP_SPACES - (column % TAB_STOP_SPACES);
                    i += 1;
                }
                _ => return Some(column - start_column),
            }
        }

        let newline_index = newline_index?;
        line_start = newline_index + 1;
    }
}

// #region Supporting types for `parse_list_item_block_content`

/// Outcome of a loop-body phase in the list-item parser.
enum LoopAction {
    Break,
    Continue,
    FallThrough,
}

/// Result of blank-line handling in the list-item loop.
///
/// Replaces a raw `(LoopAction, bool)` tuple so the meaning of each field
/// is self-documenting at every call site.
struct BlankLineOutcome {
    action: LoopAction,
    /// Whether the current line started with a block-quote prefix (`>`).
    /// The orchestrator needs this to consume the prefix after fall-through.
    line_has_quote_prefix: bool,
    /// Whether the current line, inside a block quote, starts without the
    /// prefix of the innermost quote, and no nested list item consumed that
    /// prefix earlier. Set only on fall-through.
    line_lacks_quote_prefix: bool,
}

impl BlankLineOutcome {
    fn resolved(action: LoopAction) -> Self {
        Self {
            action,
            line_has_quote_prefix: false,
            line_lacks_quote_prefix: false,
        }
    }

    fn with_prefix(action: LoopAction, has_prefix: bool) -> Self {
        Self {
            action,
            line_has_quote_prefix: has_prefix,
            line_lacks_quote_prefix: false,
        }
    }
}

/// Whether `virtual_line_start` needs to be restored after parsing a block.
enum VirtualLineRestore {
    /// No restore needed.
    None,
    /// Restore to the given value after parsing the continuation block.
    Restore(Option<TextSize>),
}

/// How the current continuation line should be parsed after indentation checks.
enum ContinuationParseMode {
    AnyBlock,
    Paragraph,
}

/// Result of the continuation-indent check.
struct ContinuationResult {
    action: LoopAction,
    /// Whether virtual_line_start must be restored after parsing the block.
    restore: VirtualLineRestore,
    parse_mode: ContinuationParseMode,
}

/// Mutable loop state for `parse_list_item_block_content`.
struct ListItemLoopState {
    has_blank_line: bool,
    last_was_blank: bool,
    last_block_was_paragraph: bool,
    last_block_was_link_reference: bool,
    first_line: bool,
    required_indent: usize,
    marker_indent: usize,
    parent_marker_kind: Option<MarkdownSyntaxKind>,
    parent_ordered_delim: Option<char>,
}

impl ListItemLoopState {
    fn new(p: &MarkdownParser) -> Self {
        Self {
            has_blank_line: false,
            last_was_blank: false,
            last_block_was_paragraph: false,
            last_block_was_link_reference: false,
            first_line: true,
            required_indent: p.state().list_item_required_indent,
            marker_indent: p.state().list_item_marker_indent,
            parent_marker_kind: p.state().list_item_marker_kind,
            parent_ordered_delim: p.state().list_item_ordered_delim,
        }
    }

    /// Record that a block-level construct was parsed on the first line.
    fn record_first_line_block(&mut self) {
        self.last_block_was_paragraph = false;
        self.last_block_was_link_reference = false;
        self.last_was_blank = false;
        self.first_line = false;
    }

    /// Record that a blank line was encountered.
    fn record_blank(&mut self) {
        self.has_blank_line = true;
        self.last_was_blank = true;
    }
}

/// Nested list marker kind detected on the first line.
enum NestedListMarker {
    Bullet,
    Ordered,
}

// #endregion

// #region Helper functions for `parse_list_item_block_content`

/// Handle all blank-line detection and classification (phases 1-5).
///
/// Orchestrates five phase-specific helpers, returning early when any phase
/// produces a decisive `Break` or `Continue`. `FallThrough` means no
/// blank-line handling applied and the caller should proceed to subsequent
/// phases.
fn handle_blank_lines(p: &mut MarkdownParser, state: &mut ListItemLoopState) -> BlankLineOutcome {
    let quote_depth = p.state().block_quote_depth;

    // Phase 1: Quote depth early exit.
    if let Some(outcome) = blank_line_phase_quote_depth_exit(p, state, quote_depth) {
        return outcome;
    }

    // Phase 2: Quote-only blank line (e.g., ">>").
    if let Some(outcome) = blank_line_phase_quote_only_blank(p, state, quote_depth) {
        return outcome;
    }

    let newline_has_quote_prefix = quote_depth > 0
        && p.at(NEWLINE)
        && (((p.is_at_line_start() || p.has_preceding_line_break())
            && has_quote_prefix(p, quote_depth))
            || (state.last_block_was_link_reference
                && p.lookahead(|p| {
                    p.bump(NEWLINE);
                    has_quote_prefix(p, quote_depth)
                })));

    // Phase 3: Non-quote blank line classification.
    if let Some(outcome) = blank_line_phase_non_quote_classify(p, state, newline_has_quote_prefix) {
        return outcome;
    }

    // Phases 4-5 share a quote-prefix check. A nested list item can consume
    // the prefixes of a line that it then leaves to this item. Probing again
    // would take a `>` in the line's content for a continuation prefix, as in
    // the second `>` of `> - one\n>   - nested\n> > quoted`.
    let is_quoted_line_start =
        quote_depth > 0 && (p.is_at_line_start() || p.has_preceding_line_break());
    let prefix_was_consumed =
        is_quoted_line_start && line_has_quote_prefix_at_current(p, quote_depth);
    let line_has_quote_prefix = is_quoted_line_start
        && !prefix_was_consumed
        && (has_quote_prefix(p, quote_depth)
            || quote_only_line_indent_at_current(p, quote_depth).is_some());

    // Phase 4: Quote-only line after prefix.
    if let Some(outcome) =
        blank_line_phase_quote_only_after_prefix(p, state, quote_depth, line_has_quote_prefix)
    {
        return outcome;
    }

    // Phase 5: Blank line after prefix with indent checks.
    let mut outcome = blank_line_phase_after_prefix(p, state, quote_depth, line_has_quote_prefix);
    outcome.line_lacks_quote_prefix = matches!(outcome.action, LoopAction::FallThrough)
        && is_quoted_line_start
        && !prefix_was_consumed
        && !line_has_quote_prefix;
    outcome
}

/// Phase 1: If past the first line and the next quoted content has
/// insufficient indent, break out of the list item.
///
/// Exception: blank `>` continuation lines before a sibling list item
/// must not break here — fall through so Phase 4 consumes the blank
/// and `check_continuation_indent` breaks at the marker position.
fn blank_line_phase_quote_depth_exit(
    p: &mut MarkdownParser,
    state: &ListItemLoopState,
    quote_depth: usize,
) -> Option<BlankLineOutcome> {
    if !state.first_line
        && quote_depth > 0
        && quote_only_line_indent_at_current(p, quote_depth).is_some()
        && let Some(next_indent) = next_quote_content_indent(p, quote_depth)
        && next_indent < state.required_indent
    {
        // Sibling list item after blank `>` lines — fall through.
        if next_indent <= state.marker_indent + MAX_BLOCK_PREFIX_INDENT
            && next_quoted_content_continues_same_list(p, state, quote_depth)
        {
            return None;
        }
        return Some(BlankLineOutcome::resolved(LoopAction::Break));
    }
    None
}

/// Check if the next non-blank quoted content is a list item of the same
/// type and marker/delimiter at the current marker indent.
fn next_quoted_content_continues_same_list(
    p: &mut MarkdownParser,
    state: &ListItemLoopState,
    quote_depth: usize,
) -> bool {
    p.lookahead(|p| {
        loop {
            if !has_quote_prefix(p, quote_depth) {
                return false;
            }
            consume_quote_prefix_without_virtual(p, quote_depth);

            let is_blank = p.lookahead(|p| {
                while p.at(MD_TEXTUAL_LITERAL) && is_whitespace_only(p.cur_text()) {
                    p.bump(MD_TEXTUAL_LITERAL);
                }
                p.at(NEWLINE) || p.at(T![EOF])
            });

            if !is_blank {
                let prev_virtual = p.state().virtual_line_start;
                p.state_mut().virtual_line_start = Some(p.cur_range().start());
                let is_item = if let Some(current) = state.parent_marker_kind {
                    if !at_bullet_list_item_with_base_indent(p, state.marker_indent) {
                        false
                    } else {
                        matches!(current_bullet_marker(p), Some(next) if current == next)
                    }
                } else if let Some(current_delim) = state.parent_ordered_delim {
                    if !at_order_list_item_with_base_indent(p, state.marker_indent) {
                        false
                    } else {
                        matches!(current_ordered_delim(p), Some(next) if current_delim == next)
                    }
                } else {
                    false
                };
                p.state_mut().virtual_line_start = prev_virtual;
                return is_item;
            }

            while p.at(MD_TEXTUAL_LITERAL) && is_whitespace_only(p.cur_text()) {
                p.bump(MD_TEXTUAL_LITERAL);
            }
            if p.at(NEWLINE) {
                p.bump(NEWLINE);
                continue;
            }
            return false;
        }
    })
}

/// Phase 2: Detect quote-only blank lines (e.g., a line that is just `>>`).
///
/// Bumps the newline, consumes the quote prefix and trailing whitespace,
/// then records a blank line in `state`.
fn blank_line_phase_quote_only_blank(
    p: &mut MarkdownParser,
    state: &mut ListItemLoopState,
    quote_depth: usize,
) -> Option<BlankLineOutcome> {
    if state.first_line || quote_depth == 0 || !p.at(NEWLINE) {
        return None;
    }

    let is_quote_blank_line = p.lookahead(|p| {
        p.bump(NEWLINE);
        if !has_quote_prefix(p, quote_depth) {
            return false;
        }
        consume_quote_prefix_without_virtual(p, quote_depth);
        while p.at(MD_TEXTUAL_LITERAL) && is_whitespace_only(p.cur_text()) {
            p.bump(MD_TEXTUAL_LITERAL);
        }
        p.at(NEWLINE) || p.at(T![EOF])
    });

    if is_quote_blank_line && next_quote_content_indent(p, quote_depth).is_none() {
        return Some(BlankLineOutcome::resolved(LoopAction::Break));
    }

    if is_quote_blank_line {
        let m = p.start();
        p.bump(NEWLINE);
        m.complete(p, MD_NEWLINE);
        consume_quote_prefix(p, quote_depth);
        consume_blank_line(p);
        state.record_blank();
        state.first_line = false;
        return Some(BlankLineOutcome::resolved(LoopAction::Continue));
    }

    None
}

/// Phase 3: Classify a non-quote blank line.
///
/// Only applies when past the first line, at a newline that is not a
/// document-level blank line and has no quote prefix.
fn blank_line_phase_non_quote_classify(
    p: &mut MarkdownParser,
    state: &mut ListItemLoopState,
    newline_has_quote_prefix: bool,
) -> Option<BlankLineOutcome> {
    if state.first_line || !p.at(NEWLINE) || p.is_at_blank_line() || newline_has_quote_prefix {
        return None;
    }

    // When inside a blockquote, a blank line without a quote prefix escapes
    // the container. Break without recording the blank — it belongs to the
    // inter-block gap, not to this list's tightness.
    let quote_depth = p.state().block_quote_depth;
    if quote_depth > 0 {
        return Some(BlankLineOutcome::resolved(LoopAction::Break));
    }

    let action = classify_blank_line(
        p,
        state.required_indent,
        state.marker_indent,
        state.parent_marker_kind,
        state.parent_ordered_delim,
    );
    let is_blank = list_newline_is_blank_line(p);
    let result = apply_blank_line_action(p, state, action, is_blank);
    Some(BlankLineOutcome::resolved(result))
}

/// Phase 4: Handle a quote-only line (only whitespace after the quote prefix).
///
/// Consumes the prefix and blank content, then records a blank in `state`.
fn blank_line_phase_quote_only_after_prefix(
    p: &mut MarkdownParser,
    state: &mut ListItemLoopState,
    quote_depth: usize,
    line_has_quote_prefix: bool,
) -> Option<BlankLineOutcome> {
    if !line_has_quote_prefix {
        return None;
    }

    let is_quote_only_line = p.lookahead(|p| {
        consume_quote_prefix_without_virtual(p, quote_depth);
        while p.at(MD_TEXTUAL_LITERAL) && is_whitespace_only(p.cur_text()) {
            p.bump(MD_TEXTUAL_LITERAL);
        }
        p.at(NEWLINE) || p.at(T![EOF])
    });

    if is_quote_only_line && next_quote_content_indent(p, quote_depth).is_none() {
        return Some(BlankLineOutcome::resolved(LoopAction::Break));
    }

    if is_quote_only_line {
        consume_quote_prefix(p, quote_depth);
        consume_blank_line(p);
        if !state.first_line {
            state.has_blank_line = true;
        }
        state.last_was_blank = true;
        state.first_line = false;
        return Some(BlankLineOutcome::with_prefix(
            LoopAction::Continue,
            line_has_quote_prefix,
        ));
    }

    None
}

/// Phase 5: Blank line after prefix with indent checks.
///
/// Handles first-line fall-through, quoted indent sufficiency checks,
/// and classification via `classify_blank_line` / `classify_blank_line_in_quote`.
fn blank_line_phase_after_prefix(
    p: &mut MarkdownParser,
    state: &mut ListItemLoopState,
    quote_depth: usize,
    line_has_quote_prefix: bool,
) -> BlankLineOutcome {
    let blank_line_after_prefix = if line_has_quote_prefix {
        p.lookahead(|p| {
            consume_quote_prefix_without_virtual(p, quote_depth);
            at_blank_line_after_prefix(p)
        })
    } else {
        at_blank_line_after_prefix(p)
    };

    // On the first line, if at a blank line at NEWLINE (or MD_HARD_LINE_LITERAL,
    // which is spaces+newline), fall through to handle_first_line_marker_only.
    if state.first_line && blank_line_after_prefix && (p.at(NEWLINE) || p.at(MD_HARD_LINE_LITERAL))
    {
        return BlankLineOutcome::with_prefix(LoopAction::FallThrough, line_has_quote_prefix);
    }

    if (p.is_at_line_start() || line_has_quote_prefix) && blank_line_after_prefix {
        if line_has_quote_prefix
            && quote_only_line_indent_at_current(p, quote_depth).is_some()
            && let Some(next_indent) = next_quote_content_indent(p, quote_depth)
        {
            if next_indent >= state.required_indent {
                consume_quote_prefix(p, quote_depth);
                consume_blank_line(p);
                if !state.first_line {
                    state.has_blank_line = true;
                }
                state.last_was_blank = true;
                state.first_line = false;
                return BlankLineOutcome::with_prefix(LoopAction::Continue, line_has_quote_prefix);
            } else {
                return BlankLineOutcome::with_prefix(LoopAction::Break, line_has_quote_prefix);
            }
        }
        let marker_line_break = state.first_line;
        let action = if quote_depth > 0 {
            classify_blank_line_in_quote(
                p,
                state.required_indent,
                state.marker_indent,
                quote_depth,
                state.parent_marker_kind,
                state.parent_ordered_delim,
            )
        } else {
            classify_blank_line(
                p,
                state.required_indent,
                state.marker_indent,
                state.parent_marker_kind,
                state.parent_ordered_delim,
            )
        };
        let result = apply_blank_line_action_with_prefix(
            p,
            state,
            action,
            line_has_quote_prefix,
            quote_depth,
            marker_line_break,
        );
        return BlankLineOutcome::with_prefix(result, line_has_quote_prefix);
    }

    BlankLineOutcome::with_prefix(LoopAction::FallThrough, line_has_quote_prefix)
}

/// Apply a `BlankLineAction` from phase 3 (non-quote blank line classification).
fn apply_blank_line_action(
    p: &mut MarkdownParser,
    state: &mut ListItemLoopState,
    action: BlankLineAction,
    is_blank: bool,
) -> LoopAction {
    match action {
        BlankLineAction::ContinueItem => {
            consume_blank_line(p);
            if is_blank {
                state.has_blank_line = true;
            }
            state.last_was_blank = is_blank;
            LoopAction::Continue
        }
        BlankLineAction::EndItemAfterBlank => {
            // Consume all separator newlines so they live inside this item's
            // block list rather than leaking out as MdBulletList siblings.
            consume_all_blank_lines(p);
            state.record_blank();
            LoopAction::Break
        }
        BlankLineAction::EndItemAtBoundary => {
            consume_blank_line(p);
            if is_blank {
                state.has_blank_line = true;
                state.last_was_blank = true;
            }
            LoopAction::Break
        }
        BlankLineAction::EndItemBeforeBlank => LoopAction::Break,
    }
}

/// Apply a `BlankLineAction` from phase 5 (blank line after prefix).
fn apply_blank_line_action_with_prefix(
    p: &mut MarkdownParser,
    state: &mut ListItemLoopState,
    action: BlankLineAction,
    line_has_quote_prefix: bool,
    quote_depth: usize,
    marker_line_break: bool,
) -> LoopAction {
    match action {
        BlankLineAction::ContinueItem => {
            if line_has_quote_prefix {
                consume_quote_prefix(p, quote_depth);
            }
            consume_blank_line(p);
            if !marker_line_break {
                state.has_blank_line = true;
            }
            state.last_was_blank = true;
            state.first_line = false;
            LoopAction::Continue
        }
        BlankLineAction::EndItemAfterBlank | BlankLineAction::EndItemAtBoundary => {
            // In the blank_line_after_prefix path, we know there's an
            // actual blank line, so EndItemAtBoundary behaves like EndItemAfterBlank.
            if line_has_quote_prefix {
                consume_quote_prefix(p, quote_depth);
                consume_blank_line(p);
            } else if matches!(action, BlankLineAction::EndItemAfterBlank) {
                // Outside a block quote, absorb every separator newline so they
                // stay inside this item rather than leaking as MdBulletList
                // siblings. Quote contexts keep the single-line behavior because
                // each line still carries its own `>` prefix.
                consume_all_blank_lines(p);
            } else {
                consume_blank_line(p);
            }
            if !marker_line_break {
                state.has_blank_line = true;
            }
            state.last_was_blank = true;
            LoopAction::Break
        }
        BlankLineAction::EndItemBeforeBlank => LoopAction::Break,
    }
}

/// Handle the first line when at NEWLINE (or MD_HARD_LINE_LITERAL) with no
/// inline content (marker-only).
///
/// MD_HARD_LINE_LITERAL is a combined spaces+newline token that the lexer
/// produces when 2+ trailing spaces precede a newline. In list-marker context
/// it semantically represents an empty first line.
///
/// Returns `Break` if the item is empty, `Continue` if the next line should be
/// processed, or `FallThrough` if this phase doesn't apply.
fn handle_first_line_marker_only(
    p: &mut MarkdownParser,
    state: &mut ListItemLoopState,
) -> LoopAction {
    let at_hard_line = p.at(MD_HARD_LINE_LITERAL);
    if !state.first_line || (!p.at(NEWLINE) && !at_hard_line) {
        return LoopAction::FallThrough;
    }

    let next_is_sibling = p.lookahead(|p| {
        if at_hard_line {
            p.bump(MD_HARD_LINE_LITERAL);
        } else {
            p.bump(NEWLINE);
        }
        if p.is_at_line_start() {
            at_bullet_list_item_with_base_indent(p, state.marker_indent)
                || at_order_list_item_with_base_indent(p, state.marker_indent)
        } else {
            false
        }
    });

    // Marker-only line: emit the newline as an explicit MdNewline node.
    // For MD_HARD_LINE_LITERAL, remap to NEWLINE — the trailing spaces are
    // insignificant whitespace on an otherwise empty line.
    let newline_m = p.start();
    if at_hard_line {
        p.bump_remap(NEWLINE);
    } else {
        p.bump(NEWLINE);
    }
    newline_m.complete(p, MD_NEWLINE);
    state.first_line = false;
    state.last_was_blank = false;
    p.state_mut().task_list_item_allowed = false;

    if next_is_sibling {
        return LoopAction::Continue;
    }

    // Now check if we're at a blank line (the line immediately after marker is empty).
    // A marker-only line followed by a blank line always ends *this* item.
    let now_at_blank_line = p.lookahead(|p| {
        while p.at(MD_TEXTUAL_LITERAL) && is_whitespace_only(p.cur_text()) {
            p.bump(MD_TEXTUAL_LITERAL);
        }
        p.at(NEWLINE) || p.at(T![EOF])
    });

    if now_at_blank_line {
        // Per CommonMark §5.3 (example 315), an empty item followed by a blank
        // line does NOT end the *list* when a same-marker item continues after
        // the blank — the items stay one list that becomes loose. Absorb the
        // separator blank line(s) into this empty item (so they don't leak as
        // direct MdBulletList siblings) and record the blank so the list is
        // marked loose.
        let continues_same_marker = if state.parent_marker_kind.is_some() {
            has_bullet_item_after_blank_lines_at_indent(p, state.marker_indent)
                && !marker_changes_after_blank_lines(p, state.parent_marker_kind)
        } else if state.parent_ordered_delim.is_some() {
            has_ordered_item_after_blank_lines_at_indent(p, state.marker_indent)
                && !delim_changes_after_blank_lines(p, state.parent_ordered_delim)
        } else {
            false
        };
        if continues_same_marker {
            consume_all_blank_lines(p);
            state.has_blank_line = true;
            state.last_was_blank = true;
        }
        return LoopAction::Break;
    }

    LoopAction::Continue
}

/// Parse block-level constructs on the first line of a list item.
///
/// Handles: fenced code, HTML block, ATX heading, blockquote, thematic break,
/// nested list, and indent code block. Returns `Continue` if a block was parsed,
/// `FallThrough` if none matched.
fn parse_first_line_blocks(
    p: &mut MarkdownParser,
    state: &mut ListItemLoopState,
    spaces_after_marker: usize,
) -> LoopAction {
    if !state.first_line {
        return LoopAction::FallThrough;
    }

    let block_start_byte = first_non_indent_byte(p);
    let block_start_dispatch = block_start_byte.map(lookup_byte);
    let block_start_is_underscore =
        matches!(block_start_dispatch, Some(IDT)) && block_start_byte == Some(b'_');

    let fenced_code_start = matches!(block_start_dispatch, Some(TPL | TLD))
        && p.lookahead(|p| {
            while p.at(MD_TEXTUAL_LITERAL) && is_whitespace_only(p.cur_text()) {
                p.bump(MD_TEXTUAL_LITERAL);
            }
            if p.at(TRIPLE_BACKTICK) || p.at(TRIPLE_TILDE) {
                return true;
            }
            (p.at(BACKTICK) || p.at(TILDE)) && p.cur_text().len() >= MIN_FENCE_RUN_LENGTH
        });

    if fenced_code_start {
        let parsed = with_virtual_line_start(p, p.cur_range().start(), parse_fenced_code_block);
        if parsed.is_present() {
            state.record_first_line_block();
            return LoopAction::Continue;
        }
    }

    let html_block_start = matches!(block_start_dispatch, Some(LSS))
        && p.lookahead(|p| with_virtual_line_start(p, p.cur_range().start(), at_html_block));

    if html_block_start {
        let parsed = with_virtual_line_start(p, p.cur_range().start(), parse_html_block);
        if parsed.is_present() {
            state.record_first_line_block();
            return LoopAction::Continue;
        }
    }

    if matches!(block_start_dispatch, Some(HAS)) && parse_first_line_atx_heading(p, state) {
        return LoopAction::Continue;
    }

    if matches!(block_start_dispatch, Some(MOR)) && parse_first_line_blockquote(p, state) {
        return LoopAction::Continue;
    }

    let link_block_start = matches!(block_start_dispatch, Some(BTO))
        && with_virtual_line_start(p, p.cur_range().start(), at_link_block_start);

    if link_block_start {
        let parsed = with_virtual_line_start(p, p.cur_range().start(), parse_link_block);
        if parsed.is_present() {
            p.state_mut().link_reference_definition_continuation = true;
            let before_dash_thematic_break = list_link_reference_before_dash_thematic_break(p);
            if before_dash_thematic_break {
                parse_empty_paragraph(p);
            }
            state.record_first_line_block();
            state.last_block_was_link_reference = true;
            return LoopAction::Continue;
        }
    }

    let is_thematic_break = (matches!(block_start_dispatch, Some(MIN | MUL))
        || block_start_is_underscore)
        && p.lookahead(|p| {
            while p.at(MD_TEXTUAL_LITERAL) && is_whitespace_only(p.cur_text()) {
                p.bump(MD_TEXTUAL_LITERAL);
            }
            if p.at(MD_THEMATIC_BREAK_LITERAL) {
                return true;
            }
            is_thematic_break_pattern(p)
        });

    if is_thematic_break && parse_thematic_break_block(p).is_present() {
        state.record_first_line_block();
        return LoopAction::Continue;
    }

    let nested_marker = if matches!(block_start_dispatch, Some(MIN | MUL | PLS | ZER | DIG)) {
        p.lookahead(|p| {
            while p.at(MD_TEXTUAL_LITERAL) && is_whitespace_only(p.cur_text()) {
                p.bump(MD_TEXTUAL_LITERAL);
            }

            if p.at(MD_ORDERED_LIST_MARKER) {
                p.bump(MD_ORDERED_LIST_MARKER);
                return marker_followed_by_whitespace_or_eol(p)
                    .then_some(NestedListMarker::Ordered);
            }

            if p.at(MD_SETEXT_UNDERLINE_LITERAL) && is_single_dash_setext_marker(p.cur_text()) {
                p.bump(MD_SETEXT_UNDERLINE_LITERAL);
                return marker_followed_by_whitespace_or_eol(p).then_some(NestedListMarker::Bullet);
            }

            if p.at(T![-]) || p.at(T![*]) || p.at(T![+]) {
                p.bump(p.cur());
                return marker_followed_by_whitespace_or_eol(p).then_some(NestedListMarker::Bullet);
            }

            if p.at(MD_TEXTUAL_LITERAL) && is_textual_bullet_marker(p.cur_text()) {
                p.bump(MD_TEXTUAL_LITERAL);
                return marker_followed_by_whitespace_or_eol(p).then_some(NestedListMarker::Bullet);
            }

            if p.at(MD_TEXTUAL_LITERAL) && textual_starts_with_ordered_marker(p.cur_text()) {
                p.bump(MD_TEXTUAL_LITERAL);
                return Some(NestedListMarker::Ordered);
            }

            None
        })
    } else {
        None
    };

    if let Some(nested_marker) = nested_marker {
        let prev_virtual = p.state().virtual_line_start;
        let prev_required = p.state().list_item_required_indent;
        p.state_mut().virtual_line_start = Some(p.cur_range().start());
        p.state_mut().list_item_required_indent = 0;

        let parsed = match nested_marker {
            NestedListMarker::Bullet => parse_bullet_list_item(p),
            NestedListMarker::Ordered => {
                p.set_force_ordered_list_marker(true);
                p.force_relex_regular();
                let parsed = parse_order_list_item(p);
                p.set_force_ordered_list_marker(false);
                parsed
            }
        };
        if parsed.is_absent() {
            let parsed = parse_any_block_with_indent_code_policy(p, true);
            state.last_block_was_paragraph = if let Present(ref marker) = parsed {
                is_paragraph_like(marker.kind(p))
            } else {
                false
            };
        } else {
            if p.take_last_list_ends_with_blank() {
                state.has_blank_line = true;
                state.last_was_blank = true;
            }
            state.last_block_was_paragraph = false;
        }
        state.first_line = false;

        restore_virtual_line_start_after_nested_list(p, prev_virtual);
        p.state_mut().list_item_required_indent = prev_required;
        return LoopAction::Continue;
    }

    // Indent code block (spaces_after_marker > INDENT_CODE_BLOCK_SPACES).
    // MDX has no indented code.
    if spaces_after_marker > INDENT_CODE_BLOCK_SPACES
        && MarkdownSyntaxFeatures::Mdx.is_unsupported(p)
    {
        parse_indent_code_block_in_list_first_line(p);
        state.record_first_line_block();
        return LoopAction::Continue;
    }

    LoopAction::FallThrough
}

/// Restore `virtual_line_start` to `prev_virtual` after parsing a nested list,
/// unless the list stopped at a virtual line start.
///
/// A list item consumes the block quote prefix of the next line before it
/// checks whether the line continues the item. When the line belongs to an
/// enclosing list instead, as `- two` does in `> - one\n>   - nested\n> - two`,
/// the virtual line start set after that prefix is the only record that the
/// cursor sits at the start of the line's content.
fn restore_virtual_line_start_after_nested_list(
    p: &mut MarkdownParser,
    prev_virtual: Option<TextSize>,
) {
    if p.state().virtual_line_start != Some(p.cur_range().start()) {
        p.state_mut().virtual_line_start = prev_virtual;
    }
}

fn list_link_reference_before_dash_thematic_break(p: &mut MarkdownParser) -> bool {
    if !p.at(NEWLINE) || p.is_at_blank_line() {
        return false;
    }

    let Some(line_start) = next_line_start_after_current_quote_prefixes(p) else {
        return false;
    };
    let source = p.source().source_text();
    let Some(line) = source.get(line_start..) else {
        return false;
    };
    let line_end = line.find(['\n', '\r']).unwrap_or(line.len());
    let line = &line[..line_end];
    let required_indent = p.state().list_item_required_indent;

    dash_thematic_break_after_required_indent(
        line,
        p.cached_absolute_column_at(line_start),
        required_indent,
    )
    .is_some()
}

fn next_line_start_after_current_quote_prefixes(p: &MarkdownParser) -> Option<usize> {
    let source = p.source().source_text();
    let current_line_end: usize = p.cur_range().start().into();
    let current_line_start = source[..current_line_end]
        .rfind(['\n', '\r'])
        .map_or(0, |index| index + 1);
    let quote_prefix_count = count_quote_prefixes(&source[current_line_start..current_line_end]);

    let next_line_start: usize = p.cur_range().end().into();
    if quote_prefix_count == 0 {
        return Some(next_line_start);
    }

    let next_line = source.get(next_line_start..)?;
    strip_quote_prefixes(next_line, quote_prefix_count).map(|offset| next_line_start + offset)
}

pub(crate) fn count_quote_prefixes(mut line: &str) -> usize {
    let mut count = 0usize;
    while let Some(offset) = strip_one_quote_prefix(line) {
        count += 1;
        line = &line[offset..];
    }
    count
}

pub(crate) fn strip_quote_prefixes(line: &str, count: usize) -> Option<usize> {
    let mut byte_offset = 0usize;
    for _ in 0..count {
        let offset = strip_one_quote_prefix(&line[byte_offset..])?;
        byte_offset += offset;
    }
    Some(byte_offset)
}

fn strip_one_quote_prefix(line: &str) -> Option<usize> {
    let mut byte_offset = 0usize;
    let mut column = 0usize;

    for c in line.chars() {
        let next_column = match c {
            ' ' => column + 1,
            '\t' => column + (TAB_STOP_SPACES - (column % TAB_STOP_SPACES)),
            _ => break,
        };
        if next_column > MAX_BLOCK_PREFIX_INDENT {
            break;
        }
        column = next_column;
        byte_offset += c.len_utf8();
    }

    if !line[byte_offset..].starts_with('>') {
        return None;
    }
    byte_offset += 1;

    if let Some(c) = line[byte_offset..].chars().next()
        && matches!(c, ' ' | '\t')
    {
        byte_offset += c.len_utf8();
    }

    Some(byte_offset)
}

fn current_line_dash_thematic_break_after_required_indent(
    p: &MarkdownParser,
    required_indent: usize,
) -> Option<usize> {
    let line_start = current_line_start_after_current_quote_prefixes(p)?;
    let source = p.source().source_text();
    let line = source.get(line_start..)?;
    let line_end = line.find(['\n', '\r']).unwrap_or(line.len());
    dash_thematic_break_after_required_indent(
        &line[..line_end],
        p.cached_absolute_column_at(line_start),
        required_indent,
    )
}

fn current_line_required_indent_byte_count(
    p: &MarkdownParser,
    required_indent: usize,
) -> Option<usize> {
    let line_start = current_line_start_after_current_quote_prefixes(p)?;
    let source = p.source().source_text();
    let line = source.get(line_start..)?;
    let start_column = p.cached_absolute_column_at(line_start);
    required_indent_byte_count(line, start_column, required_indent)
        .map(|(byte_offset, _)| byte_offset)
}

fn current_line_start_after_current_quote_prefixes(p: &MarkdownParser) -> Option<usize> {
    let source = p.source().source_text();
    let physical_line_start: usize = p.cur_range().start().into();
    let current_line_start = source[..physical_line_start]
        .rfind(['\n', '\r'])
        .map_or(0, |index| index + 1);
    let quote_prefix_count = count_quote_prefixes(&source[current_line_start..physical_line_start]);

    if quote_prefix_count == 0 {
        return Some(physical_line_start);
    }

    let current_line = source.get(physical_line_start..)?;
    strip_quote_prefixes(current_line, quote_prefix_count)
        .map(|offset| physical_line_start + offset)
        .or(Some(physical_line_start))
}

/// Measure the leading whitespace of `line` that covers `required_indent`
/// columns, returning its byte length and the columns it covers.
///
/// `start_column` is the absolute column where `line` begins. Tabs expand to
/// absolute tab stops, so a line that starts after a block quote prefix needs
/// it to measure tab widths correctly.
fn required_indent_byte_count(
    line: &str,
    start_column: usize,
    required_indent: usize,
) -> Option<(usize, usize)> {
    let mut byte_offset = 0usize;
    let mut column = start_column;
    let bytes = line.as_bytes();

    while column - start_column < required_indent {
        let byte = bytes.get(byte_offset)?;
        match byte {
            b' ' => column += 1,
            b'\t' => column += TAB_STOP_SPACES - (column % TAB_STOP_SPACES),
            _ => return None,
        }
        byte_offset += 1;
    }

    Some((byte_offset, column - start_column))
}

fn dash_thematic_break_after_required_indent(
    line: &str,
    start_column: usize,
    required_indent: usize,
) -> Option<usize> {
    let (mut byte_offset, indent_columns) =
        required_indent_byte_count(line, start_column, required_indent)?;
    let mut column = start_column + indent_columns;
    let item_content_column = start_column + required_indent;
    let bytes = line.as_bytes();

    let required_byte_offset = byte_offset;
    while let Some(byte) = bytes.get(byte_offset) {
        let next_column = match byte {
            b' ' => column + 1,
            b'\t' => column + (TAB_STOP_SPACES - (column % TAB_STOP_SPACES)),
            _ => break,
        };
        if next_column.saturating_sub(item_content_column) > MAX_BLOCK_PREFIX_INDENT {
            return None;
        }
        column = next_column;
        byte_offset += 1;
    }

    is_dash_only_thematic_break_line_text(&line[byte_offset..]).then_some(required_byte_offset)
}

fn is_dash_only_thematic_break_line_text(text: &str) -> bool {
    let mut dash_count = 0usize;
    for c in text.chars() {
        match c {
            '-' => dash_count += 1,
            ' ' | '\t' => {}
            _ => return false,
        }
    }

    dash_count >= MIN_THEMATIC_BREAK_RUN
}

/// Return whether the current line has an ordered marker, and whether it
/// starts with `1`, without asking the lexer to tokenize beyond the cursor.
fn ordered_marker_starting_with_one(p: &MarkdownParser) -> Option<bool> {
    let source = p.source_after_current().trim_start_matches([' ', '\t']);
    if !textual_starts_with_ordered_marker(source) {
        return None;
    }

    let starts_with_one = source
        .strip_prefix("1.")
        .or_else(|| source.strip_prefix("1)"))
        .is_some_and(|rest| rest.is_empty() || rest.starts_with([' ', '\t', '\r', '\n']));
    Some(starts_with_one)
}

/// Emit an explicit `MdContinuationIndent` covering exactly `indent` columns
/// at the current line start.
///
/// Used before recursing into a nested list item so the outer item's
/// continuation indent appears in the CST instead of being absorbed into
/// the child marker's pre-marker indent (CommonMark §5.2).
fn emit_required_continuation_indent(p: &mut MarkdownParser, indent: usize) {
    let ci_m = p.start();
    if let Some(indent_bytes) = current_line_required_indent_byte_count(p, indent) {
        p.parse_indent_token_list_bytes(indent_bytes);
    } else {
        p.emit_line_indent(indent);
    }
    ci_m.complete(p, MD_CONTINUATION_INDENT);
}

/// Parse an ATX heading on the first line of list item content.
/// Returns `true` if a heading was parsed.
fn parse_first_line_atx_heading(p: &mut MarkdownParser, state: &mut ListItemLoopState) -> bool {
    // Inside a list item, `# Bar` sits mid-line, so the lexer produces one
    // plain-text token for it. Re-lex it as if it were at a line start so the
    // `#` becomes its own token again (same approach as quote.rs).
    // This must happen before the lookahead below, because re-lexing clears
    // any buffered lookahead.
    if p.at(MD_TEXTUAL_LITERAL) && p.cur_text().starts_with('#') {
        p.force_relex_at_line_start();
    }

    let start = p.cur_range().start();
    let parsed = with_virtual_line_start(p, start, parse_header);
    if parsed.is_present() {
        state.record_first_line_block();
        true
    } else {
        false
    }
}

/// Parse a blockquote on the first line of list item content.
/// Returns `true` if a blockquote was parsed.
fn parse_first_line_blockquote(p: &mut MarkdownParser, state: &mut ListItemLoopState) -> bool {
    let blockquote_start = p.lookahead(|p| {
        while p.at(MD_TEXTUAL_LITERAL) && is_whitespace_only(p.cur_text()) {
            p.bump(MD_TEXTUAL_LITERAL);
        }
        p.at(T![>]) || (p.at(MD_TEXTUAL_LITERAL) && p.cur_text() == ">")
    });

    if !blockquote_start {
        return false;
    }

    let prev_virtual = p.state().virtual_line_start;
    let prev_required = p.state().list_item_required_indent;
    p.state_mut().virtual_line_start = Some(p.cur_range().start());
    p.state_mut().list_item_required_indent = 0;

    let parsed = if p.at(MD_TEXTUAL_LITERAL) && p.cur_text() == ">" {
        let quote_m = p.start();

        // Wrap `>` and optional space in a proper MdQuotePrefix node
        let prefix_m = p.start();
        let indent_m = p.start();
        indent_m.complete(p, MD_QUOTE_INDENT_LIST);
        p.bump_remap(T![>]);
        p.state_mut().block_quote_depth += 1;
        let prev_open_quote = open_quote(p, prev_required);

        let has_indented_code = at_quote_indented_code_start(p);
        let marker_space = emit_optional_marker_space(p, has_indented_code);
        prefix_m.complete(p, MD_QUOTE_PREFIX);
        p.set_virtual_line_start();

        parse_quote_block_list(p);

        p.state_mut().open_quote = prev_open_quote;
        p.state_mut().block_quote_depth -= 1;
        let completed = quote_m.complete(p, MD_QUOTE);
        let range = completed.range(p);
        let indent = 1 + if marker_space { 1 } else { 0 };
        p.record_quote_indent(range, indent);

        state.record_first_line_block();
        true
    } else {
        // T![>] case: parse_quote can handle it directly
        let parsed = parse_quote_in_container(p, prev_required);
        if parsed.is_present() {
            state.record_first_line_block();
            true
        } else {
            false
        }
    };

    p.state_mut().virtual_line_start = prev_virtual;
    p.state_mut().list_item_required_indent = prev_required;
    parsed
}

fn at_current_line_block_interrupt(p: &mut MarkdownParser) -> bool {
    with_virtual_line_start(p, p.cur_range().start(), at_block_interrupt)
}

fn at_current_line_link_reference_definition(p: &mut MarkdownParser) -> bool {
    with_virtual_line_start(p, p.cur_range().start(), at_link_block)
}

/// After the first line, verify indent level for continuation.
///
/// Handles nested list detection at sufficient indent, sibling/block interrupt
/// at insufficient indent, and lazy continuation.
///
/// Returns `ContinuationResult`. `FallThrough` means indent checks passed and
/// the caller should proceed to parse the block.
fn check_continuation_indent(
    p: &mut MarkdownParser,
    state: &mut ListItemLoopState,
    line_started_with_quote_prefix: bool,
    prev_was_blank: bool,
) -> ContinuationResult {
    if state.first_line || (!p.is_at_line_start() && !line_started_with_quote_prefix) {
        return ContinuationResult {
            action: LoopAction::FallThrough,
            restore: VirtualLineRestore::None,
            parse_mode: ContinuationParseMode::AnyBlock,
        };
    }

    let indent = line_indent_from_current(p).max(
        virtual_line_indent_before_current(p)
            .filter(|_| line_started_with_quote_prefix)
            .unwrap_or(0),
    );
    if indent < state.marker_indent {
        // Below the marker indent. Lazy continuation is still allowed for
        // plain-text lines per CommonMark §5.2; list item starts and block
        // interrupts must break.
        let base_indent = enclosing_list_content_indent(p, indent);
        let can_lazy = state.last_block_was_paragraph
            && !at_list_item_with_base_indent(p, base_indent)
            && !at_current_line_block_interrupt(p);
        if !can_lazy {
            return ContinuationResult {
                action: LoopAction::Break,
                restore: VirtualLineRestore::None,
                parse_mode: ContinuationParseMode::AnyBlock,
            };
        }
        // Fall through: the insufficient-indent branch below handles the
        // lazy continuation emit.
    }

    if indent >= state.required_indent {
        let allow_indent_code_block = !state.last_block_was_paragraph || prev_was_blank;
        let is_indent_code_block =
            allow_indent_code_block && indent >= state.required_indent + INDENT_CODE_BLOCK_SPACES;
        if !is_indent_code_block {
            let prev_virtual = p.state().virtual_line_start;
            p.state_mut().virtual_line_start = Some(p.cur_range().start());

            // Detect nested list markers before emitting indentation because
            // at_*_list_item uses the original leading whitespace.
            let nested_marker =
                continuation_list_marker_with_base_indent(p, list_marker_base_indent(p));
            let starts_nested_bullet =
                matches!(nested_marker, Some(ContinuationListMarker::Bullet));
            let mut starts_nested_ordered =
                matches!(nested_marker, Some(ContinuationListMarker::Ordered));
            let mut starts_nested_ordered_textual =
                matches!(nested_marker, Some(ContinuationListMarker::TextualOrdered));

            // CommonMark §5.2: ordered markers that do not start with `1`
            // cannot interrupt an ongoing paragraph. Detect any ordered
            // marker on the line, even when at_order_list_item misses it at
            // this base indent, then verify whether it starts with `1`.
            let force_paragraph_continuation = state.last_block_was_paragraph
                && !prev_was_blank
                && !starts_nested_bullet
                && ordered_marker_starting_with_one(p) == Some(false);
            if force_paragraph_continuation {
                // Clear nested ordered matches so the line is parsed as
                // paragraph continuation below instead of as a child list.
                starts_nested_ordered = false;
                starts_nested_ordered_textual = false;
            }

            if starts_nested_bullet || starts_nested_ordered || starts_nested_ordered_textual {
                // CommonMark §5.2: all leading columns before a nested list
                // marker belong to the outer item's continuation. Emit them
                // before recursing so the child marker prefix starts at the
                // marker itself.
                emit_required_continuation_indent(p, indent);
                p.set_virtual_line_start();

                if starts_nested_bullet {
                    let _ = parse_bullet_list_item(p);
                } else if starts_nested_ordered {
                    let _ = parse_order_list_item(p);
                } else {
                    p.set_force_ordered_list_marker(true);
                    p.force_relex_regular();
                    let _ = parse_order_list_item(p);
                    p.set_force_ordered_list_marker(false);
                }
                state.last_block_was_paragraph = false;
                state.first_line = false;
                // The nested list is this item's latest content, so the item
                // ends with a blank line only if that list does.
                state.last_was_blank = p.take_last_list_ends_with_blank();
                if state.last_was_blank {
                    state.has_blank_line = true;
                }
                restore_virtual_line_start_after_nested_list(p, prev_virtual);
                return ContinuationResult {
                    action: LoopAction::Continue,
                    restore: VirtualLineRestore::None,
                    parse_mode: ContinuationParseMode::AnyBlock,
                };
            }

            // Emit the indentation for a continuation line inside a list item
            // as an explicit MdContinuationIndent node so it appears in the
            // CST rather than as skipped trivia. See CommonMark §5.2:
            // https://spec.commonmark.org/0.31.2/#list-items
            let parse_mode = if force_paragraph_continuation
                || (state.last_block_was_paragraph
                    && !prev_was_blank
                    && at_current_line_link_reference_definition(p))
            {
                ContinuationParseMode::Paragraph
            } else {
                ContinuationParseMode::AnyBlock
            };

            let ci_m = p.start();
            if let Some(indent_bytes) =
                current_line_dash_thematic_break_after_required_indent(p, state.required_indent)
            {
                p.parse_indent_token_list_bytes(indent_bytes);
            } else if let Some(indent_bytes) =
                current_line_required_indent_byte_count(p, state.required_indent)
            {
                p.parse_indent_token_list_bytes(indent_bytes);
            } else {
                p.emit_line_indent(state.required_indent);
            }
            ci_m.complete(p, MD_CONTINUATION_INDENT);
            p.set_virtual_line_start();

            return ContinuationResult {
                action: LoopAction::FallThrough,
                restore: VirtualLineRestore::Restore(prev_virtual),
                parse_mode,
            };
        }
    } else {
        // Insufficient indentation - check for block interrupts
        let base_indent = enclosing_list_content_indent(p, indent);
        if at_list_item_with_base_indent(p, base_indent) {
            return ContinuationResult {
                action: LoopAction::Break,
                restore: VirtualLineRestore::None,
                parse_mode: ContinuationParseMode::AnyBlock,
            };
        }

        if at_current_line_block_interrupt(p) {
            return ContinuationResult {
                action: LoopAction::Break,
                restore: VirtualLineRestore::None,
                parse_mode: ContinuationParseMode::AnyBlock,
            };
        }

        // Lazy continuation per CommonMark §5.2
        if !state.last_block_was_paragraph {
            if state.last_block_was_link_reference {
                return ContinuationResult {
                    action: LoopAction::FallThrough,
                    restore: VirtualLineRestore::None,
                    parse_mode: ContinuationParseMode::AnyBlock,
                };
            }
            return ContinuationResult {
                action: LoopAction::Break,
                restore: VirtualLineRestore::None,
                parse_mode: ContinuationParseMode::AnyBlock,
            };
        }

        // Lazy continuation accepted — emit the available indent as a
        // structural MdContinuationIndent node, matching the sufficient-indent
        // path above.
        let prev_virtual = p.state().virtual_line_start;
        p.state_mut().virtual_line_start = Some(p.cur_range().start());
        let ci_m = p.start();
        p.emit_line_indent(indent);
        ci_m.complete(p, MD_CONTINUATION_INDENT);
        p.set_virtual_line_start();

        return ContinuationResult {
            action: LoopAction::FallThrough,
            restore: VirtualLineRestore::Restore(prev_virtual),
            parse_mode: ContinuationParseMode::Paragraph,
        };
    }

    ContinuationResult {
        action: LoopAction::FallThrough,
        restore: VirtualLineRestore::None,
        parse_mode: ContinuationParseMode::AnyBlock,
    }
}

/// Parse the continuation block and update state. Restores `virtual_line_start`
/// if required by `restore`.
fn parse_continuation_block(
    p: &mut MarkdownParser,
    state: &mut ListItemLoopState,
    prev_was_blank: bool,
    parse_mode: ContinuationParseMode,
    restore: VirtualLineRestore,
) {
    let is_blank_line = p.is_at_blank_line();
    if is_blank_line {
        // Don't record as blank if the blank line is actually the boundary
        // before a different-marker list (CommonMark §5.3). The blank line
        // belongs to the inter-list gap, not this item.
        let is_marker_boundary = is_blank_line
            && (state.parent_marker_kind.is_some() || state.parent_ordered_delim.is_some())
            && {
                let mk = state.parent_marker_kind;
                let od = state.parent_ordered_delim;
                let mi = state.marker_indent;
                p.lookahead(|p| {
                    // Skip blank lines (including whitespace-only tokens between newlines)
                    while p.is_at_blank_line() {
                        p.bump(NEWLINE);
                        while p.at(MD_TEXTUAL_LITERAL) && is_whitespace_only(p.cur_text()) {
                            p.bump(MD_TEXTUAL_LITERAL);
                        }
                    }
                    let next_is_bullet = at_bullet_list_item_with_base_indent(p, mi);
                    let next_is_ordered = at_order_list_item_with_base_indent(p, mi);
                    if let Some(cur) = mk {
                        // Parent is bullet list
                        if next_is_ordered {
                            return true; // bullet → ordered
                        }
                        if next_is_bullet {
                            let next = current_bullet_marker(p);
                            return matches!(next, Some(nxt) if cur != nxt);
                        }
                    } else if let Some(cur_delim) = od {
                        // Parent is ordered list
                        if next_is_bullet {
                            return true; // ordered → bullet
                        }
                        if next_is_ordered {
                            let next_delim = current_ordered_delim(p);
                            return matches!(next_delim, Some(nxt) if cur_delim != nxt);
                        }
                    }
                    false
                })
            };
        if !is_marker_boundary {
            state.record_blank();
        }
    } else {
        state.last_was_blank = false;
    }

    state.first_line = false;

    let allow_indent_code_block = !state.last_block_was_paragraph || prev_was_blank;
    let parsed = match parse_mode {
        ContinuationParseMode::AnyBlock => {
            parse_any_block_with_indent_code_policy(p, allow_indent_code_block)
        }
        ContinuationParseMode::Paragraph => parse_paragraph(p),
    };
    state.last_block_was_paragraph = if let Present(ref marker) = parsed {
        is_paragraph_like(marker.kind(p))
    } else {
        false
    };
    state.last_block_was_link_reference = false;
    let last_list_blank = p.take_last_list_ends_with_blank();
    if last_list_blank {
        state.has_blank_line = true;
        state.last_was_blank = true;
    }

    if let VirtualLineRestore::Restore(prev_virtual) = restore {
        p.state_mut().virtual_line_start = prev_virtual;
    }
}

// #endregion

// #region Orchestrator

/// Parse block content for a list item.
///
/// Handles the sequence of blocks belonging to a list item.
/// The first block usually starts on the same line as the marker.
/// Subsequent lines must be indented to at least `required_indent` columns.
///
/// Per CommonMark §5.2, continuation lines must align with the first non-space
/// character after the list marker.
///
/// Returns blank-line information for the list item content.
fn parse_list_item_block_content(
    p: &mut MarkdownParser,
    spaces_after_marker: usize,
) -> ListItemBlankInfo {
    let m = p.start();
    let mut state = ListItemLoopState::new(p);

    loop {
        if p.at(T![EOF]) {
            break;
        }

        // Blank line handling (phases 1-5)
        let blank = handle_blank_lines(p, &mut state);
        match blank.action {
            LoopAction::Break => break,
            LoopAction::Continue => continue,
            LoopAction::FallThrough => {}
        }
        let line_has_quote_prefix = blank.line_has_quote_prefix;

        // Containers match from the outside in (CommonMark §5.1), so a line
        // without the prefix of the quote holding this item cannot continue
        // the item, whatever its indentation. Lazy paragraph lines never get
        // here: the paragraph consumes them.
        if blank.line_lacks_quote_prefix && !state.first_line && !p.at(NEWLINE) {
            break;
        }
        let quote_depth = p.state().block_quote_depth;

        // Consume quote prefix if present
        if line_has_quote_prefix {
            consume_quote_prefix(p, quote_depth);
        }
        let line_started_with_quote_prefix = line_has_quote_prefix;
        let prev_was_blank = state.last_was_blank;

        // First-line: marker-only (no inline content)
        match handle_first_line_marker_only(p, &mut state) {
            LoopAction::Break => break,
            LoopAction::Continue => continue,
            LoopAction::FallThrough => {}
        }

        // First-line: block-level constructs
        match parse_first_line_blocks(p, &mut state, spaces_after_marker) {
            LoopAction::Continue => {
                p.state_mut().task_list_item_allowed = false;
                continue;
            }
            LoopAction::FallThrough => {}
            LoopAction::Break => break,
        }

        // Continuation indent check
        let cont = check_continuation_indent(
            p,
            &mut state,
            line_started_with_quote_prefix,
            prev_was_blank,
        );
        match cont.action {
            LoopAction::Break => break,
            LoopAction::Continue => continue,
            LoopAction::FallThrough => {}
        }

        // Parse block content
        parse_continuation_block(p, &mut state, prev_was_blank, cont.parse_mode, cont.restore);
    }

    m.complete(p, MD_BLOCK_LIST);
    ListItemBlankInfo {
        has_blank_line: state.has_blank_line,
        ends_with_blank_line: state.last_was_blank,
    }
}

fn parse_indent_code_block_in_list_first_line(p: &mut MarkdownParser) {
    let m = p.start();
    let content = p.start();

    loop {
        if p.at(T![EOF]) {
            break;
        }

        if p.at(NEWLINE) {
            if list_newline_is_blank_line(p) && !list_has_following_indented_code_line(p) {
                break;
            }
            let text_m = p.start();
            p.bump_remap(MD_TEXTUAL_LITERAL);
            text_m.complete(p, MD_TEXTUAL);
            continue;
        }

        if p.is_at_line_start() && !at_indent_code_block(p) {
            if at_blank_line_start(p) {
                if list_has_following_indented_code_line(p) {
                    consume_blank_line(p);
                    continue;
                }
                break;
            }
            break;
        }

        let text_m = p.start();
        p.bump_remap(MD_TEXTUAL_LITERAL);
        text_m.complete(p, MD_TEXTUAL);
    }

    content.complete(p, MD_INLINE_ITEM_LIST);
    m.complete(p, MD_INDENT_CODE_BLOCK);
}

fn list_has_following_indented_code_line(p: &mut MarkdownParser) -> bool {
    p.lookahead(|p| {
        while p.is_at_line_start() && at_blank_line_start(p) {
            while p.at(MD_TEXTUAL_LITERAL) {
                let text = p.cur_text();
                if text == " " || text == "\t" {
                    p.bump(MD_TEXTUAL_LITERAL);
                } else {
                    break;
                }
            }

            if p.at(NEWLINE) {
                p.bump(NEWLINE);
            } else {
                break;
            }
        }

        at_indent_code_block(p)
    })
}

fn list_newline_is_blank_line(p: &MarkdownParser) -> bool {
    let start: usize = p.cur_range().start().into();
    if start == 0 {
        return true;
    }

    let source = p.source().source_text();
    let prev = source.as_bytes()[start - 1];
    prev == b'\n' || prev == b'\r'
}

enum BlankLineAction {
    ContinueItem,
    /// End item; actual blank lines were found before the next item.
    EndItemAfterBlank,
    /// End item; no actual blank lines, just a normal item boundary.
    EndItemAtBoundary,
    EndItemBeforeBlank,
}

fn classify_blank_line(
    p: &mut MarkdownParser,
    required_indent: usize,
    marker_indent: usize,
    parent_marker_kind: Option<MarkdownSyntaxKind>,
    parent_ordered_delim: Option<char>,
) -> BlankLineAction {
    p.lookahead(|p| {
        // Skip ALL consecutive blank lines (not just one).
        // Per CommonMark §5.3, multiple blank lines between items still
        // belong to the same list - they just make it "loose".
        let mut blank_lines_found = 0usize;
        loop {
            let line_is_blank = p.lookahead(|p| {
                while p.at(MD_TEXTUAL_LITERAL) {
                    let text = p.cur_text();
                    if text == " " || text == "\t" {
                        p.bump(MD_TEXTUAL_LITERAL);
                    } else {
                        break;
                    }
                }
                p.at(NEWLINE) || p.at(T![EOF])
            });

            if !line_is_blank {
                break;
            }

            blank_lines_found += 1;

            while p.at(MD_TEXTUAL_LITERAL) {
                let text = p.cur_text();
                if text == " " || text == "\t" {
                    p.bump(MD_TEXTUAL_LITERAL);
                } else {
                    break;
                }
            }

            if p.at(NEWLINE) {
                p.bump(NEWLINE);
                continue;
            }

            break;
        }

        if p.at(T![EOF]) {
            return BlankLineAction::EndItemBeforeBlank;
        }

        // Otherwise, keep blank line as part of item only if indentation is sufficient.
        let indent = p.line_start_leading_indent();
        if indent >= required_indent {
            return BlankLineAction::ContinueItem;
        }

        // If next non-blank line starts a new list item, this is a blank line between items.
        let next_is_bullet = at_bullet_list_item_with_base_indent(p, marker_indent);
        let next_is_ordered = at_order_list_item_with_base_indent(p, marker_indent);
        if indent <= marker_indent + MAX_BLOCK_PREFIX_INDENT && (next_is_bullet || next_is_ordered)
        {
            // Per CommonMark §5.3, a marker/type change means a new list starts.
            // The blank line is a list boundary, not an item boundary — don't
            // count it toward looseness of the current list.
            if let Some(current) = parent_marker_kind {
                // Parent is a bullet list
                if next_is_ordered {
                    // Bullet → ordered: different list type
                    return BlankLineAction::EndItemBeforeBlank;
                }
                let next = current_bullet_marker(p);
                if matches!(next, Some(next) if current != next) {
                    return BlankLineAction::EndItemBeforeBlank;
                }
            } else if let Some(current_delim) = parent_ordered_delim {
                // Parent is an ordered list
                if next_is_bullet {
                    // Ordered → bullet: different list type
                    return BlankLineAction::EndItemBeforeBlank;
                }
                let next_delim = current_ordered_delim(p);
                if matches!(next_delim, Some(next) if current_delim != next) {
                    return BlankLineAction::EndItemBeforeBlank;
                }
            }
            // The first "blank line" is just the item-ending newline.
            // Only report actual blank lines if more than 1 was found.
            if blank_lines_found > 1 {
                return BlankLineAction::EndItemAfterBlank;
            }
            return BlankLineAction::EndItemAtBoundary;
        }

        BlankLineAction::EndItemBeforeBlank
    })
}

fn classify_blank_line_in_quote(
    p: &mut MarkdownParser,
    required_indent: usize,
    marker_indent: usize,
    quote_depth: usize,
    parent_marker_kind: Option<MarkdownSyntaxKind>,
    parent_ordered_delim: Option<char>,
) -> BlankLineAction {
    p.lookahead(|p| {
        loop {
            let blank_indent = p.lookahead(|p| {
                if !consume_quote_prefix_without_virtual(p, quote_depth) {
                    return None;
                }
                Some(line_indent_from_current(p))
            });

            if let Some(indent) = blank_indent
                && indent < required_indent
            {
                return BlankLineAction::EndItemBeforeBlank;
            }

            let line_is_blank = p.lookahead(|p| {
                if !consume_quote_prefix_without_virtual(p, quote_depth) {
                    return false;
                }
                while p.at(MD_TEXTUAL_LITERAL) && is_whitespace_only(p.cur_text()) {
                    p.bump(MD_TEXTUAL_LITERAL);
                }
                p.at(NEWLINE) || p.at(T![EOF])
            });

            if !line_is_blank {
                break;
            }

            if !consume_quote_prefix_without_virtual(p, quote_depth) {
                return BlankLineAction::EndItemBeforeBlank;
            }

            while p.at(MD_TEXTUAL_LITERAL) && is_whitespace_only(p.cur_text()) {
                p.bump(MD_TEXTUAL_LITERAL);
            }

            if p.at(NEWLINE) {
                p.bump(NEWLINE);
                continue;
            }

            return BlankLineAction::EndItemBeforeBlank;
        }

        if p.at(T![EOF]) {
            return BlankLineAction::EndItemBeforeBlank;
        }

        let prev_virtual = p.state().virtual_line_start;
        let has_prefix = consume_quote_prefix(p, quote_depth);
        if !has_prefix {
            p.state_mut().virtual_line_start = prev_virtual;
            return BlankLineAction::EndItemBeforeBlank;
        }
        let indent = line_indent_from_current(p);
        p.state_mut().virtual_line_start = prev_virtual;
        if indent >= required_indent {
            return BlankLineAction::ContinueItem;
        }

        if indent <= marker_indent + MAX_BLOCK_PREFIX_INDENT {
            let next_is_bullet = at_bullet_list_item_with_base_indent(p, marker_indent);
            let next_is_ordered = at_order_list_item_with_base_indent(p, marker_indent);

            if next_is_bullet || next_is_ordered {
                // Per CommonMark §5.3, a marker/type change means a new list starts.
                if let Some(current) = parent_marker_kind {
                    if next_is_ordered {
                        return BlankLineAction::EndItemBeforeBlank;
                    }
                    let next = current_bullet_marker(p);
                    if matches!(next, Some(next) if current != next) {
                        return BlankLineAction::EndItemBeforeBlank;
                    }
                } else if let Some(current_delim) = parent_ordered_delim {
                    if next_is_bullet {
                        return BlankLineAction::EndItemBeforeBlank;
                    }
                    let next_delim = current_ordered_delim(p);
                    if matches!(next_delim, Some(next) if current_delim != next) {
                        return BlankLineAction::EndItemBeforeBlank;
                    }
                }
                return BlankLineAction::EndItemAfterBlank;
            }

            let is_list_marker = p.lookahead(|p| {
                skip_leading_whitespace_tokens(p);

                if p.at(MD_ORDERED_LIST_MARKER) {
                    p.bump(MD_ORDERED_LIST_MARKER);
                    return marker_followed_by_whitespace_or_eol(p);
                }

                if p.at(MD_SETEXT_UNDERLINE_LITERAL) {
                    if !is_single_dash_setext_marker(p.cur_text()) {
                        return false;
                    }
                    p.bump(MD_SETEXT_UNDERLINE_LITERAL);
                    return marker_followed_by_whitespace_or_eol(p);
                }

                if p.at(MD_TEXTUAL_LITERAL) && is_textual_bullet_marker(p.cur_text()) {
                    p.bump(MD_TEXTUAL_LITERAL);
                    return marker_followed_by_whitespace_or_eol(p);
                }

                if p.at(T![-]) || p.at(T![*]) || p.at(T![+]) {
                    p.bump(p.cur());
                    return marker_followed_by_whitespace_or_eol(p);
                }

                false
            });

            if is_list_marker {
                return BlankLineAction::EndItemAfterBlank;
            }
        }

        BlankLineAction::EndItemBeforeBlank
    })
}

fn at_blank_line_start(p: &mut MarkdownParser) -> bool {
    if !p.is_at_line_start() {
        return false;
    }

    at_blank_line_after_prefix(p)
}

fn at_blank_line_after_prefix(p: &mut MarkdownParser) -> bool {
    p.lookahead(|p| {
        if p.at(NEWLINE) {
            return p.is_at_blank_line();
        }
        if p.at(T![EOF]) {
            return true;
        }
        // MD_HARD_LINE_LITERAL (spaces+newline) counts as a blank line
        // in list-marker context.
        if p.at(MD_HARD_LINE_LITERAL) {
            return true;
        }
        while p.at(MD_TEXTUAL_LITERAL) {
            let text = p.cur_text();
            if text == " " || text == "\t" {
                p.bump(MD_TEXTUAL_LITERAL);
            } else {
                break;
            }
        }

        if p.at(NEWLINE) {
            return p.source().at_line_start_with_whitespace();
        }

        p.at(T![EOF])
    })
}

/// Consumes one blank line after any container prefixes.
///
/// Each `MD_TEXTUAL_LITERAL` made only of spaces and tabs becomes whitespace
/// trivia, and the following `NEWLINE` becomes an `MdNewline` node. At EOF only
/// the whitespace is consumed. Any other token stops consumption without an
/// error, so callers must classify the line as blank first; otherwise a caller
/// loop can stop advancing.
fn consume_blank_line(p: &mut MarkdownParser) {
    // Consume blank-line whitespace as whitespace trivia (structural, no skipped trivia).
    while p.at(MD_TEXTUAL_LITERAL) && is_whitespace_only(p.cur_text()) {
        p.consume_as_whitespace_trivia();
    }

    if p.at(NEWLINE) {
        let m = p.start();
        p.bump(NEWLINE);
        m.complete(p, MD_NEWLINE);
    }
}

/// Consume every consecutive blank line, emitting one `MdNewline` node per
/// line into the current item's block list.
///
/// Used when an item ends because blank lines separate it from a following
/// sibling of the same list (`BlankLineAction::EndItemAfterBlank`). All the
/// separator newlines belong to the preceding item so they do not leak out as
/// direct `MdBulletList` children. Stops at the first line carrying non-blank
/// content (the next item marker), leaving its indentation untouched.
fn consume_all_blank_lines(p: &mut MarkdownParser) {
    loop {
        // Only consume the line if it is blank (whitespace then a newline);
        // otherwise the indentation belongs to the next item's marker prefix.
        let line_is_blank = p.lookahead(|p| {
            while p.at(MD_TEXTUAL_LITERAL) && is_whitespace_only(p.cur_text()) {
                p.bump(MD_TEXTUAL_LITERAL);
            }
            p.at(NEWLINE)
        });
        if !line_is_blank {
            break;
        }
        consume_blank_line(p);
    }
}

/// Check if there's a bullet list item after skipping blank lines.
///
/// Per CommonMark §5.3, blank lines between list items don't end the list,
/// they just make it "loose". This function peeks ahead across blank lines
/// to see if another bullet item follows.
fn has_bullet_item_after_blank_lines(p: &mut MarkdownParser) -> bool {
    has_list_item_after_blank_lines_at_indent(p, 0, |p| {
        let prev_virtual = p.state().virtual_line_start;
        p.state_mut().virtual_line_start = Some(p.cur_range().start());
        let result = at_bullet_list_item_with_base_indent(p, 0);
        p.state_mut().virtual_line_start = prev_virtual;
        result
    })
}

/// Like `has_bullet_item_after_blank_lines` but also checks that the
/// bullet marker is at the expected indent level for this list.
fn has_bullet_item_after_blank_lines_at_indent(
    p: &mut MarkdownParser,
    expected_indent: usize,
) -> bool {
    has_list_item_after_blank_lines_at_indent(p, expected_indent, |p| {
        let prev_virtual = p.state().virtual_line_start;
        p.state_mut().virtual_line_start = Some(p.cur_range().start());
        let result = at_bullet_list_item_with_base_indent(p, expected_indent);
        p.state_mut().virtual_line_start = prev_virtual;
        result
    })
}

fn has_list_item_after_blank_lines_at_indent<F>(
    p: &mut MarkdownParser,
    expected_indent: usize,
    has_marker: F,
) -> bool
where
    F: Fn(&mut MarkdownParser) -> bool,
{
    let quote_depth = p.state().block_quote_depth;
    p.lookahead(|p| {
        // Skip all blank lines, tracking the indent of the last line visited.
        // The loop consumes whitespace on each line to check if it's blank
        // (only whitespace + newline). When we hit a non-blank line, the
        // whitespace was already consumed, so we must track the indent here
        // rather than counting it separately afterwards.
        let mut indent;
        let mut crossed_line = false;
        loop {
            indent = 0;
            while p.at(MD_TEXTUAL_LITERAL) {
                let text = p.cur_text();
                if text == " " {
                    indent += 1;
                    p.bump(MD_TEXTUAL_LITERAL);
                } else if text == "\t" {
                    indent += TAB_STOP_SPACES - (indent % TAB_STOP_SPACES);
                    p.bump(MD_TEXTUAL_LITERAL);
                } else {
                    break;
                }
            }
            if p.at(NEWLINE) {
                p.bump(NEWLINE);
                crossed_line = true;
                continue;
            }
            break;
        }

        // Inside a block quote, the next line either starts with the quote's
        // `>` prefix, which is not a list marker, or lacks it and so closes the
        // quote. Either way no item of this list starts there.
        if quote_depth > 0 && crossed_line {
            return false;
        }

        // Check indent matches the list's marker indent range
        if expected_indent == 0 {
            if indent > MAX_BLOCK_PREFIX_INDENT {
                return false;
            }
        } else if indent < expected_indent || indent > expected_indent + MAX_BLOCK_PREFIX_INDENT {
            return false;
        }

        has_marker(p)
    })
}

/// Check if there's an ordered list item after skipping blank lines.
///
/// Per CommonMark §5.3, blank lines between list items don't end the list,
/// they just make it "loose". This function peeks ahead across blank lines
/// to see if another ordered item follows.
fn has_ordered_item_after_blank_lines(p: &mut MarkdownParser) -> bool {
    has_list_item_after_blank_lines_at_indent(p, 0, |p| {
        let prev_virtual = p.state().virtual_line_start;
        p.state_mut().virtual_line_start = Some(p.cur_range().start());
        let result = at_order_list_item_with_base_indent(p, 0);
        p.state_mut().virtual_line_start = prev_virtual;
        result
    })
}

fn has_ordered_item_after_blank_lines_at_indent(
    p: &mut MarkdownParser,
    expected_indent: usize,
) -> bool {
    has_list_item_after_blank_lines_at_indent(p, expected_indent, |p| {
        let prev_virtual = p.state().virtual_line_start;
        p.state_mut().virtual_line_start = Some(p.cur_range().start());
        let result = at_order_list_item_with_base_indent(p, expected_indent);
        p.state_mut().virtual_line_start = prev_virtual;
        result
    })
}

// #endregion
