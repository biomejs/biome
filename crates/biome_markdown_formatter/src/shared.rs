use crate::markdown::auxiliary::newline::FormatMdNewlineOptions;
use crate::markdown::auxiliary::quote_prefix::FormatMdQuotePrefixOptions;
use crate::prelude::*;
use biome_formatter::{normalize_newlines, write};
use biome_markdown_syntax::{
    AnyMdBlock, AnyMdLeafBlock, MarkdownSyntaxKind, MarkdownSyntaxNode, MarkdownSyntaxToken,
};
use biome_rowan::TextSize;
use std::borrow::Cow;

#[derive(Debug, Copy, Clone, Default, Eq, PartialEq)]
pub(crate) enum TextPrintMode {
    /// Keep the original formatting. Don't attempt to optimize it. This is usually achieved
    /// by formatting the code as verbatim.
    #[default]
    Pristine,
    /// Usually used inside code blocks. It keeps the original formatting of the content,
    /// but it removes possible spaces if there's empty hard line.
    ///
    /// In the following example, the first line will keep only the newline, as there are only spaces
    /// ``````md
    /// ```
    ///
    /// ```
    /// ``````
    /// However, in the following example, spaces are keep as is because there's text (code):
    ///
    /// ``````md
    /// ```js
    ///    function f() {}
    /// ```
    /// ``````
    Clean,
    /// It removes the token/node
    Remove,
    /// It cleans the code by using a trimming strategy
    Trim(TrimMode),
    /// Split prose into words and emit fill IR for line-width-aware wrapping.
    Fill,
}

#[derive(Debug, Copy, Clone, Default, Eq, PartialEq)]
pub(crate) enum TrimMode {
    /// Trim the start of the list
    Start,
    /// Trim start and end of the list
    All,
    /// If the first and last [MdTextual] are `<` and `>` respectively, they are trimmed.
    /// If no link has been detected, if falls back to [Self::All]
    AutoLinkLike,
    /// This mode works similarly to [TrimMode::All], however, text that contains
    /// words and have more than trailing/leading spaces are normalized to one
    NormalizeWords,
    /// Normalizes words without replacing textual line breaks with spaces.
    NormalizeWordsPreserveLines,
    /// Don't trim anything
    #[default]
    None,
}

/// Where the inline text being formatted is located in the document structure.
#[derive(Debug, Copy, Clone, Default, Eq, PartialEq)]
pub(crate) enum TextContext {
    #[default]
    Neutral,
    List,
    Header,
}

impl TextContext {
    pub(crate) const fn is_list(&self) -> bool {
        matches!(self, Self::List)
    }
}

impl TextPrintMode {
    pub(crate) const fn is_trim_start(&self) -> bool {
        matches!(self, Self::Trim(TrimMode::Start))
    }

    pub(crate) const fn is_trim_all(&self) -> bool {
        matches!(self, Self::Trim(TrimMode::All))
    }

    pub(crate) const fn is_normalize_words(&self) -> bool {
        matches!(self, Self::Trim(TrimMode::NormalizeWords))
    }

    pub(crate) const fn is_normalize_words_preserve_lines(&self) -> bool {
        matches!(self, Self::Trim(TrimMode::NormalizeWordsPreserveLines))
    }

    pub(crate) const fn is_auto_link_like(&self) -> bool {
        matches!(self, Self::Trim(TrimMode::AutoLinkLike))
    }

    pub(crate) const fn is_pristine(&self) -> bool {
        matches!(self, Self::Pristine)
    }

    pub(crate) const fn is_clean(&self) -> bool {
        matches!(self, Self::Clean)
    }

    pub(crate) const fn is_remove(&self) -> bool {
        matches!(self, Self::Remove)
    }

    pub(crate) const fn is_fill(&self) -> bool {
        matches!(self, Self::Fill)
    }

    pub(crate) const fn trim_all() -> Self {
        Self::Trim(TrimMode::All)
    }

    pub(crate) const fn fill() -> Self {
        Self::Fill
    }
}

pub(crate) fn format_removed_quote_boundary(
    node: &AnyMdBlock,
    f: &mut MarkdownFormatter,
) -> FormatResult<()> {
    match node {
        AnyMdBlock::AnyMdLeafBlock(AnyMdLeafBlock::MdNewline(newline)) => {
            write!(
                f,
                [newline.format().with_options(FormatMdNewlineOptions {
                    print_mode: TextPrintMode::Remove,
                })]
            )
        }
        AnyMdBlock::MdQuotePrefix(prefix) => write!(
            f,
            [prefix.format().with_options(FormatMdQuotePrefixOptions {
                should_remove: true,
            })]
        ),
        _ => write!(f, [node.format()]),
    }
}

/// Writes the lines of a block's literal token as they're written in the
/// source, such as the code of a fenced code block.
///
/// The literal starts with the line break that ends the block's opening line.
/// That line break isn't written, because the node that writes the opening
/// line ends it. Each line loses up to `max_indent` columns of leading spaces
/// and tabs, and line breaks are written as literal line breaks.
pub(crate) struct FormatLiteralLines<'a> {
    pub(crate) token: &'a MarkdownSyntaxToken,
    pub(crate) max_indent: usize,
}

impl Format<MarkdownFormatContext> for FormatLiteralLines<'_> {
    fn fmt(&self, f: &mut MarkdownFormatter) -> FormatResult<()> {
        // Trivia is excluded on both sides: the opening fence line's trimmed
        // info-string whitespace is attached to the token as leading
        // whitespace trivia, and printing it would insert it as an extra
        // content line.
        let text = self.token.text_trimmed();
        let bytes = text.as_bytes();
        let token_start = self.token.text_trimmed_range().start();
        let format_slice = |start: usize, end: usize, f: &mut MarkdownFormatter| {
            syntax_token_cow_slice(
                Cow::Borrowed(&text[start..end]),
                self.token,
                token_start + TextSize::from(start as u32),
            )
            .with_literal_line_breaks()
            .fmt(f)
        };
        let mut line_start = match bytes {
            [b'\r', b'\n', ..] => 2,
            [b'\r' | b'\n', ..] => 1,
            _ => 0,
        };

        while line_start < bytes.len() {
            let mut content_start = line_start;
            let mut column = 0;
            let mut tab_remainder = 0;
            while content_start < bytes.len() && column < self.max_indent {
                match bytes[content_start] {
                    b' ' => column += 1,
                    b'\t' => {
                        column = next_tab_stop(column);
                        tab_remainder = column.saturating_sub(self.max_indent);
                    }
                    _ => break,
                }
                content_start += 1;
            }

            let mut line_end = content_start;
            while line_end < bytes.len() && !matches!(bytes[line_end], b'\r' | b'\n') {
                line_end += 1;
            }

            // A tab that only partly falls within the removed indentation
            // keeps the columns past it as spaces.
            if content_start < line_end || line_end < bytes.len() {
                for _ in 0..tab_remainder {
                    write!(f, [token(" ")])?;
                }
            }

            match bytes.get(line_end) {
                Some(b'\n') => {
                    format_slice(content_start, line_end + 1, f)?;
                    line_start = line_end + 1;
                }
                Some(b'\r') => {
                    if content_start < line_end {
                        format_slice(content_start, line_end, f)?;
                    }

                    if bytes.get(line_end + 1) == Some(&b'\n') {
                        format_slice(line_end + 1, line_end + 2, f)?;
                        line_start = line_end + 2;
                    } else {
                        literal_line_break_without_parent().fmt(f)?;
                        line_start = line_end + 1;
                    }
                }
                _ => {
                    if content_start < line_end {
                        format_slice(content_start, line_end, f)?;
                    }
                    break;
                }
            }
        }

        Ok(())
    }
}

/// Returns the column after a tab that starts at `column`. Tab stops are four
/// columns apart (CommonMark §2.2).
pub(crate) const fn next_tab_stop(column: usize) -> usize {
    column + 4 - column % 4
}

/// Returns the source column at which `token` starts.
pub(crate) fn source_column(token: &MarkdownSyntaxToken) -> usize {
    // The tokens before `token` on its line, the first of which may end the
    // previous line.
    let mut tokens = Vec::new();
    let mut previous = token.prev_token();
    while let Some(token) = previous {
        previous = if token.text().contains(['\n', '\r']) {
            None
        } else {
            token.prev_token()
        };
        tokens.push(token);
    }

    tokens.iter().rev().fold(0, |column, token| {
        let text = token.text();
        let line = text
            .rfind(['\n', '\r'])
            .map_or(text, |index| &text[index + 1..]);
        column_after(column, line)
    })
}

/// Returns the column after `text`, which starts at `column` and has no line
/// breaks.
pub(crate) fn column_after(column: usize, text: &str) -> usize {
    text.chars().fold(column, |column, char| {
        if char == '\t' {
            next_tab_stop(column)
        } else {
            column + 1
        }
    })
}

/// Returns whether the MDX block construct `node`, whose first token is
/// `token`, follows another construct of its line with spaces in between.
///
/// The constructs of an MDX flow line, such as `<Note> {props.x} </Note>`,
/// are consecutive siblings and keep a single space where the author
/// separated them. The spaces before the first construct of a line are its
/// indentation, which MDX gives no meaning, so they aren't printed.
pub(crate) fn follows_construct_with_space(
    node: &MarkdownSyntaxNode,
    token: &MarkdownSyntaxToken,
) -> bool {
    AnyMdBlock::cast_ref(node).is_some_and(|block| block.continues_mdx_flow_line())
        && token
            .leading_trivia()
            .pieces()
            .any(|piece| piece.is_whitespace())
}

/// Formats the literal that holds the JavaScript of an MDX construct.
///
/// When the workspace parsed the literal as an embedded snippet, the
/// literal becomes an embedded element that the JavaScript formatter fills
/// in. Otherwise the literal prints as written. The snippet covers the
/// literal without its trivia, and the caller writes the space that may
/// separate the construct from the previous one, see
/// [follows_construct_with_space].
///
/// The formatted JavaScript of an inline construct, or of any construct in a
/// list item or a block quote, must fit on one line. A line break would split
/// a paragraph, or start a line without the indentation or the `>` markers of
/// its container. For the same reason, a literal that already spans lines in
/// a list item or a block quote prints as written.
pub(crate) struct FormatMdxSnippet<'a> {
    pub(crate) token: &'a MarkdownSyntaxToken,
}

impl Format<MarkdownFormatContext> for FormatMdxSnippet<'_> {
    fn fmt(&self, f: &mut MarkdownFormatter) -> FormatResult<()> {
        let range = self.token.text_trimmed_range();
        let in_container = self.token.ancestors().any(|node| {
            matches!(
                node.kind(),
                MarkdownSyntaxKind::MD_QUOTE
                    | MarkdownSyntaxKind::MD_BULLET_LIST_ITEM
                    | MarkdownSyntaxKind::MD_ORDERED_LIST_ITEM
            )
        });
        let spans_lines = self.token.text_trimmed().contains(['\n', '\r']);
        if !f.context().is_embedded_node_range(range) || (in_container && spans_lines) {
            return write!(f, [self.token.format()]);
        }

        let is_inline = self.token.ancestors().any(|node| {
            matches!(
                node.kind(),
                MarkdownSyntaxKind::MDX_INLINE_EXPRESSION | MarkdownSyntaxKind::MDX_JSX_INLINE_TAG
            )
        });
        let layout = if is_inline || in_container {
            EmbeddedLayout::SingleLine
        } else {
            EmbeddedLayout::Free
        };
        let text = syntax_token_cow_slice(
            normalize_newlines(self.token.text_trimmed(), ['\r']),
            self.token,
            range.start(),
        );
        let embedded = FormatEmbedded::new(range, &text, f)?.with_layout(layout);
        write!(f, [format_replaced(self.token, &embedded)])
    }
}
