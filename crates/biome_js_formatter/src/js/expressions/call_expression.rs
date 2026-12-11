use crate::js::expressions::call_arguments::is_simple_module_import;
use crate::prelude::*;
use crate::utils::member_chain::MemberChain;

use biome_formatter::write;
use biome_js_syntax::parentheses::NeedsParentheses;
use biome_js_syntax::{AnyJsExpression, JsCallExpression, JsCallExpressionFields, JsSyntaxNode};
use biome_rowan::AstNode;

#[derive(Debug, Clone, Default)]
pub(crate) struct FormatJsCallExpression;

impl FormatNodeRule<JsCallExpression> for FormatJsCallExpression {
    fn fmt_fields(&self, node: &JsCallExpression, f: &mut JsFormatter) -> FormatResult<()> {
        let JsCallExpressionFields {
            callee,
            optional_chain_token,
            type_arguments,
            arguments,
        } = node.as_fields();

        let callee = callee?;
        let arguments = arguments?;

        if matches!(
            callee,
            AnyJsExpression::JsStaticMemberExpression(_)
                | AnyJsExpression::JsComputedMemberExpression(_)
        ) && !callee.needs_parentheses()
            && !is_simple_module_import(&arguments, f.comments())
        {
            let member_chain = MemberChain::from_call_expression(
                node.clone(),
                f.comments(),
                f.options().tab_width(),
            )?;

            member_chain.fmt(f)
        } else {
            let format_inner = format_with(|f| {
                write!(
                    f,
                    [
                        callee.format(),
                        FormatTrailingCommentsBoundary(Some(callee.syntax())),
                        optional_chain_token.format(),
                        type_arguments.format(),
                        FormatTrailingCommentsBoundary(
                            type_arguments.as_ref().map(AstNode::syntax)
                        ),
                        arguments.format()
                    ]
                )
            });

            if matches!(callee, AnyJsExpression::JsCallExpression(_)) {
                write!(f, [group(&format_inner)])
            } else {
                write!(f, [format_inner])
            }
        }
    }

    fn needs_parentheses(&self, item: &JsCallExpression) -> bool {
        item.needs_parentheses()
    }
}

/// Prints a line break after the trailing line comments of a callee or its type
/// arguments, so that they stay before the `(` of the call.
pub(crate) struct FormatTrailingCommentsBoundary<'a>(pub(crate) Option<&'a JsSyntaxNode>);

impl Format<JsFormatContext> for FormatTrailingCommentsBoundary<'_> {
    fn fmt(&self, f: &mut JsFormatter) -> FormatResult<()> {
        match self.0 {
            Some(node) if f.comments().has_trailing_comments(node) => {
                write!(f, [line_suffix_boundary()])
            }
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {

    use crate::{assert_needs_parentheses, assert_not_needs_parentheses};
    use biome_js_syntax::JsCallExpression;

    #[test]
    fn needs_parentheses() {
        assert_needs_parentheses!("new (call())()", JsCallExpression);

        assert_not_needs_parentheses!("a?.()!.c", JsCallExpression);
        assert_not_needs_parentheses!("(a?.())!.c", JsCallExpression);

        assert_not_needs_parentheses!("(call())()", JsCallExpression[1]);
        assert_not_needs_parentheses!("getLogger().error(err);", JsCallExpression[0]);
        assert_not_needs_parentheses!("getLogger().error(err);", JsCallExpression[1]);
    }
}
