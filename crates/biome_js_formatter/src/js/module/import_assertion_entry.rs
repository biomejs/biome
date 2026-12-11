use crate::prelude::*;
use biome_formatter::comments::SourceComment;
use biome_formatter::trivia::format_dangling_comment;
use biome_formatter::write;

use crate::utils::{FormatLiteralStringToken, StringLiteralParentKind};

use biome_js_syntax::JsImportAssertionEntryFields;
use biome_js_syntax::{JsImportAssertionEntry, JsLanguage, JsSyntaxKind, JsSyntaxToken};

#[derive(Debug, Clone, Default)]
pub(crate) struct FormatJsImportAssertionEntry;

impl FormatNodeRule<JsImportAssertionEntry> for FormatJsImportAssertionEntry {
    fn fmt_fields(&self, node: &JsImportAssertionEntry, f: &mut JsFormatter) -> FormatResult<()> {
        let JsImportAssertionEntryFields {
            key,
            colon_token,
            value_token,
        } = node.as_fields();

        let key = key?;
        let colon_token = colon_token?;

        match key.kind() {
            JsSyntaxKind::JS_STRING_LITERAL => {
                write!(
                    f,
                    [FormatLiteralStringToken::new(
                        &key,
                        StringLiteralParentKind::ImportAttribute
                    ),]
                )?;
            }
            _ => {
                write![f, [key.format()]]?;
            }
        };

        // The comments between the key and the value are dangling comments of the entry.
        let comments = f.comments().clone();
        let dangling = comments.dangling_comments(node.syntax());
        let colon_start = colon_token.text_trimmed_range().start();
        let (before_colon, after_colon) = dangling.split_at(
            dangling.partition_point(|comment| comment.piece().text_range().end() <= colon_start),
        );

        // Block comments stay before the `:`. A line comment there moves after the `:` with the
        // comments that follow it, so that the line break it needs goes before the value.
        let after_colon = if before_colon.iter().any(|comment| comment.kind().is_line()) {
            dangling
        } else {
            for comment in before_colon {
                write!(f, [space(), format_dangling_comment(comment)])?;
            }
            after_colon
        };

        write!(
            f,
            [
                colon_token.format(),
                FormatAttributeValue {
                    comments: after_colon,
                    value: &value_token?
                }
            ]
        )
    }

    fn fmt_dangling_comments(
        &self,
        _: &JsImportAssertionEntry,
        _: &mut JsFormatter,
    ) -> FormatResult<()> {
        // Handled inside `fmt_fields`
        Ok(())
    }
}

/// Formats the value of an import attribute after its `:`, preceded by `comments`. The value
/// moves to its own indented line after a line comment or a comment on its own line.
struct FormatAttributeValue<'a> {
    comments: &'a [SourceComment<JsLanguage>],
    value: &'a JsSyntaxToken,
}

impl Format<JsFormatContext> for FormatAttributeValue<'_> {
    fn fmt(&self, f: &mut JsFormatter) -> FormatResult<()> {
        let value = FormatLiteralStringToken::new(self.value, StringLiteralParentKind::Expression);
        let Some(last) = self.comments.last() else {
            return write!(f, [space(), value]);
        };

        let breaks = self.comments.iter().any(|comment| {
            comment.kind().is_line() || (comment.lines_before() > 0 && comment.lines_after() > 0)
        });
        if !breaks {
            for comment in self.comments {
                write!(f, [space(), format_dangling_comment(comment)])?;
            }
            return write!(f, [space(), value]);
        }

        let mut previous: Option<&SourceComment<JsLanguage>> = None;
        write!(
            f,
            [indent(&format_once(|f| {
                for comment in self.comments {
                    if comment.lines_before() > 0
                        || previous.is_some_and(|previous| previous.kind().is_line())
                    {
                        write!(f, [hard_line_break()])?;
                    } else {
                        write!(f, [space()])?;
                    }
                    write!(f, [format_dangling_comment(comment)])?;
                    previous = Some(comment);
                }

                match last.lines_after() {
                    0 if !last.kind().is_line() => write!(f, [space()])?,
                    0 | 1 => write!(f, [hard_line_break()])?,
                    _ => write!(f, [empty_line()])?,
                }
                write!(f, [value])
            }))]
        )
    }
}
