use crate::context::{MarkdownFormatContext, ProseWrap};
use crate::markdown::auxiliary::continuation_indent::FormatMdContinuationIndentOptions;
use crate::markdown::auxiliary::fenced_code_block::FormatMdFencedCodeBlockOptions;
use crate::markdown::auxiliary::indent_code_block::FormatMdIndentCodeBlockOptions;
use crate::markdown::auxiliary::list_marker_prefix::{
    FormatMdListMarkerPrefixOptions, OrderedMarker, TargetMarker,
};
use crate::markdown::auxiliary::newline::FormatMdNewlineOptions;
use crate::markdown::auxiliary::paragraph::{FormatMdParagraph, FormatMdParagraphOptions};
use crate::markdown::auxiliary::quote_prefix::FormatMdQuotePrefixOptions;
use crate::markdown::auxiliary::setext_header::setext_header_keeps_underline;
use crate::markdown::lists::block_list::{block_ends_with_line_break, list_ends_with_line_break};
use crate::quote::quote_line_prefix;
use crate::shared::{TextContext, TextPrintMode};
use crate::words::is_block_marker_word;
use crate::{AsFormat, FormatNodeRule, MarkdownFormatter, prelude::format_suppressed_node};
use biome_formatter::rowan::prelude::*;
use biome_formatter::{Format, FormatOptions, FormatResult, format_args, write};
use biome_markdown_syntax::list_ext::{AnyListItem, ListMarker, OrderedListDelimiter};
use biome_markdown_syntax::{
    AnyMdBlock, AnyMdCodeBlock, AnyMdContainerBlock, AnyMdInline, AnyMdLeafBlock, MarkdownLanguage,
    MarkdownSyntaxNode, MarkdownSyntaxToken, MdBlockList, MdBullet, MdBulletFields, MdBulletList,
    MdBulletListItem, MdContinuationIndent, MdFencedCodeBlock, MdIndentTokenList,
    MdOrderedListItem, MdParagraph, MdQuote, MdQuotePrefix,
};
use biome_rowan::{AstNode, AstNodeList, AstNodeListIterator, Direction, SyntaxError};
use std::collections::VecDeque;
use std::fmt::Debug;
use std::iter::FusedIterator;

/// Thin wrapper around [AnyListItem]
pub struct FmtAnyList {
    node: AnyListItem,
}

impl FmtAnyList {
    pub(crate) fn new(node: AnyListItem) -> Self {
        Self { node }
    }
}

impl Format<MarkdownFormatContext> for FmtAnyList {
    fn fmt(&self, f: &mut Formatter<MarkdownFormatContext>) -> FormatResult<()> {
        if f.context().comments().is_suppressed(self.node.syntax()) {
            let source = format_suppressed_node(self.node.syntax());
            // The quote prefix at the end of the list belongs to the next
            // line, whose formatter prints it again.
            match list_trailing_quote_prefix(&self.node) {
                Some(prefix) => Format::fmt(
                    &source.until(prefix.syntax().text_range_with_trivia().start()),
                    f,
                )?,
                None => Format::fmt(&source, f)?,
            }
            if !list_ends_with_line_break(&self.node) {
                write!(f, [hard_line_break()])?;
            }
            return Ok(());
        }
        let list = self.node.list();
        let tab_width = usize::from(f.options().indent_width().value());
        BulletListPrinter::new(&list, list_sibling_index(&self.node), tab_width).fmt(f)
    }
}

pub(crate) struct BulletListPrinter {
    bullets: Vec<ListBullet>,
}

impl BulletListPrinter {
    /// Creates a printer for a single parsed list node.
    ///
    /// `list_sibling_index` is not the number of an item inside the list. It is
    /// the position of this parsed list among the adjacent sibling lists of the
    /// same kind. For example, in `1. a\n2) b`, the parser creates two ordered
    /// list nodes. The first list has sibling index `0`, and the second has
    /// sibling index `1`.
    ///
    /// The formatter uses this index to choose markers that keep adjacent parsed
    /// lists separate after formatting. Without this, two separate lists can be
    /// printed in a way that Markdown parses back as one list.
    pub(crate) fn new(node: &MdBulletList, list_sibling_index: usize, tab_width: usize) -> Self {
        let keep_pre_marker = should_keep_pre_marker(node);
        let aligned_tab_width = is_aligned_list(node, tab_width).then_some(tab_width);
        let marker_plan = ListMarkerPlan::from_list(node, list_sibling_index);

        Self {
            bullets: node
                .iter()
                .enumerate()
                .map(|(index, item)| ListBullet {
                    node: item,
                    unordered_marker: marker_plan.unordered_marker,
                    target_ordered_marker: marker_plan.ordered_marker_for_index(index),
                    keep_pre_marker,
                    aligned_tab_width,
                })
                .collect(),
        }
    }
}

/// The marker choices that are shared by all bullets in a single parsed list node.
///
/// The marker must be chosen once per list, not once per item. If some items in
/// the same parsed list used `-` and others used `*`, Markdown could parse the
/// formatted output as multiple lists.
struct ListMarkerPlan {
    unordered_marker: ListMarker,
    ordered_marker: Option<OrderedMarkerPlan>,
}

impl ListMarkerPlan {
    fn from_list(node: &MdBulletList, list_sibling_index: usize) -> Self {
        Self {
            unordered_marker: unordered_marker_for_list(list_sibling_index),
            ordered_marker: OrderedMarkerPlan::from_list(node, list_sibling_index),
        }
    }

    fn ordered_marker_for_index(&self, index: usize) -> Option<TargetMarker> {
        self.ordered_marker
            .as_ref()
            .map(|marker| TargetMarker::Ordered(marker.marker_for_index(index)))
    }
}

/// The marker choice for a single parsed ordered list node.
struct OrderedMarkerPlan {
    start: usize,
    delimiter: OrderedListDelimiter,
    use_git_diff_friendly_numbering: bool,
}

impl OrderedMarkerPlan {
    fn from_list(node: &MdBulletList, list_sibling_index: usize) -> Option<Self> {
        let numbers = node
            .iter()
            .filter_map(|bullet| bullet.ordered_marker_number())
            .take(3)
            .collect::<Vec<_>>();
        let start = numbers.first().copied()?;
        let use_git_diff_friendly_numbering = has_git_diff_friendly_ordered_list(&numbers);

        Some(Self {
            start,
            delimiter: ordered_delimiter_for_list(list_sibling_index),
            use_git_diff_friendly_numbering,
        })
    }

    /// Returns the ordered marker for a bullet, including its delimiter.
    fn marker_for_index(&self, index: usize) -> OrderedMarker {
        let number = if index == 0 {
            self.start
        } else if self.use_git_diff_friendly_numbering {
            1
        } else {
            self.start.saturating_add(index)
        };

        OrderedMarker::new(number, self.delimiter)
    }
}

impl Format<MarkdownFormatContext> for BulletListPrinter {
    fn fmt(&self, f: &mut Formatter<MarkdownFormatContext>) -> FormatResult<()> {
        let mut joiner = f.join();
        let mut previous: Option<&ListBullet> = None;

        for item in &self.bullets {
            if let Some(previous) = previous
                && content_trailing_quote_prefix(&previous.node).is_some()
            {
                let line_prefix = quote_line_prefix(item.node.syntax())?;
                if !line_prefix.is_empty() {
                    joiner.entry(&format_with(|f| {
                        write!(
                            f,
                            [dedent_to_root(&format_args![
                                hard_line_break(),
                                line_prefix.format(true)
                            ])]
                        )
                    }));
                }
            }
            joiner.entry(item);
            previous = Some(item);
        }
        joiner.finish()
    }
}

/// Returns the [MdQuotePrefix] at the end of a bullet's content.
///
/// The parser attaches the `> ` of the line after a bullet to the end of the
/// bullet's content. That line starts the next bullet, or the block after the
/// list. When the content ends with a nested list, the prefix sits at the end
/// of that list's last bullet, as in `> - one\n>   - nested\n> - two`.
fn content_trailing_quote_prefix(bullet: &MdBullet) -> Option<MdQuotePrefix> {
    match bullet.content().iter().last()? {
        AnyMdBlock::MdQuotePrefix(prefix) => Some(prefix),
        block => list_trailing_quote_prefix(&block.as_any_list_item()?),
    }
}

/// Returns the quote prefix of the line after `list_item`, which the parser
/// attaches to the end of the list's last bullet.
fn list_trailing_quote_prefix(list_item: &AnyListItem) -> Option<MdQuotePrefix> {
    content_trailing_quote_prefix(&list_item.list().iter().last()?)
}

/// Whether the last bullet of `list_item` ends with the quote prefix of the
/// line after the list.
///
/// The list formatter doesn't print that prefix, so the formatter of the block
/// on that line must print the quote prefix again, as for `> quoted` in
/// `> - one\n> > quoted`.
pub(crate) fn list_ends_with_quote_prefix(list_item: &AnyListItem) -> bool {
    list_trailing_quote_prefix(list_item).is_some()
}

pub(crate) struct ListBullet {
    node: MdBullet,
    /// The marker to print when this bullet belongs to an unordered list.
    ///
    /// This is shared by every bullet in the same parsed list node. For example,
    /// if the list marker plan chooses [ListMarker::Star], then the source
    /// markers [ListMarker::Minus] and [ListMarker::Plus] are both replaced with
    /// `*`.
    unordered_marker: ListMarker,
    /// The marker to print when this bullet belongs to an ordered list.
    ///
    /// This includes both the number and the delimiter. It is `None` for
    /// unordered lists.
    target_ordered_marker: Option<TargetMarker>,
    /// Whether to preserve the indentation before the marker.
    ///
    /// Every bullet in a parsed list shares the same containing list item and
    /// nesting state, so the formatter computes this once for the whole list.
    keep_pre_marker: bool,
    /// The tab width that the content of the list's items is aligned to, or
    /// `None` when the list [isn't aligned](is_aligned_list).
    aligned_tab_width: Option<usize>,
}

fn is_nested(list: &MdBulletList) -> bool {
    list.syntax()
        .ancestors()
        .any(|ancestor| MdBullet::can_cast(ancestor.kind()))
}

/// Checks whether the indentation before the marker needs to be kept.
///
/// Nested lists discard this indentation. A top-level list keeps it when its
/// next content sibling is an indented code block. Newline and quote-prefix
/// siblings between the list and code block do not contain document content.
///
/// ```md
///  -    one
///
///      two
/// ```
///
/// Source: <https://spec.commonmark.org/dingus/?text=%20-%20%20%20%20one%0A%0A%20%20%20%20%20two%0A>
fn should_keep_pre_marker(list: &MdBulletList) -> bool {
    if is_nested(list) {
        return false;
    }

    list.syntax()
        .ancestors()
        .find(|ancestor| {
            MdBulletListItem::can_cast(ancestor.kind())
                || MdOrderedListItem::can_cast(ancestor.kind())
        })
        .is_some_and(|list_item| is_followed_by_indented_code(&list_item))
}

/// Whether the next content block after `list_item` is an indented code block.
fn is_followed_by_indented_code(list_item: &MarkdownSyntaxNode) -> bool {
    for sibling in list_item.siblings(Direction::Next).skip(1) {
        let Some(block) = AnyMdBlock::cast(sibling) else {
            return false;
        };

        match block {
            block if block.is_newline() => {}
            AnyMdBlock::MdQuotePrefix(_) => {}
            block => return block.is_indent_block(),
        }
    }

    false
}

/// Whether the content of an ordered list's items starts at a multiple of
/// `tab_width`, so that the markers are padded to keep it there, as in
/// `1.  item`. Matches Prettier's alignment of ordered lists.
///
/// The content is aligned when the first item has more than one space after
/// its marker, or when the first two items start their content at the same
/// column and that column is a tab stop or the second item also has more than
/// one space after its marker. An enclosing list that isn't aligned, or an
/// indented code block after the list, turns the alignment off.
fn is_aligned_list(list: &MdBulletList, tab_width: usize) -> bool {
    if tab_width == 0 {
        return false;
    }
    let Some(list_item) = list.syntax().parent().and_then(AnyListItem::cast) else {
        return false;
    };
    // The nearest enclosing list already accounts for the lists around it.
    let enclosing_list_is_unaligned = list
        .syntax()
        .ancestors()
        .skip(1)
        .find_map(MdBulletList::cast)
        .is_some_and(|enclosing| !is_aligned_list(&enclosing, tab_width));
    if enclosing_list_is_unaligned || is_followed_by_indented_code(list_item.syntax()) {
        return false;
    }
    if !list_item.is_ordered() {
        return true;
    }

    let mut bullets = list.iter();
    let Some(first) = bullets.next() else {
        return false;
    };
    if post_marker_spaces(&first) > 1 {
        return true;
    }
    let Some(first_column) = content_column(&first) else {
        return false;
    };
    let Some(second) = bullets.next() else {
        return first_column.is_multiple_of(tab_width);
    };
    if content_column(&second) != Some(first_column) {
        return false;
    }
    first_column.is_multiple_of(tab_width) || post_marker_spaces(&second) > 1
}

/// Whether `block`, which the parser placed after `list`, belongs to the list's
/// last item in the source.
///
/// This is the case for a lazy continuation line of a paragraph or a link
/// reference definition at the end of the item, for a block that starts at or
/// past the item's content column, and for a list with the same marker, which
/// continues the list.
pub(crate) fn continues_list(list: &AnyListItem, block: &AnyMdBlock) -> bool {
    // A link reference definition can't interrupt a paragraph, so one after
    // a paragraph is a lazy continuation line of it.
    if let Some(list_block) = AnyMdBlock::cast(list.syntax().clone())
        && ((block.is_paragraph() && ends_with_lazy_continuable_block(&list_block))
            || (block.is_link_reference_definition() && ends_with_paragraph(&list_block)))
    {
        return true;
    }
    if let Some(next_list) = block.as_any_list_item() {
        let marker = source_list_marker(list);
        return marker.is_some() && marker == source_list_marker(&next_list);
    }
    let Some(content_column) = list
        .list()
        .iter()
        .last()
        .and_then(|bullet| content_column(&bullet))
    else {
        return false;
    };
    block_start_column(block).is_some_and(|column| column >= content_column)
}

/// Whether the last line of `block` can take a lazy continuation line: it ends
/// with a paragraph or a link reference definition, possibly inside lists and
/// quotes.
pub(crate) fn ends_with_lazy_continuable_block(block: &AnyMdBlock) -> bool {
    last_leaf_block(block)
        .is_some_and(|last| last.is_paragraph() || last.is_link_reference_definition())
}

/// Whether `block` ends with a paragraph, possibly inside lists and quotes.
pub(crate) fn ends_with_paragraph(block: &AnyMdBlock) -> bool {
    last_leaf_block(block).is_some_and(|last| last.is_paragraph())
}

/// The innermost block on the last content line of `block`, descending into
/// the last item of a list and the content of a quote.
fn last_leaf_block(block: &AnyMdBlock) -> Option<AnyMdBlock> {
    let content = if let Some(list) = block.as_any_list_item() {
        list.list().iter().last()?.content()
    } else if let Some(quote) = block
        .as_any_md_container_block()
        .and_then(|container| container.as_md_quote().cloned())
    {
        quote.content()
    } else {
        return Some(block.clone());
    };
    let last = content
        .iter()
        .rfind(|block| !block.is_continuation_indent() && block.as_md_quote_prefix().is_none())?;
    if last.is_newline() {
        return None;
    }
    last_leaf_block(&last)
}

/// The source column of the first character of `block`.
fn block_start_column(block: &AnyMdBlock) -> Option<usize> {
    let token = block.syntax().first_token()?;
    let text = block.syntax().text_trimmed().to_string();
    let indentation = text.chars().take_while(|char| *char == ' ').count();
    Some(source_column(&token) + indentation)
}

fn post_marker_spaces(bullet: &MdBullet) -> usize {
    bullet
        .prefix()
        .ok()
        .and_then(|prefix| prefix.post_marker_len())
        .unwrap_or(0)
}

/// The source column where the bullet's content starts, or `None` when the
/// content doesn't start on the marker's line.
fn content_column(bullet: &MdBullet) -> Option<usize> {
    let prefix = bullet.prefix().ok()?;
    let marker = prefix.marker().ok()?;
    let has_content = bullet
        .content()
        .iter()
        .next()
        .is_some_and(|block| !block.is_newline());
    let post_marker_len = prefix.post_marker_len()?;
    has_content.then(|| source_column(&marker) + marker.text_trimmed().len() + post_marker_len)
}

/// The column where `token` starts in its source line.
fn source_column(token: &MarkdownSyntaxToken) -> usize {
    let mut column = usize::from(token.text_trimmed_range().start() - token.text_range().start());
    let mut previous = token.prev_token();
    while let Some(token) = previous {
        let text = token.text();
        if let Some(line_start) = text.rfind('\n') {
            return column + text[line_start + 1..].chars().count();
        }
        column += text.chars().count();
        previous = token.prev_token();
    }
    column
}

/// The number of spaces after an aligned ordered list marker of
/// `marker_width`, so that the content starts at a multiple of `tab_width`.
fn aligned_post_marker_len(marker_width: usize, tab_width: usize) -> usize {
    let padding = (marker_width + 1) % tab_width;
    let padding = if padding == 0 { 0 } else { tab_width - padding };
    // Four spaces would turn the content into an indented code block.
    1 + if padding >= 4 { 0 } else { padding }
}

/// Whether `content` contains a fenced code block inside a block quote.
///
/// Those code blocks print their lines with the source quote and list
/// prefixes, so widening the list marker would move the `>` of every line
/// after the first out of the quote.
fn has_quoted_fenced_code(content: &MdBlockList) -> bool {
    content.syntax().descendants().any(|node| {
        MdFencedCodeBlock::cast(node).is_some_and(|code_block| {
            code_block
                .content()
                .iter()
                .any(|item| matches!(item, AnyMdInline::MdQuotePrefix(_)))
        })
    })
}

impl ListBullet {
    fn prefix_layout(&self) -> FormatResult<(FormatMdListMarkerPrefixOptions, ListPrefixWidth)> {
        let MdBulletFields { content, prefix } = self.node.as_fields();

        let prefix = prefix?;
        let marker = prefix.marker()?;
        let list_marker = prefix.list_marker()?;

        let is_ordered_marker = list_marker.is_ordered();

        let target_marker = if is_ordered_marker {
            self.target_ordered_marker
        } else {
            let target_marker = self.unordered_marker.unordered_marker_text();
            if target_marker.is_some_and(|target| marker.text_trimmed() == target) {
                None
            } else {
                target_marker.map(|_| TargetMarker::Unordered(self.unordered_marker))
            }
        };
        let marker_width = target_marker
            .as_ref()
            .map_or_else(|| marker.text_trimmed().len(), |target| target.width());

        let source_pre_marker_width = indent_width(&prefix.pre_marker_indent())?;
        let keep_pre_marker = self.keep_pre_marker;
        let pre_marker_width = if keep_pre_marker {
            source_pre_marker_width
        } else {
            0
        };
        let mut min_post_marker_len = if let Some(post_marker_len) =
            first_indented_code_post_marker_len(
                &content,
                source_pre_marker_width + marker.text_trimmed().len(),
            )? {
            post_marker_len
        } else if is_ordered_marker && has_indented_code_block_after_content(&content) {
            // CommonMark indented code blocks use four spaces:
            // https://spec.commonmark.org/0.31.2/#indented-code-blocks
            4usize.saturating_sub(marker_width)
        } else {
            0
        };
        if is_ordered_marker
            && let Some(tab_width) = self.aligned_tab_width
            && !has_quoted_fenced_code(&content)
        {
            min_post_marker_len =
                min_post_marker_len.max(aligned_post_marker_len(marker_width, tab_width));
        }
        if keep_pre_marker {
            let source_content_column =
                marker.text_trimmed().len() + prefix.post_marker_len().unwrap_or(0);
            min_post_marker_len =
                min_post_marker_len.max(source_content_column.saturating_sub(marker_width));
        }

        // The alignment is the sum of the pre-marker width, the marker width and the post-marker width.
        let post_marker_len = prefix
            .post_marker_len()
            .unwrap_or(0)
            .max(min_post_marker_len);
        let alignment = pre_marker_width + marker_width + post_marker_len;

        Ok((
            FormatMdListMarkerPrefixOptions {
                target_marker,
                keep_pre_marker,
                min_post_marker_len,
            },
            ListPrefixWidth {
                printed: alignment,
                single_space: pre_marker_width + marker_width + 1,
            },
        ))
    }

    /// Returns the spaces that indent the blocks after the bullet's first one
    /// past the list marker prefix, so that they start at the indent width.
    /// Prettier applies `tabWidth` the same way.
    ///
    /// Returns an empty string when the bullet can't indent its blocks.
    fn block_indent(&self, prefix_width: ListPrefixWidth, f: &MarkdownFormatter) -> &'static str {
        // A fourth space would turn a block into an indented code block.
        const MAX_BLOCK_INDENT: &str = "   ";

        // Without a space after the marker, the bullet's content starts on
        // the line after the marker and keeps its alignment.
        if prefix_width.printed < prefix_width.single_space {
            return "";
        }
        let width = usize::from(f.options().indent_width().value())
            .min(prefix_width.single_space + MAX_BLOCK_INDENT.len())
            .saturating_sub(prefix_width.printed);
        if width == 0 {
            return "";
        }

        let is_quoted = self
            .node
            .syntax()
            .ancestors()
            .skip(1)
            .any(|ancestor| MdQuote::can_cast(ancestor.kind()));
        let content = self.node.content();
        // The blocks after an unmoved nested list would line up with the
        // content of its last item and become part of that item.
        let has_unmoved_list = content.iter().any(|block| {
            block.is_list()
                && (is_first_block(&content, &block)
                    || follows_quote(&block)
                    || !list_follows_indent_width(&block, f))
        });
        if is_quoted || has_unmoved_list {
            return "";
        }

        &MAX_BLOCK_INDENT[..width]
    }
}

/// The width of the list marker prefix of a bullet.
#[derive(Clone, Copy)]
struct ListPrefixWidth {
    /// The width of the prefix as it is printed. The bullet's first block
    /// starts at this column, relative to the start of the bullet.
    printed: usize,
    /// The width that the prefix has with a single space after the marker.
    single_space: usize,
}

/// Whether `block` can be indented past its bullet's list marker prefix.
///
/// A block that is printed with its source indentation can't: it would move
/// further every time the document is formatted. Returns `false` for a list.
fn leaf_follows_indent_width(block: &AnyMdBlock, f: &MarkdownFormatter) -> bool {
    let AnyMdBlock::AnyMdLeafBlock(block) = block else {
        return false;
    };

    match block {
        AnyMdLeafBlock::MdParagraph(paragraph) => {
            !paragraph.is_html_comment()
                && !FormatMdParagraph::default().is_suppressed(paragraph, f)
                && !(f.options().prose_wrap() == ProseWrap::Preserve
                    && has_unindented_block_marker_line(paragraph))
        }
        AnyMdLeafBlock::MdSetextHeader(header) => {
            !setext_header_keeps_underline(header, f)
                && !f.context().comments().is_suppressed(header.syntax())
        }
        AnyMdLeafBlock::AnyMdCodeBlock(AnyMdCodeBlock::MdFencedCodeBlock(_))
        | AnyMdLeafBlock::GfmTable(_)
        | AnyMdLeafBlock::MdHeader(_)
        | AnyMdLeafBlock::MdThematicBreakBlock(_) => {
            !f.context().comments().is_suppressed(block.syntax())
        }
        _ => false,
    }
}

/// Whether a line of `paragraph` after the first one starts with a
/// [block marker word](is_block_marker_word) at the content column of its
/// list item. The formatter joins such a line to the previous one once it is
/// indented.
fn has_unindented_block_marker_line(paragraph: &MdParagraph) -> bool {
    let mut at_line_start = false;

    for item in paragraph.list().iter() {
        match item {
            AnyMdInline::MdTextual(textual) => {
                let Ok(token) = textual.value_token() else {
                    return false;
                };
                if textual.is_newline().unwrap_or_default() {
                    at_line_start = true;
                    continue;
                }
                // A word that follows whitespace is indented.
                let text = token.text();
                if at_line_start
                    && text
                        .split_ascii_whitespace()
                        .next()
                        .is_some_and(|word| text.starts_with(word) && is_block_marker_word(word))
                {
                    return true;
                }
                at_line_start = false;
            }
            // The indentation that the list item requires.
            AnyMdInline::MdIndentToken(_) => {}
            _ => at_line_start = false,
        }
    }

    false
}

/// Whether `list` can be indented past its bullet's list marker prefix.
///
/// A block inside `list` that is printed with its source indentation would
/// stay behind and could end up outside its list item.
fn list_follows_indent_width(list: &AnyMdBlock, f: &MarkdownFormatter) -> bool {
    list.syntax()
        .descendants()
        .filter_map(AnyMdBlock::cast)
        .all(|block| {
            if block.is_list() {
                !f.context().comments().is_suppressed(block.syntax())
            } else {
                block.is_newline()
                    || block.is_continuation_indent()
                    || leaf_follows_indent_width(&block, f)
            }
        })
}

/// Whether `block` is the first block of `content` that isn't a line break or
/// the indentation of a continuation line.
fn is_first_block(content: &MdBlockList, block: &AnyMdBlock) -> bool {
    content
        .iter()
        .find(|block| !block.is_newline() && !block.is_continuation_indent())
        .is_some_and(|first| first == *block)
}

/// Whether `block` starts on the line after the last line of a blockquote.
///
/// Such a block isn't indented past the list marker prefix. The parser would
/// read its first line, once it is indented past the quote marker, as text of
/// the quote's last paragraph.
fn follows_quote(block: &AnyMdBlock) -> bool {
    block
        .syntax()
        .siblings(Direction::Prev)
        .skip(1)
        .filter_map(AnyMdBlock::cast)
        .find(|block| !block.is_continuation_indent())
        .is_some_and(|block| {
            matches!(
                block,
                AnyMdBlock::AnyMdContainerBlock(AnyMdContainerBlock::MdQuote(_))
            )
        })
}

impl Format<MarkdownFormatContext> for ListBullet {
    fn fmt(&self, f: &mut MarkdownFormatter) -> FormatResult<()> {
        f.context().comments().is_suppressed(self.node.syntax());
        let MdBulletFields { content, prefix } = self.node.as_fields();
        let (prefix_options, prefix_width) = self.prefix_layout()?;
        write!(f, [prefix?.format().with_options(prefix_options)])?;

        let content = ListBlockList {
            content: content.clone(),
            block_indent: self.block_indent(prefix_width, f),
        };
        write!(f, [align(" ".repeat(prefix_width.printed), &content),])
    }
}

pub(crate) fn list_marker_alignment(bullet: &MdBullet, tab_width: usize) -> FormatResult<usize> {
    let list = bullet
        .parent::<MdBulletList>()
        .ok_or(SyntaxError::MissingRequiredChild)?;
    // Delimiter and unordered-marker replacements keep their width; ordered numbers do not.
    let target_ordered_marker = OrderedMarkerPlan::from_list(&list, 0)
        .map(|plan| TargetMarker::Ordered(plan.marker_for_index(bullet.syntax().index())));
    let formatted = ListBullet {
        node: bullet.clone(),
        unordered_marker: bullet.prefix()?.list_marker()?,
        target_ordered_marker,
        keep_pre_marker: should_keep_pre_marker(&list),
        aligned_tab_width: is_aligned_list(&list, tab_width).then_some(tab_width),
    };
    formatted
        .prefix_layout()
        .map(|(_, prefix_width)| prefix_width.printed)
}

fn indent_width(indent: &MdIndentTokenList) -> FormatResult<usize> {
    let mut width = 0;

    for indent in indent.iter() {
        // The token text is the indentation payload; trimming it would discard
        // the columns this function measures.
        for char in indent.md_indent_char_token()?.text().chars() {
            width += if char == '\t' { 4 - width % 4 } else { 1 };
        }
    }

    Ok(width)
}

fn first_indented_code_post_marker_len(
    content: &MdBlockList,
    marker_end_column: usize,
) -> FormatResult<Option<usize>> {
    let Some(AnyMdBlock::AnyMdLeafBlock(AnyMdLeafBlock::AnyMdCodeBlock(
        AnyMdCodeBlock::MdIndentCodeBlock(code_block),
    ))) = content.iter().find(|block| !block.is_newline())
    else {
        return Ok(None);
    };

    let mut column = marker_end_column;
    for item in code_block.content().iter() {
        let AnyMdInline::MdTextual(textual) = item else {
            break;
        };
        for char in textual.value_token()?.text().chars() {
            match char {
                ' ' => column += 1,
                '\t' => column += 4 - column % 4,
                _ => {
                    let indentation = column - marker_end_column;
                    return Ok(Some(indentation.saturating_sub(4).max(1)));
                }
            }
        }
    }

    Ok(Some(1))
}

/// Chooses the marker for a single unordered list node.
///
/// Adjacent unordered list nodes cannot always be printed with the same marker.
/// If two parsed sibling lists are both printed with `-`, Markdown can parse
/// them back as one loose list. Alternating between `-` and `*` keeps the
/// boundary visible in the formatted text.
///
/// Thematic breaks inside a `-` list are printed with `*` (see
/// `FormatMdThematicBreakBlock`), so `- ---` never appears in the output.
fn unordered_marker_for_list(list_sibling_index: usize) -> ListMarker {
    if list_sibling_index.is_multiple_of(2) {
        ListMarker::Minus
    } else {
        ListMarker::Star
    }
}

/// Chooses the delimiter for a single ordered list node.
///
/// Ordered lists can use either `.` or `)` after the number. If two parsed
/// ordered list nodes are adjacent, using a different delimiter for the next one
/// keeps them separate when the formatted text is parsed again.
fn ordered_delimiter_for_list(list_sibling_index: usize) -> OrderedListDelimiter {
    if list_sibling_index.is_multiple_of(2) {
        OrderedListDelimiter::Dot
    } else {
        OrderedListDelimiter::Paren
    }
}

/// Returns `true` when an ordered list uses "Git diff-friendly" numbering.
///
/// "Git diff-friendly" means this style:
///
/// ```md
/// 1. First item
/// 1. Second item
/// 1. Third item
/// ```
///
/// Markdown still renders this as `1, 2, 3`, but the source keeps every marker
/// as `1`. That makes Git diffs smaller. If a new item is inserted in the
/// middle, only the inserted line changes. In a sequential source list like
/// `1., 2., 3.`, the following lines also need to be renumbered.
///
/// The formatter preserves the first marker number because Markdown uses it as
/// the start value. For example, a list that starts with `10.` should still start
/// at `10` after formatting.
///
/// The decision is based on the source marker numbers:
///
/// - `1, 2, 3` is sequential, so it formats as `1, 2, 3`.
/// - `1, 1, 1` is Git diff-friendly, so it formats as `1, 1, 1`.
/// - `10, 1, 2` is Git diff-friendly, so it formats as `10, 1, 1`.
/// - `0, 1` is sequential, because `1` naturally follows `0`.
/// - `0, 1, 1` is Git diff-friendly, because the third `1` makes the intent
///   clear.
fn has_git_diff_friendly_ordered_list(numbers: &[usize]) -> bool {
    if numbers.len() < 2 || numbers[1] != 1 {
        return false;
    }

    if numbers[0] != 0 {
        return true;
    }

    numbers.get(2).is_some_and(|number| *number == 1)
}

/// Counts the previous adjacent parsed list nodes of the same kind.
///
/// This is a list-node index, not a bullet-item index. It answers: "Is this the
/// first, second, third, ... parsed list among adjacent sibling lists?"
///
/// The formatter uses this to alternate markers for adjacent lists. Alternating
/// keeps two parsed lists from becoming one parsed list after formatting.
/// Newline and continuation-indent nodes are skipped because they are separators,
/// not real content between the lists.
pub(crate) fn list_sibling_index(node: &AnyListItem) -> usize {
    let is_ordered = node.is_ordered();
    let mut index = 0;
    // Adjacent lists with the same source marker are one list in the source
    // that the parser split, so they share an index.
    let mut marker = source_list_marker(node);
    let mut previous_blocks = node
        .syntax()
        .siblings(Direction::Prev)
        .skip(1)
        .map_while(AnyMdBlock::cast)
        .filter(|block| {
            !block.is_newline()
                && !block.is_continuation_indent()
                && block.as_md_quote_prefix().is_none()
        })
        .peekable();

    while let Some(block) = previous_blocks.next() {
        let list_item = match block.as_any_list_item() {
            Some(list_item) => list_item,
            // A block that continues the list before it is printed as part of
            // that list, so it doesn't separate the two lists.
            None => match previous_blocks
                .peek()
                .and_then(AnyMdBlock::as_any_list_item)
            {
                Some(list_item) if continues_list(&list_item, &block) => {
                    previous_blocks.next();
                    list_item
                }
                _ => break,
            },
        };

        if list_item.is_ordered() != is_ordered {
            break;
        }

        let previous_marker = source_list_marker(&list_item);
        if previous_marker != marker {
            index += 1;
            marker = previous_marker;
        }
    }

    index
}

fn source_list_marker(list: &AnyListItem) -> Option<ListMarker> {
    list.list()
        .iter()
        .next()
        .and_then(|bullet| bullet.prefix().ok()?.list_marker().ok())
}

fn has_indented_code_block_after_content(content: &MdBlockList) -> bool {
    let mut seen_content = false;

    for content in content.iter() {
        if content.is_newline() {
            continue;
        }

        if content.is_indent_block() {
            return seen_content;
        }

        seen_content = true;
    }

    false
}

/// It's responsible for formatting a [MdBlockList] that is inside a bullet list
struct ListBlockList {
    content: MdBlockList,
    /// The spaces that indent the blocks after the first one past the list
    /// marker prefix. See [ListBullet::block_indent].
    block_indent: &'static str,
}

impl ListBlockList {
    fn newline_has_comments(newline: &biome_markdown_syntax::MdNewline) -> bool {
        newline.value_token().is_ok_and(|token| {
            token
                .leading_trivia()
                .pieces()
                .any(|piece| piece.is_comments())
                || token
                    .trailing_trivia()
                    .pieces()
                    .any(|piece| piece.is_comments())
        })
    }

    /// Emits the normalized separation before `content`.
    ///
    /// When a preceding list continuation carried quote prefixes, the source
    /// tokens have already been removed and `pending_quote_continuation` is
    /// set. The prefixes are regenerated from `content`'s ancestors so they
    /// use the formatted list alignment. Blank lines contain only quote
    /// markers; list alignment is emitted only on the following content line.
    fn emit_pending_breaks(
        pending_breaks: u8,
        pending_quote_continuation: &mut bool,
        separation: BlockSeparation<'_>,
        content: &AnyMdBlock,
        f: &mut Formatter<MarkdownFormatContext>,
    ) -> FormatResult<()> {
        let BlockSeparation {
            is_tight_item,
            previous_content,
        } = separation;
        let previous_is =
            |predicate: fn(&AnyMdBlock) -> bool| previous_content.is_some_and(predicate);
        let breaks = if pending_breaks == 0 {
            0
        } else if content.is_list() {
            let after_comment = content
                .syntax()
                .siblings(Direction::Prev)
                .skip(1)
                .filter_map(AnyMdBlock::cast)
                .take_while(|block| {
                    block.is_newline()
                        || block.is_continuation_indent()
                        || block.as_md_quote_prefix().is_some()
                        || block.is_html_comment()
                })
                .any(|block| {
                    block.is_html_comment() || f.context().comments().has_comments(block.syntax())
                });
            if after_comment {
                pending_breaks
            } else if pending_breaks >= 2 && previous_is(keeps_blank_line_before_list) {
                2
            } else {
                1
            }
        } else if previous_is(AnyMdBlock::is_indent_block) && content.is_indent_block() {
            // Adjacent indented code blocks are one code block that the parser
            // split at a blank line, which belongs to the code.
            pending_breaks.min(2)
        } else if is_tight_item {
            1
        } else if previous_is(AnyMdBlock::is_html_comment) {
            // A comment, such as a suppression comment, stays attached to the
            // block that it annotates.
            pending_breaks
        } else if pending_breaks == 1
            && ((previous_is(AnyMdBlock::is_link_reference_definition)
                && content.is_link_reference_definition())
                // Adjacent paragraphs are one paragraph that the parser split,
                // and an HTML block continues until a blank line. The line
                // breaks between these blocks are kept.
                || (previous_is(AnyMdBlock::is_paragraph) && content.is_paragraph())
                || previous_is(AnyMdBlock::is_html_block)
                // An indented code block can't interrupt a paragraph.
                || (previous_is(|block| {
                    block.is_paragraph() || block.is_link_reference_definition()
                }) && content.is_indent_block())
                || (previous_is(|block| block.is_paragraph() || block.is_html_block())
                    && content.is_html_block()))
        {
            // Prettier keeps these blocks on adjacent lines even in a loose
            // item.
            1
        } else {
            2
        };
        match (breaks, *pending_quote_continuation) {
            (0, _) => {}
            (1, true) => {
                let line_prefix = quote_line_prefix(content.syntax())?;
                write!(
                    f,
                    [dedent_to_root(&format_args![
                        hard_line_break(),
                        line_prefix.format(true)
                    ])]
                )?;
                *pending_quote_continuation = false;
            }
            (_, true) => {
                let line_prefix = quote_line_prefix(content.syntax())?;
                write!(
                    f,
                    [dedent_to_root(&format_args![
                        hard_line_break(),
                        line_prefix.format_quote_markers(),
                        hard_line_break(),
                        line_prefix.format(true)
                    ])]
                )?;
                *pending_quote_continuation = false;
            }
            (1, false) => write!(f, [hard_line_break()])?,
            // NOTE: Prettier emits a double hardline, but our Printer is different, it deduplicates continues hardlines.
            // Our IR has an empty_line for that.
            _ => write!(f, [empty_line()])?,
        }
        Ok(())
    }

    /// Emits the normalized separation before `content`, then `content`
    /// itself, indented by [Self::content_indent].
    fn fmt_separated_list_content(
        &self,
        pending_breaks: u8,
        pending_quote_continuation: &mut bool,
        separation: BlockSeparation<'_>,
        content: &AnyMdBlock,
        f: &mut Formatter<MarkdownFormatContext>,
    ) -> FormatResult<()> {
        let content_indent =
            self.content_indent(content, pending_breaks, separation.is_tight_item, f);
        let separated_content = format_once(|f| {
            Self::emit_pending_breaks(
                pending_breaks,
                pending_quote_continuation,
                separation,
                content,
                f,
            )?;
            Self::fmt_list_content(content, f)
        });

        if content_indent.is_empty() {
            write!(f, [separated_content])
        } else {
            // The separation is inside the alignment, so that the line break
            // before `content` indents its first line as well.
            write!(f, [align(content_indent, &separated_content)])
        }
    }

    /// Returns the spaces that indent `content` past the list marker prefix:
    /// [Self::block_indent], or an empty string when `content` isn't indented.
    ///
    /// The bullet's first block starts right after the marker, so it isn't
    /// indented. Among the other blocks, those that
    /// [keep their source indentation](leaf_follows_indent_width) and those
    /// that [follow a blockquote](follows_quote) aren't indented either.
    fn content_indent(
        &self,
        content: &AnyMdBlock,
        pending_breaks: u8,
        is_tight_item: bool,
        f: &MarkdownFormatter,
    ) -> &'static str {
        // Without a pending line break, `content` continues the current line
        // and has no indentation to change.
        if self.block_indent.is_empty() || pending_breaks == 0 {
            return "";
        }
        // `ListBullet::block_indent` is empty unless every nested list can
        // move.
        if content.is_list() {
            return self.block_indent;
        }
        // A loose item separates the blocks after a quote from it with a blank
        // line, so they can move like any other block.
        if is_first_block(&self.content, content)
            || (is_tight_item && follows_quote(content))
            || !leaf_follows_indent_width(content, f)
        {
            return "";
        }

        self.block_indent
    }

    /// Whether `content` is a list that removed the quote prefix of the line
    /// after it, which the next content must print again.
    fn ends_with_quote_prefix(content: &AnyMdBlock) -> bool {
        content
            .as_any_list_item()
            .is_some_and(|list_item| list_ends_with_quote_prefix(&list_item))
    }

    fn fmt_list_content(content: &AnyMdBlock, f: &mut MarkdownFormatter) -> FormatResult<()> {
        if let AnyMdBlock::AnyMdLeafBlock(AnyMdLeafBlock::MdParagraph(paragraph)) = content {
            let preserve_quote_prefixes = paragraph
                .list()
                .iter()
                .any(|item| matches!(item, AnyMdInline::MdQuotePrefix(_)));
            let line_break = format_with(|f| {
                if paragraph.ends_with_double_newline() {
                    write!(f, [empty_line()])
                } else {
                    write!(f, [hard_line_break()])
                }
            });
            write!(
                f,
                [
                    paragraph.format().with_options(FormatMdParagraphOptions {
                        trim_mode: if preserve_quote_prefixes {
                            TextPrintMode::Pristine
                        } else {
                            TextPrintMode::fill()
                        },
                        text_context: if preserve_quote_prefixes {
                            TextContext::Neutral
                        } else {
                            TextContext::List
                        },
                    }),
                    line_break
                ]
            )
        } else if let Some(list_item) = content.as_any_list_item() {
            FmtAnyList::new(list_item.clone()).fmt(f)
        } else if let AnyMdBlock::AnyMdLeafBlock(AnyMdLeafBlock::AnyMdCodeBlock(
            AnyMdCodeBlock::MdIndentCodeBlock(code_block),
        )) = content
        {
            write!(
                f,
                [code_block
                    .format()
                    .with_options(FormatMdIndentCodeBlockOptions { in_list: true })]
            )
        } else if let AnyMdBlock::AnyMdLeafBlock(AnyMdLeafBlock::AnyMdCodeBlock(
            AnyMdCodeBlock::MdFencedCodeBlock(code_block),
        )) = content
        {
            write!(
                f,
                [code_block
                    .format()
                    .with_options(FormatMdFencedCodeBlockOptions {
                        text_context: TextContext::List,
                    })]
            )
        } else {
            write!(f, [content.format()])
        }
    }
}

impl Format<MarkdownFormatContext> for ListBlockList {
    fn fmt(&self, f: &mut Formatter<MarkdownFormatContext>) -> FormatResult<()> {
        let iter = BlockListIterator::new(self.content.iter());
        let mut pending_breaks: u8 = 0;
        let mut pending_quote_continuation = false;
        let mut last_content_was_thematic_break = false;
        let mut last_content = None;
        let mut last_content_has_trailing_newline = false;
        let mut at_line_terminator = false;
        let followed_by_item = self
            .content
            .syntax()
            .parent()
            .is_some_and(|bullet| bullet.next_sibling().is_some());
        let blank_lines = ItemBlankLines::from_content(&self.content);
        // Prettier separates the blocks of a loose item, and the item from the
        // next one, with blank lines. A tight item has no blank lines.
        let is_tight_item =
            !blank_lines.between_blocks && !(followed_by_item && blank_lines.after_last_block);
        for item in iter {
            match item {
                BlockListIteratorItem::WithContinuationIndent {
                    continuation,
                    middle_block,
                    content,
                    quote_prefix,
                } => {
                    f.context().comments().is_suppressed(continuation.syntax());
                    let has_following_quote_prefix = !quote_prefix.is_empty();

                    for prefix in quote_prefix {
                        write!(
                            f,
                            [prefix.format().with_options(FormatMdQuotePrefixOptions {
                                should_remove: true
                            })]
                        )?;
                    }

                    if let AnyMdBlock::AnyMdLeafBlock(AnyMdLeafBlock::MdNewline(newline)) = &content
                        && let AnyMdBlock::AnyMdLeafBlock(AnyMdLeafBlock::MdNewline(middle_newline)) =
                            &middle_block
                    {
                        if at_line_terminator {
                            at_line_terminator = false;
                        } else {
                            if pending_breaks > 0 {
                                last_content_has_trailing_newline = true;
                            }
                            pending_breaks += 1;
                        }

                        if pending_breaks > 0 {
                            last_content_has_trailing_newline = true;
                        }
                        pending_breaks += 1;

                        write!(
                            f,
                            [
                                newline.format().with_options(FormatMdNewlineOptions {
                                    print_mode: TextPrintMode::Remove,
                                }),
                                middle_newline
                                    .format()
                                    .with_options(FormatMdNewlineOptions {
                                        print_mode: TextPrintMode::Remove,
                                    }),
                                continuation.format().with_options(
                                    FormatMdContinuationIndentOptions {
                                        should_remove: true
                                    }
                                )
                            ]
                        )?;

                        pending_quote_continuation |= has_following_quote_prefix;

                        continue;
                    }

                    // A newline right after a block that doesn't carry its
                    // own trailing newline (like an HTML block or a fenced
                    // code block) is that block's line terminator, not a
                    // blank line. The pending break already provides its
                    // line ending, so the newline is removed instead of
                    // printed.
                    if at_line_terminator && content.is_newline() {
                        if let AnyMdBlock::AnyMdLeafBlock(AnyMdLeafBlock::MdNewline(newline)) =
                            &content
                        {
                            write!(
                                f,
                                [newline.format().with_options(FormatMdNewlineOptions {
                                    print_mode: TextPrintMode::Remove,
                                })]
                            )?;
                        }
                    } else {
                        self.fmt_separated_list_content(
                            pending_breaks,
                            &mut pending_quote_continuation,
                            BlockSeparation {
                                is_tight_item,
                                previous_content: last_content.as_ref(),
                            },
                            &content,
                            f,
                        )?;
                        pending_quote_continuation |= Self::ends_with_quote_prefix(&content);
                    }

                    let middle_is_terminator =
                        middle_block.is_newline() && !block_ends_with_line_break(&content);
                    if let AnyMdBlock::AnyMdLeafBlock(AnyMdLeafBlock::MdNewline(newline)) =
                        &middle_block
                    {
                        write!(
                            f,
                            [newline.format().with_options(FormatMdNewlineOptions {
                                print_mode: TextPrintMode::Remove,
                            })]
                        )?;
                    } else {
                        write!(f, [middle_block.format()])?;
                    }

                    write!(
                        f,
                        [continuation
                            .format()
                            .with_options(FormatMdContinuationIndentOptions {
                                should_remove: true
                            })]
                    )?;

                    pending_breaks = if middle_block.is_newline() && !middle_is_terminator {
                        2
                    } else {
                        1
                    };
                    at_line_terminator = false;
                    last_content_was_thematic_break = content.is_thematic_break();
                    last_content = Some(content.clone());
                    last_content_has_trailing_newline = middle_block.is_newline();
                    pending_quote_continuation |= has_following_quote_prefix;
                }

                BlockListIteratorItem::OnlyContinuationIndent {
                    content,
                    continuation,
                    quote_prefix,
                } => {
                    f.context().comments().is_suppressed(continuation.syntax());
                    let has_following_quote_prefix = !quote_prefix.is_empty();

                    for prefix in quote_prefix {
                        write!(
                            f,
                            [prefix.format().with_options(FormatMdQuotePrefixOptions {
                                should_remove: true
                            })]
                        )?;
                    }

                    if let AnyMdBlock::AnyMdLeafBlock(AnyMdLeafBlock::MdNewline(newline)) = &content
                    {
                        if Self::newline_has_comments(newline) {
                            Self::emit_pending_breaks(
                                pending_breaks,
                                &mut pending_quote_continuation,
                                BlockSeparation {
                                    is_tight_item,
                                    previous_content: last_content.as_ref(),
                                },
                                &content,
                                f,
                            )?;
                            write!(f, [newline.format()])?;
                            write!(
                                f,
                                [continuation.format().with_options(
                                    FormatMdContinuationIndentOptions {
                                        should_remove: true
                                    }
                                )]
                            )?;
                            pending_breaks = 0;
                            at_line_terminator = false;
                            pending_quote_continuation |= has_following_quote_prefix;
                            continue;
                        }
                        if at_line_terminator {
                            at_line_terminator = false;
                        } else {
                            if pending_breaks > 0 {
                                last_content_has_trailing_newline = true;
                            }
                            pending_breaks += 1;
                        }

                        write!(
                            f,
                            [newline.format().with_options(FormatMdNewlineOptions {
                                print_mode: TextPrintMode::Remove,
                            })]
                        )?;
                        write!(
                            f,
                            [continuation.format().with_options(
                                FormatMdContinuationIndentOptions {
                                    should_remove: true
                                }
                            )]
                        )?;
                        pending_quote_continuation |= has_following_quote_prefix;
                        continue;
                    }

                    self.fmt_separated_list_content(
                        pending_breaks,
                        &mut pending_quote_continuation,
                        BlockSeparation {
                            is_tight_item,
                            previous_content: last_content.as_ref(),
                        },
                        &content,
                        f,
                    )?;
                    pending_quote_continuation |= Self::ends_with_quote_prefix(&content);
                    write!(
                        f,
                        [continuation
                            .format()
                            .with_options(FormatMdContinuationIndentOptions {
                                should_remove: true
                            })]
                    )?;
                    pending_breaks = if content.is_thematic_break() { 2 } else { 1 };
                    last_content_was_thematic_break = content.is_thematic_break();
                    last_content = Some(content.clone());
                    last_content_has_trailing_newline = false;
                    at_line_terminator = !block_ends_with_line_break(&content);
                    pending_quote_continuation |= has_following_quote_prefix;
                }

                BlockListIteratorItem::Simple((content, quote_prefix)) => {
                    pending_quote_continuation |= !quote_prefix.is_empty();
                    for prefix in quote_prefix {
                        write!(
                            f,
                            [prefix.format().with_options(FormatMdQuotePrefixOptions {
                                should_remove: true
                            })]
                        )?;
                    }
                    if let AnyMdBlock::AnyMdLeafBlock(AnyMdLeafBlock::MdNewline(newline)) = &content
                    {
                        if Self::newline_has_comments(newline) {
                            Self::emit_pending_breaks(
                                pending_breaks,
                                &mut pending_quote_continuation,
                                BlockSeparation {
                                    is_tight_item,
                                    previous_content: last_content.as_ref(),
                                },
                                &content,
                                f,
                            )?;
                            write!(f, [newline.format()])?;
                            pending_breaks = 0;
                            at_line_terminator = false;
                            continue;
                        }
                        // A newline right after a block that doesn't carry
                        // its own trailing newline is that block's line
                        // terminator; only the newlines after it are blank
                        // lines. The pending break already provides the
                        // terminator's line ending.
                        if at_line_terminator {
                            at_line_terminator = false;
                        } else {
                            if pending_breaks > 0 {
                                last_content_has_trailing_newline = true;
                            }
                            pending_breaks += 1;
                        }
                        write!(
                            f,
                            [newline.format().with_options(FormatMdNewlineOptions {
                                print_mode: TextPrintMode::Remove,
                            })]
                        )?;
                    } else {
                        // The constructs of an MDX flow line stay on one line.
                        if content.continues_mdx_flow_line() {
                            Self::fmt_list_content(&content, f)?;
                        } else {
                            self.fmt_separated_list_content(
                                pending_breaks,
                                &mut pending_quote_continuation,
                                BlockSeparation {
                                    is_tight_item,
                                    previous_content: last_content.as_ref(),
                                },
                                &content,
                                f,
                            )?;
                        }
                        pending_quote_continuation |= Self::ends_with_quote_prefix(&content);
                        pending_breaks = if content.is_thematic_break() { 2 } else { 1 };
                        last_content_was_thematic_break = content.is_thematic_break();
                        last_content = Some(content.clone());
                        last_content_has_trailing_newline = false;
                        at_line_terminator = !block_ends_with_line_break(&content);
                    }
                }
            }
        }

        if pending_breaks > 0 {
            let ends_with_blank_line = (!is_tight_item && followed_by_item)
                || blank_line_is_pending(
                    pending_breaks,
                    last_content_was_thematic_break,
                    last_content_has_trailing_newline,
                );
            match ends_with_blank_line {
                false => write!(f, [hard_line_break()])?,
                true => match self.content.syntax().ancestors().find_map(MdQuote::cast) {
                    // A blank line without `>` ends a blockquote, so trailing
                    // blank lines of an item inside a blockquote keep the
                    // quote's markers.
                    Some(quote) => {
                        let line_prefix = quote_line_prefix(quote.content().syntax())?;
                        write!(
                            f,
                            [
                                dedent_to_root(&format_args![
                                    hard_line_break(),
                                    line_prefix.format(false)
                                ]),
                                hard_line_break()
                            ]
                        )?;
                    }
                    None => write!(f, [empty_line()])?,
                },
            }
        }
        Ok(())
    }
}

fn keeps_blank_line_before_list(content: &AnyMdBlock) -> bool {
    content.is_paragraph()
        || content.is_fenced_block()
        || content.is_indent_block()
        || content.is_html_block()
}

/// What decides the line breaks between a list item block and the one before it.
#[derive(Clone, Copy)]
struct BlockSeparation<'a> {
    /// Whether the item has no blank line between its blocks or before the
    /// next item.
    is_tight_item: bool,
    previous_content: Option<&'a AnyMdBlock>,
}

/// Where a list item has blank lines in the source.
struct ItemBlankLines {
    /// A blank line separates two blocks of the item.
    between_blocks: bool,
    /// A blank line follows the item's last block.
    after_last_block: bool,
}

impl ItemBlankLines {
    fn from_content(content: &MdBlockList) -> Self {
        let mut seen_content = false;
        // The newline right after a block that doesn't end with a line break
        // ends that block's line; only the newlines after it are blank lines.
        let mut at_line_terminator = false;
        let mut pending_blank_line = false;
        let mut between_blocks = false;
        let mut previous_is_indent_block = false;

        for block in content.iter() {
            if block.is_continuation_indent() || block.as_md_quote_prefix().is_some() {
                continue;
            }
            if block.is_newline() {
                if at_line_terminator {
                    at_line_terminator = false;
                } else if seen_content {
                    pending_blank_line = true;
                }
                continue;
            }
            // A blank line between indented code blocks belongs to the code.
            between_blocks |=
                pending_blank_line && !(previous_is_indent_block && block.is_indent_block());
            pending_blank_line = false;
            seen_content = true;
            previous_is_indent_block = block.is_indent_block();
            at_line_terminator = !block_ends_with_line_break(&block);
        }

        Self {
            between_blocks,
            after_last_block: pending_blank_line,
        }
    }
}

/// Whether the pending line breaks of a list item include a blank line from
/// the source.
///
/// A thematic break leaves two pending breaks so that a following block is
/// separated by a blank line, which doesn't count unless the source has one.
fn blank_line_is_pending(
    pending_breaks: u8,
    last_content_was_thematic_break: bool,
    last_content_has_trailing_newline: bool,
) -> bool {
    pending_breaks >= 2 && !(last_content_was_thematic_break && !last_content_has_trailing_newline)
}

/// Iterator in charge or formatting a [MdBlockList] that is inside a bullet list
struct BlockListIterator {
    content: AstNodeListIterator<MarkdownLanguage, AnyMdBlock>,
    queue: VecDeque<Option<AnyMdBlock>>,
    quote_prefixes: Vec<MdQuotePrefix>,
}
impl BlockListIterator {
    fn new(content: AstNodeListIterator<MarkdownLanguage, AnyMdBlock>) -> Self {
        Self {
            content,
            queue: VecDeque::new(),
            quote_prefixes: Vec::new(),
        }
    }

    fn next_block(&mut self) -> Option<AnyMdBlock> {
        loop {
            let block = if let Some(queued) = self.queue.pop_front().flatten() {
                queued
            } else {
                self.content.next()?
            };

            if let AnyMdBlock::MdQuotePrefix(prefix) = &block {
                self.quote_prefixes.push(prefix.clone());
                continue;
            }
            return Some(block);
        }
    }

    fn drain_quote_prefixes(&mut self) -> Vec<MdQuotePrefix> {
        std::mem::take(&mut self.quote_prefixes)
    }
}

enum BlockListIteratorItem {
    WithContinuationIndent {
        content: AnyMdBlock,
        middle_block: AnyMdBlock,
        continuation: MdContinuationIndent,
        quote_prefix: Vec<MdQuotePrefix>,
    },
    OnlyContinuationIndent {
        content: AnyMdBlock,
        continuation: MdContinuationIndent,
        quote_prefix: Vec<MdQuotePrefix>,
    },
    Simple((AnyMdBlock, Vec<MdQuotePrefix>)),
}

impl Debug for BlockListIteratorItem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            BlockListIteratorItem::WithContinuationIndent { .. } => f
                .debug_struct("BlockListIteratorItem::WithContinuationIndent")
                .finish(),
            BlockListIteratorItem::OnlyContinuationIndent { .. } => f
                .debug_struct("BlockListIteratorItem::OnlyContinuationIndent")
                .finish(),
            BlockListIteratorItem::Simple(_) => {
                f.debug_struct("BlockListIteratorItem::Simple").finish()
            }
        }
    }
}

impl Iterator for BlockListIterator {
    type Item = BlockListIteratorItem;

    fn next(&mut self) -> Option<Self::Item> {
        let content = self.next_block()?;
        let second_block = self.next_block();
        if let Some(second_block) = second_block {
            if let AnyMdBlock::AnyMdLeafBlock(AnyMdLeafBlock::MdContinuationIndent(continuation)) =
                second_block
            {
                let quote_prefix = self.drain_quote_prefixes();
                Some(BlockListIteratorItem::OnlyContinuationIndent {
                    content,
                    continuation,
                    quote_prefix,
                })
            } else {
                let third_block = self.next_block();
                match third_block {
                    Some(third_block) => {
                        // A blank line before a block is a separator, so the
                        // block after it starts its own item.
                        let is_blank_line_before_block =
                            content.is_newline() && !second_block.is_newline();
                        if !is_blank_line_before_block
                            && let AnyMdBlock::AnyMdLeafBlock(AnyMdLeafBlock::MdContinuationIndent(
                                continuation,
                            )) = third_block
                        {
                            let quote_prefix = self.drain_quote_prefixes();
                            Some(BlockListIteratorItem::WithContinuationIndent {
                                content,
                                middle_block: second_block,
                                quote_prefix,
                                continuation,
                            })
                        } else {
                            self.queue.push_back(Some(second_block));
                            self.queue.push_back(Some(third_block));
                            Some(BlockListIteratorItem::Simple((
                                content,
                                self.drain_quote_prefixes(),
                            )))
                        }
                    }
                    None => {
                        self.queue.push_back(Some(second_block));
                        Some(BlockListIteratorItem::Simple((
                            content,
                            self.drain_quote_prefixes(),
                        )))
                    }
                }
            }
        } else {
            Some(BlockListIteratorItem::Simple((
                content,
                self.drain_quote_prefixes(),
            )))
        }
    }
}

impl FusedIterator for BlockListIterator {}
impl ExactSizeIterator for BlockListIterator {}
