use crate::prelude::*;
use crate::verbatim::FormatInParentParentheses;

use biome_formatter::{format_args, write};
use biome_js_syntax::binary_like_expression::AnyJsBinaryLikeExpression;
use biome_js_syntax::parentheses::NeedsParentheses;
use biome_js_syntax::{AnyJsExpression, JsSyntaxKind, JsSyntaxNode, JsUnaryExpression};
use biome_js_syntax::{JsUnaryExpressionFields, JsUnaryOperator};

#[derive(Debug, Clone, Default)]
pub(crate) struct FormatJsUnaryExpression;

impl FormatJsUnaryExpression {
    pub(crate) fn can_omit_argument_parentheses(argument: &JsSyntaxNode, f: &JsFormatter) -> bool {
        AnyJsBinaryLikeExpression::can_cast(argument.kind()) && Self::wraps_argument(argument, f)
    }

    /// Returns `true` if the unary expression prints `argument` in parentheses with its comments.
    /// A suppressed argument without leading comments prints its comments in its own parentheses.
    fn wraps_argument(argument: &JsSyntaxNode, f: &JsFormatter) -> bool {
        argument
            .parent()
            .is_some_and(|parent| parent.kind() == JsSyntaxKind::JS_UNARY_EXPRESSION)
            && f.comments().has_comments(argument)
            && !(f.comments().is_suppressed(argument)
                && !f.comments().has_leading_comments(argument))
    }
}

impl FormatNodeRule<JsUnaryExpression> for FormatJsUnaryExpression {
    fn fmt_fields(&self, node: &JsUnaryExpression, f: &mut JsFormatter) -> FormatResult<()> {
        let JsUnaryExpressionFields {
            operator_token,
            argument,
        } = node.as_fields();

        let operation = node.operator()?;
        let operator_token = operator_token?;
        let argument = argument?;

        write!(f, [operator_token.format()])?;

        let is_keyword_operator = matches!(
            operation,
            JsUnaryOperator::Delete | JsUnaryOperator::Void | JsUnaryOperator::Typeof
        );

        if is_keyword_operator {
            write!(f, [space()])?;
        }

        // Add delimiter spacing after logical not operator (!) when enabled
        // Only add space after the LAST ! in a chain (e.g., !! a, not ! ! a)
        let should_insert_space = f.options().delimiter_spacing().value();
        let is_logical_not = operation == JsUnaryOperator::LogicalNot;

        // Check if the argument is also a logical not - if so, don't add space here
        let argument_is_logical_not = matches!(
            &argument,
            AnyJsExpression::JsUnaryExpression(unary) if unary.operator() == Ok(JsUnaryOperator::LogicalNot)
        );

        // Only add delimiter spacing if this is logical not AND arg is NOT another logical not
        let add_delimiter_space = is_logical_not && should_insert_space && !argument_is_logical_not;

        let maybe_not_space = format_with(|f| {
            if add_delimiter_space {
                write!(f, [space()])
            } else {
                Ok(())
            }
        });

        if Self::wraps_argument(argument.syntax(), f) {
            write!(
                f,
                [group(&format_args![
                    maybe_not_space,
                    token("("),
                    soft_block_indent_with_maybe_space(
                        &FormatInParentParentheses::new(&argument),
                        add_delimiter_space
                    ),
                    token(")")
                ])]
            )
        } else {
            write![f, [maybe_not_space, argument.format()]]
        }
    }

    fn needs_parentheses(&self, item: &JsUnaryExpression) -> bool {
        item.needs_parentheses()
    }
}

#[cfg(test)]
mod tests {

    use crate::{assert_needs_parentheses, assert_not_needs_parentheses};
    use biome_js_syntax::JsUnaryExpression;

    #[test]
    fn needs_parentheses() {
        assert_needs_parentheses!("class A extends (!B) {}", JsUnaryExpression);

        assert_needs_parentheses!("(!foo) instanceof Bar", JsUnaryExpression);
        assert_needs_parentheses!("(!foo) instanceof Bar", JsUnaryExpression);
        assert_needs_parentheses!("(~foo) in bar", JsUnaryExpression);
        assert_needs_parentheses!("(~foo) in bar", JsUnaryExpression);

        assert_needs_parentheses!("(+a).b", JsUnaryExpression);
        assert_needs_parentheses!("(+a)[b]", JsUnaryExpression);
        assert_not_needs_parentheses!("a[+b]", JsUnaryExpression);

        assert_needs_parentheses!("(+a)`template`", JsUnaryExpression);

        assert_needs_parentheses!("(+a)()", JsUnaryExpression);
        assert_needs_parentheses!("new (+a)()", JsUnaryExpression);

        assert_needs_parentheses!("(+a)!", JsUnaryExpression);

        assert_needs_parentheses!("(+a) ** 3", JsUnaryExpression);
        assert_not_needs_parentheses!("(+a) + 3", JsUnaryExpression);
    }
}
