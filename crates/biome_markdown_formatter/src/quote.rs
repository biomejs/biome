use crate::bullet_list::{FmtAnyList, list_ends_with_quote_prefix, list_marker_alignment};
use crate::context::ProseWrap;
use crate::markdown::auxiliary::hard_line::FormatMdFormatHardLineOptions;
use crate::markdown::auxiliary::inline_italic::FormatMdInlineItalicOptions;
use crate::markdown::auxiliary::paragraph::FormatMdParagraphOptions;
use crate::markdown::auxiliary::quote_prefix::FormatMdQuotePrefixOptions;
use crate::markdown::auxiliary::textual::FormatMdTextualOptions;
use crate::markdown::lists::block_list::{QuoteBoundaryTrim, quote_boundary_trim_range};
use crate::prelude::*;
use crate::shared::{TextContext, TextPrintMode, format_removed_quote_boundary};
use crate::{AsFormat, MarkdownFormatContext, MarkdownFormatter};
use biome_formatter::{Format, FormatOptions, FormatResult, format_args, write};
use biome_markdown_syntax::{
    AnyMdBlock, AnyMdContainerBlock, AnyMdInline, AnyMdLeafBlock, MarkdownSyntaxNode, MdBlockList,
    MdBullet, MdParagraph, MdQuote, MdQuoteFields, MdTextual,
};
use biome_rowan::AstNode;
use biome_rowan::{TextRange, TextSize};
use std::ops::Add;

pub(crate) struct Quote {
    node: MdQuote,
}

impl Quote {
    pub(crate) fn new(node: MdQuote) -> Self {
        Self { node }
    }
}

/// Returns how much of a quote's leading and trailing quote-only lines the
/// formatter removes.
///
/// A quote that ends its parent block list drops both, and any other quote
/// drops only the leading ones. An empty quote followed by more content, like
/// the inner quote in `> >\n> a` or `> > >\n> a`, keeps everything: its
/// content is only the newline that ends its line, and removing it would join
/// the next line's prefix to this marker and nest the following content one
/// level deeper.
pub(crate) fn quote_boundary_trim_for(node: &MdQuote) -> QuoteBoundaryTrim {
    let trim = if node.syntax().next_sibling().is_none() {
        QuoteBoundaryTrim::LeadingAndTrailing
    } else {
        QuoteBoundaryTrim::Leading
    };
    if quote_boundary_trim_range(&node.content(), trim).is_empty()
        && is_followed_by_quote_content(node)
    {
        QuoteBoundaryTrim::None
    } else {
        trim
    }
}

/// Returns whether more content follows `node` inside its enclosing quotes,
/// looking through quotes that `node` ends.
fn is_followed_by_quote_content(node: &MdQuote) -> bool {
    let mut current = node.syntax().clone();
    loop {
        if current.next_sibling().is_some() {
            return true;
        }
        let Some(enclosing) = current
            .parent()
            .and_then(|list| list.parent())
            .filter(|parent| MdQuote::can_cast(parent.kind()))
        else {
            return false;
        };
        current = enclosing;
    }
}

pub(crate) fn should_format_quote_structurally(node: &MdQuote) -> FormatResult<bool> {
    block_list_has_quote_continuation(&node.content())
}

impl Format<MarkdownFormatContext> for Quote {
    fn fmt(&self, f: &mut MarkdownFormatter) -> FormatResult<()> {
        let MdQuoteFields { content, prefix } = self.node.as_fields();
        let prefix = prefix?;
        let quote_boundary_trim = quote_boundary_trim_for(&self.node);
        let trim_range = quote_boundary_trim_range(&content, quote_boundary_trim);
        let remove_prefix = trim_range.start > 0 && !trim_range.is_empty();

        if remove_prefix {
            write!(
                f,
                [prefix.format().with_options(FormatMdQuotePrefixOptions {
                    should_remove: true,
                })]
            )?;
        } else {
            f.context().comments().is_suppressed(prefix.syntax());

            let fields = prefix.as_fields();
            for indent in fields.pre_marker_indent.iter() {
                f.context().comments().is_suppressed(indent.syntax());
                write!(
                    f,
                    [format_removed(&indent.md_quote_pre_marker_indent_token()?)]
                )?;
            }

            let marker = fields.marker_token?;
            write!(f, [marker.format()])?;

            if let Some(post_marker_space_token) = fields.post_marker_space_token {
                write!(f, [post_marker_space_token.format()])?;
            } else {
                let next_has_text = marker.next_token().is_some_and(|token| {
                    token.text().starts_with(|char: char| !char.is_whitespace())
                });
                if next_has_text {
                    write!(f, [space()])?;
                }
            }
        }

        let content = QuoteBlockList {
            content,
            quote_boundary_trim,
        };

        write!(f, [align("  ", &content)])
    }
}

struct QuoteBlockList {
    content: MdBlockList,
    quote_boundary_trim: QuoteBoundaryTrim,
}

impl Format<MarkdownFormatContext> for QuoteBlockList {
    fn fmt(&self, f: &mut MarkdownFormatter) -> FormatResult<()> {
        // We custom format the content, so mwe mark it as suppressed
        f.context().comments().is_suppressed(self.content.syntax());

        let quote_trim_range = quote_boundary_trim_range(&self.content, self.quote_boundary_trim);
        let prose_wrap = f.options().prose_wrap();
        let mut prev_content = PrevContentBlock::None;
        let mut prev_list_removed_quote_prefix = false;
        let mut iter = self.content.iter().enumerate().peekable();
        let mut joiner = f.join();

        while let Some((index, block)) = iter.next() {
            if !quote_trim_range.contains(&index) {
                joiner.entry(&format_with(|f| format_removed_quote_boundary(&block, f)));
                continue;
            }

            if prev_list_removed_quote_prefix {
                prev_list_removed_quote_prefix = false;
                let line_prefix = quote_line_prefix(block.syntax())?;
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

            match &block {
                AnyMdBlock::AnyMdLeafBlock(AnyMdLeafBlock::MdParagraph(paragraph)) => {
                    prev_content = PrevContentBlock::Paragraph;
                    if should_format_quote_paragraph(paragraph)? {
                        joiner.entry(&QuoteParagraph { paragraph });
                    } else {
                        joiner.entry(&paragraph.format().with_options(FormatMdParagraphOptions {
                            trim_mode: if prose_wrap == ProseWrap::Preserve {
                                TextPrintMode::Pristine
                            } else {
                                TextPrintMode::fill()
                            },
                            text_context: TextContext::Neutral,
                        }));
                    }
                }

                block if block.is_any_header() => {
                    prev_content = PrevContentBlock::Header;
                    joiner.entry(&block.format());
                }

                block if block.is_newline() => {
                    if prev_content == PrevContentBlock::Header
                        && iter.peek().is_some_and(|(_, next)| !next.is_newline())
                    {
                        let line_prefix = quote_line_prefix(self.content.syntax())?;
                        let mut removed_blocks = Vec::new();

                        if matches!(iter.peek(), Some((_, AnyMdBlock::MdQuotePrefix(_))))
                            && let Some((_, prefix)) = iter.next()
                        {
                            removed_blocks.push(prefix);
                        }

                        if matches!(iter.peek(), Some((_, next)) if next.is_newline()) {
                            if let Some((_, newline)) = iter.next() {
                                removed_blocks.push(newline);
                            }

                            if matches!(iter.peek(), Some((_, AnyMdBlock::MdQuotePrefix(_))))
                                && let Some((_, prefix)) = iter.next()
                            {
                                removed_blocks.push(prefix);
                            }
                        }

                        let entry = format_with(move |f| {
                            format_removed_quote_boundary(block, f)?;
                            for block in &removed_blocks {
                                format_removed_quote_boundary(block, f)?;
                            }
                            write!(
                                f,
                                [dedent_to_root(&format_args![
                                    hard_line_break(),
                                    line_prefix.format(false),
                                    hard_line_break(),
                                    line_prefix.format(true)
                                ])]
                            )
                        });
                        joiner.entry(&entry);
                    } else {
                        joiner.entry(&block.format());
                    }
                    prev_content = PrevContentBlock::Other;
                }

                // The source prefixes would take the indentation that the
                // previous block, such as a list, leaves for the next line.
                // Printing the line prefix from the root keeps the `>` in
                // place. A line holds one prefix per quote level.
                //
                // When the quote's empty first line is removed, its first
                // content line takes the place of the quote's own prefix. The
                // markers of the enclosing containers are already printed, so
                // only this quote's marker continues the line.
                AnyMdBlock::MdQuotePrefix(prefix) => {
                    let continues_quote_start = index > 0 && index == quote_trim_range.start;
                    let mut prefixes = vec![prefix.clone()];
                    while let Some((_, AnyMdBlock::MdQuotePrefix(prefix))) =
                        iter.next_if(|(index, next)| {
                            quote_trim_range.contains(index)
                                && matches!(next, AnyMdBlock::MdQuotePrefix(_))
                        })
                    {
                        prefixes.push(prefix);
                    }
                    let line_prefix = quote_line_prefix(self.content.syntax())?;
                    let trailing_space = !iter.peek().is_some_and(|(_, next)| next.is_newline());
                    let entry = format_with(move |f| {
                        for prefix in &prefixes {
                            write!(
                                f,
                                [prefix.format().with_options(FormatMdQuotePrefixOptions {
                                    should_remove: true,
                                })]
                            )?;
                        }
                        if continues_quote_start {
                            write!(f, [token(">")])?;
                            if trailing_space {
                                write!(f, [space()])?;
                            }
                            return Ok(());
                        }
                        write!(
                            f,
                            [dedent_to_root(&format_args![
                                hard_line_break(),
                                line_prefix.format(trailing_space)
                            ])]
                        )
                    });
                    joiner.entry(&entry);
                }

                _ => {
                    prev_content = PrevContentBlock::Other;
                    if let Some(list_item) = block.as_any_list_item() {
                        prev_list_removed_quote_prefix = list_ends_with_quote_prefix(&list_item);
                        joiner.entry(&format_with(|f| FmtAnyList::new(list_item.clone()).fmt(f)));
                    } else if block.is_fenced_block() {
                        joiner.entry(&dedent_to_root(&block.format()));
                    } else {
                        joiner.entry(&block.format());
                    }
                }
            }
        }

        joiner.finish()
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum PrevContentBlock {
    None,
    Header,
    Paragraph,
    Other,
}

struct QuoteParagraph<'a> {
    paragraph: &'a MdParagraph,
}

impl<'a> Format<MarkdownFormatContext> for QuoteParagraph<'a> {
    fn fmt(&self, f: &mut MarkdownFormatter) -> FormatResult<()> {
        if f.context()
            .comments()
            .is_suppressed(self.paragraph.syntax())
            || self.paragraph.syntax().has_comments_descendants()
        {
            return Format::fmt(&format_suppressed_node(self.paragraph.syntax()), f);
        }
        let line_prefix = quote_line_prefix(self.paragraph.syntax())?;
        let mut joiner = f.join();
        let mut after_quote_continuation_newline = false;
        let mut after_removed_continuation_prefix = false;
        let mut after_indented_continuation_newline = false;

        for (index, item) in self.paragraph.list().iter().enumerate() {
            match item {
                AnyMdInline::MdTextual(textual) => {
                    if (after_quote_continuation_newline || after_removed_continuation_prefix)
                        && is_setext_underline_line(self.paragraph, index)?
                    {
                        joiner.entry(&FormatEscapedLeadingMarker {
                            textual: &textual,
                            strip_leading_space: after_removed_continuation_prefix,
                        });
                        after_quote_continuation_newline = false;
                        after_removed_continuation_prefix = false;
                        after_indented_continuation_newline = false;
                    } else if after_removed_continuation_prefix
                        && textual.value_token()?.text().starts_with(' ')
                    {
                        let token = textual.value_token()?;
                        let trimmed = &token.text()[1..];
                        joiner.entry(&format_with(|f: &mut MarkdownFormatter| {
                            f.context()
                                .comments()
                                .mark_suppression_checked(textual.syntax());
                            write!(
                                f,
                                [format_replaced(
                                    &token,
                                    &text(
                                        trimmed,
                                        Some(token.text_range().start().add(TextSize::from(1)))
                                    )
                                )]
                            )
                        }));
                        after_quote_continuation_newline = false;
                        after_removed_continuation_prefix = false;
                        after_indented_continuation_newline = false;
                    } else if textual.is_newline()?
                        && should_format_quote_continuation_after_newline(
                            self.paragraph,
                            index + 1,
                        )?
                    {
                        let line_prefix = line_prefix.clone();
                        joiner.entry(&format_with(|f| {
                            write!(
                                f,
                                [
                                    textual.format().with_options(FormatMdTextualOptions {
                                        print_mode: TextPrintMode::Remove,
                                        ..FormatMdTextualOptions::default()
                                    }),
                                    dedent_to_root(&format_args![
                                        hard_line_break(),
                                        line_prefix.format(true)
                                    ])
                                ]
                            )
                        }));
                        after_quote_continuation_newline = true;
                        after_removed_continuation_prefix = false;
                        after_indented_continuation_newline = false;
                    } else if textual.is_newline()?
                        && has_indented_quote_continuation_after_newline(self.paragraph, index + 1)?
                    {
                        joiner.entry(&format_with(|f| {
                            write!(
                                f,
                                [
                                    textual.format().with_options(FormatMdTextualOptions {
                                        print_mode: TextPrintMode::Remove,
                                        ..FormatMdTextualOptions::default()
                                    }),
                                    space()
                                ]
                            )
                        }));
                        after_quote_continuation_newline = false;
                        after_removed_continuation_prefix = false;
                        after_indented_continuation_newline = true;
                    } else {
                        joiner.entry(&textual.format());
                        after_quote_continuation_newline = false;
                        after_removed_continuation_prefix = false;
                        after_indented_continuation_newline = false;
                    }
                }
                AnyMdInline::MdIndentToken(indent) if after_indented_continuation_newline => {
                    let token = indent.md_indent_char_token()?;
                    joiner.entry(&format_with(|f: &mut MarkdownFormatter| {
                        f.context()
                            .comments()
                            .mark_suppression_checked(indent.syntax());
                        format_removed(&token).fmt(f)
                    }));
                }
                AnyMdInline::MdQuotePrefix(prefix) if after_quote_continuation_newline => {
                    joiner.entry(&prefix.format().with_options(FormatMdQuotePrefixOptions {
                        should_remove: true,
                    }));
                    after_removed_continuation_prefix = true;
                }
                AnyMdInline::MdHardLine(hard_line) => {
                    joiner.entry(
                        &hard_line
                            .format()
                            .with_options(FormatMdFormatHardLineOptions {
                                print_mode: TextPrintMode::Pristine,
                            }),
                    );
                    after_quote_continuation_newline = false;
                    after_removed_continuation_prefix = false;
                    after_indented_continuation_newline = false;
                }
                AnyMdInline::MdInlineItalic(italic) => {
                    joiner.entry(&italic.format().with_options(FormatMdInlineItalicOptions {
                        should_keep_fences: false,
                    }));
                    after_quote_continuation_newline = false;
                    after_removed_continuation_prefix = false;
                    after_indented_continuation_newline = false;
                }
                item => {
                    joiner.entry(&item.format());
                    after_quote_continuation_newline = false;
                    after_removed_continuation_prefix = false;
                    after_indented_continuation_newline = false;
                }
            }
        }

        joiner.finish()
    }
}

/// Returns whether the line that starts at item `start` of `paragraph` has the
/// shape of a setext heading underline: only `=` characters, or only `-`
/// characters, with optional spaces or tabs around them.
///
/// [QuoteParagraph] prints every line of the paragraph after the quote's
/// prefix, so a line with this shape must be escaped to stay paragraph text:
///
/// ```md
/// > foo
/// ===
/// ```
///
/// is formatted as
///
/// ```md
/// > foo
/// > \===
/// ```
fn is_setext_underline_line(paragraph: &MdParagraph, start: usize) -> FormatResult<bool> {
    let mut marker = None;
    for item in paragraph.list().iter().skip(start) {
        let textual = match item {
            AnyMdInline::MdTextual(textual) => textual,
            // Trailing spaces before the line ending form a hard line break.
            AnyMdInline::MdHardLine(_) => break,
            _ => return Ok(false),
        };
        if textual.is_newline()? {
            break;
        }
        let token = textual.value_token()?;
        let text = token.text();
        let trimmed = text.trim_matches([' ', '\t']);
        if trimmed.is_empty() {
            continue;
        }
        // Whitespace between markers, as in `= =`, ends the underline.
        if marker.is_some() && (trimmed.len() != text.len() || text.starts_with([' ', '\t'])) {
            return Ok(false);
        }
        for byte in trimmed.bytes() {
            if !matches!(byte, b'=' | b'-') || marker.is_some_and(|marker| marker != byte) {
                return Ok(false);
            }
            marker = Some(byte);
        }
    }

    Ok(marker.is_some())
}

/// Prints a textual element with a backslash before its first non-whitespace
/// character, so that a marker at the start of a line prints as literal text.
struct FormatEscapedLeadingMarker<'a> {
    textual: &'a MdTextual,
    /// Drops one leading space, which the printed line prefix replaces.
    strip_leading_space: bool,
}

impl Format<MarkdownFormatContext> for FormatEscapedLeadingMarker<'_> {
    fn fmt(&self, f: &mut MarkdownFormatter) -> FormatResult<()> {
        let value_token = self.textual.value_token()?;
        let range = value_token.text_range();
        let mut content = value_token.text();
        if self.strip_leading_space
            && let Some(rest) = content.strip_prefix(' ')
        {
            content = rest;
        }
        let marker_start = range.end() - TextSize::of(content.trim_start_matches([' ', '\t']));
        let indent_start = range.end() - TextSize::of(content);
        f.context()
            .comments()
            .mark_suppression_checked(self.textual.syntax());
        write!(f, [format_removed(&value_token)])?;
        if indent_start < marker_start {
            write!(
                f,
                [located_token_text(
                    &value_token,
                    TextRange::new(indent_start, marker_start)
                )]
            )?;
        }
        write!(
            f,
            [
                token("\\"),
                located_token_text(&value_token, TextRange::new(marker_start, range.end()))
            ]
        )
    }
}

#[derive(Clone)]
pub(crate) struct QuoteLinePrefix {
    parts: Vec<QuoteLinePrefixPart>,
}

#[derive(Clone)]
enum QuoteLinePrefixPart {
    Quote,
    /// The list content alignment of a bullet that contains the line.
    ListAlign(MdBullet),
}

impl QuoteLinePrefix {
    pub(crate) fn is_empty(&self) -> bool {
        self.parts.is_empty()
    }

    pub(crate) fn format(&self, trailing_space: bool) -> impl Format<MarkdownFormatContext> + '_ {
        format_with(move |f: &mut MarkdownFormatter| {
            let last_quote_index = self
                .parts
                .iter()
                .rposition(|part| matches!(part, QuoteLinePrefixPart::Quote));

            for (index, part) in self.parts.iter().enumerate() {
                match part {
                    QuoteLinePrefixPart::Quote => {
                        write!(f, [token(">")])?;
                        if trailing_space || Some(index) != last_quote_index {
                            write!(f, [space()])?;
                        }
                    }
                    QuoteLinePrefixPart::ListAlign(bullet) => {
                        let tab_width = usize::from(f.options().indent_width().value());
                        for _ in 0..list_marker_alignment(bullet, tab_width)? {
                            write!(f, [token(" ")])?;
                        }
                    }
                }
            }

            Ok(())
        })
    }

    pub(crate) fn format_quote_markers(&self) -> impl Format<MarkdownFormatContext> + '_ {
        format_with(move |f| {
            let mut first = true;
            for part in &self.parts {
                if matches!(part, QuoteLinePrefixPart::Quote) {
                    if !first {
                        write!(f, [space()])?;
                    }
                    write!(f, [token(">")])?;
                    first = false;
                }
            }
            Ok(())
        })
    }
}

pub(crate) fn quote_line_prefix(syntax: &MarkdownSyntaxNode) -> FormatResult<QuoteLinePrefix> {
    let mut parts = Vec::new();
    let mut ancestors: Vec<_> = syntax.ancestors().skip(1).collect();
    ancestors.reverse();

    for ancestor in ancestors {
        if MdQuote::can_cast(ancestor.kind()) {
            parts.push(QuoteLinePrefixPart::Quote);
        } else if let Some(bullet) = MdBullet::cast(ancestor) {
            parts.push(QuoteLinePrefixPart::ListAlign(bullet));
        }
    }

    Ok(QuoteLinePrefix { parts })
}

fn should_format_quote_paragraph(paragraph: &MdParagraph) -> FormatResult<bool> {
    for (index, item) in paragraph.list().iter().enumerate() {
        if let AnyMdInline::MdTextual(text) = item
            && text.is_newline()?
            && (should_format_quote_continuation_after_newline(paragraph, index + 1)?
                || has_indented_quote_continuation_after_newline(paragraph, index + 1)?)
        {
            return Ok(true);
        }
    }

    Ok(false)
}

fn has_indented_quote_continuation_after_newline(
    paragraph: &MdParagraph,
    start: usize,
) -> FormatResult<bool> {
    if paragraph
        .syntax()
        .ancestors()
        .any(|ancestor| MdBullet::can_cast(ancestor.kind()))
    {
        return Ok(false);
    }

    let mut has_indent = false;

    for item in paragraph.list().iter().skip(start) {
        match item {
            AnyMdInline::MdIndentToken(_) => has_indent = true,
            AnyMdInline::MdTextual(text) => {
                if text.is_newline()? {
                    return Ok(false);
                }

                if !text.is_empty()? {
                    return Ok(has_indent);
                }
            }
            AnyMdInline::MdHardLine(_) | AnyMdInline::MdQuotePrefix(_) => return Ok(false),
            _ => return Ok(has_indent),
        }
    }

    Ok(false)
}

fn block_list_has_quote_continuation(content: &MdBlockList) -> FormatResult<bool> {
    for block in content.iter() {
        match &block {
            AnyMdBlock::AnyMdLeafBlock(AnyMdLeafBlock::MdParagraph(paragraph)) => {
                if should_format_quote_paragraph(paragraph)? {
                    return Ok(true);
                }
            }
            AnyMdBlock::AnyMdContainerBlock(AnyMdContainerBlock::MdQuote(quote)) => {
                if should_format_quote_structurally(quote)? {
                    return Ok(true);
                }
            }
            _ => {
                if let Some(list_item) = block.as_any_list_item() {
                    for bullet in list_item.list().iter() {
                        if block_list_has_quote_continuation(&bullet.content())? {
                            return Ok(true);
                        }
                    }
                }
            }
        }
    }

    Ok(false)
}

fn should_format_quote_continuation_after_newline(
    paragraph: &MdParagraph,
    start: usize,
) -> FormatResult<bool> {
    for item in paragraph.list().iter().skip(start) {
        match item {
            AnyMdInline::MdQuotePrefix(_) => {}
            AnyMdInline::MdIndentToken(_) => return Ok(false),
            AnyMdInline::MdTextual(text) => {
                if text.is_newline()? {
                    return Ok(false);
                }

                if !text.is_empty()? {
                    return Ok(true);
                }
            }
            AnyMdInline::MdHardLine(_) => return Ok(false),
            _ => return Ok(true),
        }
    }

    Ok(false)
}
