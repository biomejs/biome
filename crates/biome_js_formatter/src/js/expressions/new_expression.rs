use crate::js::expressions::call_expression::FormatTrailingCommentsBoundary;
use crate::prelude::*;

use biome_formatter::write;
use biome_js_syntax::JsNewExpression;
use biome_js_syntax::JsNewExpressionFields;
use biome_js_syntax::parentheses::NeedsParentheses;
use biome_rowan::AstNode;

#[derive(Debug, Clone, Default)]
pub(crate) struct FormatJsNewExpression;

impl FormatNodeRule<JsNewExpression> for FormatJsNewExpression {
    fn fmt_fields(&self, node: &JsNewExpression, f: &mut JsFormatter) -> FormatResult<()> {
        let JsNewExpressionFields {
            new_token,
            callee,
            type_arguments,
            arguments,
        } = node.as_fields();

        let callee = callee?;

        write![
            f,
            [
                new_token.format(),
                space(),
                callee.format(),
                FormatTrailingCommentsBoundary(Some(callee.syntax())),
                type_arguments.format(),
                FormatTrailingCommentsBoundary(type_arguments.as_ref().map(AstNode::syntax)),
            ]
        ]?;

        match arguments {
            Some(arguments) => {
                write!(f, [arguments.format()])
            }
            None => {
                write!(f, [token("("), token(")")])
            }
        }
    }

    fn needs_parentheses(&self, item: &JsNewExpression) -> bool {
        item.needs_parentheses()
    }
}
