use crate::prelude::*;

use crate::utils::format_node_without_comments::{
    FormatAnyJsExpressionWithoutComments, formats_own_dangling_comments,
};
use crate::verbatim::{SuppressedParentheses, format_suppressed_node_skip_comments};
use biome_formatter::write;
use biome_js_syntax::{
    AnyJsExpression, JsSyntaxToken, JsxSpreadAttribute, JsxSpreadAttributeFields,
};

#[derive(Debug, Clone, Default)]
pub struct FormatJsxSpreadAttribute;

impl FormatNodeRule<JsxSpreadAttribute> for FormatJsxSpreadAttribute {
    fn fmt_fields(&self, node: &JsxSpreadAttribute, f: &mut JsFormatter) -> FormatResult<()> {
        let JsxSpreadAttributeFields {
            l_curly_token,
            dotdotdot_token,
            argument,
            r_curly_token,
        } = node.as_fields();

        write!(
            f,
            [FormatJsxSpread {
                l_curly_token: l_curly_token?,
                dotdotdot_token: dotdotdot_token?,
                argument: argument?,
                r_curly_token: r_curly_token?,
            }]
        )
    }
}

/// Formats the `{...argument}` of a JSX spread attribute or spread child. The comments of the
/// argument print before the `...`.
pub(crate) struct FormatJsxSpread {
    pub(crate) l_curly_token: JsSyntaxToken,
    pub(crate) dotdotdot_token: JsSyntaxToken,
    pub(crate) argument: AnyJsExpression,
    pub(crate) r_curly_token: JsSyntaxToken,
}

impl Format<JsFormatContext> for FormatJsxSpread {
    fn fmt(&self, f: &mut Formatter<JsFormatContext>) -> FormatResult<()> {
        let Self {
            l_curly_token,
            dotdotdot_token,
            argument,
            r_curly_token,
        } = self;
        let delimiter_spacing = f.options().delimiter_spacing().value();

        let format_inner = format_with(|f| {
            write!(
                f,
                [
                    format_leading_comments(argument.syntax()),
                    dotdotdot_token.format(),
                ]
            )?;
            if f.comments().is_suppressed(argument.syntax()) {
                write!(
                    f,
                    [format_suppressed_node_skip_comments(argument.syntax())
                        .with_parentheses(SuppressedParentheses::Source)]
                )?;
            } else {
                FormatAnyJsExpressionWithoutComments.fmt(argument, f)?;
                if !formats_own_dangling_comments(argument) {
                    write!(
                        f,
                        [format_dangling_comments(argument.syntax()).with_soft_block_indent()]
                    )?;
                }
            }
            write!(
                f,
                [
                    format_trailing_comments(argument.syntax()),
                    line_suffix_boundary()
                ]
            )
        });

        write!(f, [l_curly_token.format()])?;

        if f.comments().has_comments(argument.syntax()) {
            if delimiter_spacing {
                // With delimiter spacing, try to fit on one line with spaces
                write!(
                    f,
                    [group(&soft_block_indent_with_maybe_space(
                        &format_inner,
                        true
                    ))]
                )?;
            } else {
                write!(f, [soft_block_indent(&format_inner)])?;
            }
        } else if delimiter_spacing {
            write!(f, [space(), format_inner, space()])?;
        } else {
            write!(f, [format_inner])?;
        }

        write!(f, [r_curly_token.format()])
    }
}
