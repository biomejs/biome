use crate::JsdocComment;
use biome_formatter::rowan::RowanSource;
use biome_formatter::rowan::prelude::*;
use biome_formatter::{
    FormatContext, FormatOptions, IndentStyle, IndentWidth, LineEnding, LineWidth,
    SourceMapGeneration, TrailingNewline, TransformSourceMap, format_args, write,
};
use std::ops::Deref;

pub struct JsDocFormatContext;

impl FormatContext for JsDocFormatContext {
    type Options = JsCommentFormatOptions;
    type Source = RowanSource;

    fn options(&self) -> &Self::Options {
        &JsCommentFormatOptions
    }

    fn source_map(&self) -> Option<&TransformSourceMap> {
        None
    }
}

pub struct JsCommentFormatOptions;

impl FormatOptions for JsCommentFormatOptions {
    fn indent_style(&self) -> IndentStyle {
        IndentStyle::Space
    }

    fn indent_width(&self) -> IndentWidth {
        IndentWidth::try_from(2).unwrap()
    }

    fn line_width(&self) -> LineWidth {
        LineWidth::default()
    }

    fn line_ending(&self) -> LineEnding {
        LineEnding::Lf
    }

    fn trailing_newline(&self) -> TrailingNewline {
        TrailingNewline::default()
    }

    fn as_print_options(&self) -> PrinterOptions {
        PrinterOptions {
            indent_width: self.indent_width(),
            print_width: self.line_width().into(),
            line_ending: self.line_ending(),
            indent_style: self.indent_style(),
            source_map_generation: SourceMapGeneration::default(),
        }
    }
}

impl JsdocComment {
    /// Returns the comment in a form that prints `JsDoc(`, each line of the
    /// comment on a line of its own, and `)`, in any format context of a
    /// syntax tree. The printed semantic model shows the comments of its
    /// bindings this way.
    pub fn debug(&self) -> JsdocCommentDebug<'_> {
        JsdocCommentDebug(self)
    }
}

/// A [JsdocComment] printed for debugging, as returned by
/// [JsdocComment::debug].
pub struct JsdocCommentDebug<'a>(&'a JsdocComment);

impl<Context> Format<Context> for JsdocCommentDebug<'_>
where
    Context: FormatContext<Source = RowanSource>,
{
    fn fmt(&self, f: &mut Formatter<Context>) -> FormatResult<()> {
        let comment = self.0.deref();

        let comment = format_with(|f| {
            let mut joiner = f.join_with(hard_line_break());
            comment.lines().for_each(|line| {
                joiner.entry(&format_args![text(line.trim(), None),]);
            });
            joiner.finish()
        });

        write!(
            f,
            [&format_args![
                token("JsDoc"),
                token("("),
                block_indent(&comment),
                token(")")
            ]]
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use biome_formatter::format;
    use biome_rowan::TextRange;

    #[test]
    fn prints_the_debug_representation() {
        let comment = JsdocComment::new(
            "/**\n * Paints.\n * @param color\n */",
            TextRange::default(),
        );

        let printed = format!(JsDocFormatContext, [comment.debug()])
            .unwrap()
            .print()
            .unwrap();

        assert_eq!(printed.as_code(), "JsDoc(\n  Paints.\n  @param color\n)");
    }
}
