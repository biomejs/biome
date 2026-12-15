use crate::prelude::*;
use biome_css_syntax::{CssBinaryExpression, CssBinaryExpressionFields};
use biome_formatter::{format_args, write};

#[derive(Debug, Clone, Default)]
pub(crate) struct FormatCssBinaryExpression;
impl FormatNodeRule<CssBinaryExpression> for FormatCssBinaryExpression {
    fn fmt_fields(&self, node: &CssBinaryExpression, f: &mut CssFormatter) -> FormatResult<()> {
        let CssBinaryExpressionFields {
            left,
            operator,
            right,
        } = node.as_fields();

        write!(f, [left.format(), space(), operator.format()])?;

        // `a + b + c` parses as `a + (b + c)`. Only the outermost expression
        // indents, so every continuation line gets the same single indent,
        // like Prettier:
        //
        // ```css
        // calc(
        //     var(--a) +
        //       var(--b) +
        //       var(--c)
        // )
        // ```
        if node
            .syntax()
            .parent()
            .is_some_and(|parent| CssBinaryExpression::can_cast(parent.kind()))
        {
            write!(f, [soft_line_break_or_space(), right.format()])
        } else {
            write!(
                f,
                [indent(&format_args![
                    soft_line_break_or_space(),
                    right.format()
                ])]
            )
        }
    }
}
