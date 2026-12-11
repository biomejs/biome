use crate::comments::FormatJsLeadingComment;
use crate::prelude::*;

use biome_formatter::{CstFormatContext, FormatRefWithRule, format_args, write};
use biome_js_syntax::{JsxAttribute, JsxAttributeFields};

#[derive(Debug, Clone, Default)]
pub struct FormatJsxAttribute;

impl FormatNodeRule<JsxAttribute> for FormatJsxAttribute {
    fn fmt_fields(&self, node: &JsxAttribute, f: &mut JsFormatter) -> FormatResult<()> {
        let JsxAttributeFields { name, initializer } = node.as_fields();

        write![
            f,
            [
                name.format(),
                FormatJsxAttributeDanglingComments { attribute: node },
                initializer.format()
            ]
        ]
    }

    fn fmt_dangling_comments(&self, _: &JsxAttribute, _: &mut JsFormatter) -> FormatResult<()> {
        // Formatted inside of `fmt_fields`
        Ok(())
    }
}

/// Formats the comments that moved from after the `=` of an attribute to before it on the line of
/// the name. A line comment, and every comment after it, prints at the end of the line.
struct FormatJsxAttributeDanglingComments<'a> {
    attribute: &'a JsxAttribute,
}

impl Format<JsFormatContext> for FormatJsxAttributeDanglingComments<'_> {
    fn fmt(&self, f: &mut Formatter<JsFormatContext>) -> FormatResult<()> {
        let comments = f.context().comments().clone();
        let mut previous_is_line = false;
        let mut is_in_line_suffix = false;

        for comment in comments.dangling_comments(self.attribute.syntax()) {
            let format_comment = FormatRefWithRule::new(comment, FormatJsLeadingComment);

            if is_in_line_suffix || comment.kind().is_line() {
                let separator = format_with(|f| {
                    if previous_is_line {
                        write!(f, [hard_line_break()])
                    } else {
                        write!(f, [space()])
                    }
                });
                write!(
                    f,
                    [
                        line_suffix(&format_args![separator, format_comment]),
                        expand_parent()
                    ]
                )?;
                is_in_line_suffix = true;
            } else {
                write!(f, [space(), format_comment])?;
            }

            previous_is_line = comment.kind().is_line();
            comment.mark_formatted();
        }

        Ok(())
    }
}
