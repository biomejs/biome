use crate::prelude::*;
use biome_formatter::{CstFormatContext, write};

use biome_js_syntax::{JsEmptyStatement, JsEmptyStatementFields, JsSyntaxKind};
use biome_rowan::{AstNode, SyntaxNodeOptionExt};

#[derive(Debug, Clone, Default)]
pub(crate) struct FormatJsEmptyStatement;

impl FormatNodeRule<JsEmptyStatement> for FormatJsEmptyStatement {
    fn fmt_fields(&self, node: &JsEmptyStatement, f: &mut JsFormatter) -> FormatResult<()> {
        let JsEmptyStatementFields { semicolon_token } = node.as_fields();
        let is_body = matches!(
            node.syntax().parent().kind(),
            Some(
                JsSyntaxKind::JS_DO_WHILE_STATEMENT
                    | JsSyntaxKind::JS_IF_STATEMENT
                    | JsSyntaxKind::JS_ELSE_CLAUSE
                    | JsSyntaxKind::JS_WHILE_STATEMENT
                    | JsSyntaxKind::JS_FOR_IN_STATEMENT
                    | JsSyntaxKind::JS_FOR_OF_STATEMENT
                    | JsSyntaxKind::JS_FOR_STATEMENT
                    | JsSyntaxKind::JS_WITH_STATEMENT
                    | JsSyntaxKind::JS_LABELED_STATEMENT
            )
        );

        if is_body {
            if f.context().comments().has_leading_comments(node.syntax()) {
                write!(f, [space(), format_leading_comments(node.syntax())])?;
            }
            return write!(f, [semicolon_token.format()]);
        }

        let comments = f.context().comments();
        let leading_comments = comments.leading_comments(node.syntax());
        let leading_comments_with_break = leading_comments
            .iter()
            .any(|comment| comment.lines_before() > 0 || comment.kind().is_line());

        if leading_comments
            .first()
            .is_some_and(|comment| comment.lines_before() > 1)
        {
            write!(f, [empty_line()])?;
        } else if leading_comments_with_break {
            write!(f, [hard_line_break()])?;
        }
        write!(
            f,
            [
                format_leading_comments(node.syntax()),
                format_removed(&semicolon_token?)
            ]
        )
    }

    fn fmt_leading_comments(&self, _: &JsEmptyStatement, _: &mut JsFormatter) -> FormatResult<()> {
        // Formatted inside of `fmt_fields`
        Ok(())
    }
}
