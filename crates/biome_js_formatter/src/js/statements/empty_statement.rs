use crate::comments::FormatJsLeadingComment;
use crate::prelude::*;
use biome_formatter::{CstFormatContext, FormatRefWithRule, write};

use biome_js_syntax::{JsEmptyStatement, JsEmptyStatementFields, JsSyntaxKind, JsSyntaxNode};
use biome_rowan::{AstNode, SyntaxNodeOptionExt};

#[derive(Debug, Clone, Default)]
pub(crate) struct FormatJsEmptyStatement;

impl FormatNodeRule<JsEmptyStatement> for FormatJsEmptyStatement {
    fn fmt_fields(&self, node: &JsEmptyStatement, f: &mut JsFormatter) -> FormatResult<()> {
        let JsEmptyStatementFields { semicolon_token } = node.as_fields();
        if is_empty_statement_body(node.syntax()) {
            return write!(
                f,
                [
                    FormatEmptyBodyComments(node.syntax()),
                    semicolon_token.format()
                ]
            );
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

/// Returns `true` if the empty statement `node` is the body of a loop, `if`, `else`, `with`, or
/// labeled statement.
pub(crate) fn is_empty_statement_body(node: &JsSyntaxNode) -> bool {
    matches!(
        node.parent().kind(),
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
    )
}

/// Formats the leading comments of an empty body on the line of the statement's head:
/// `for (;;) /* comment */ ;`.
struct FormatEmptyBodyComments<'a>(&'a JsSyntaxNode);

impl Format<JsFormatContext> for FormatEmptyBodyComments<'_> {
    fn fmt(&self, f: &mut Formatter<JsFormatContext>) -> FormatResult<()> {
        let comments = f.context().comments().clone();
        let leading_comments = comments.leading_comments(self.0);
        if leading_comments.is_empty() {
            return Ok(());
        }

        // A line comment that the head ends with prints first, on its own line.
        write!(f, [line_suffix_boundary(), space()])?;
        for comment in leading_comments {
            write!(f, [FormatRefWithRule::new(comment, FormatJsLeadingComment)])?;
            if comment.kind().is_line() {
                write!(f, [hard_line_break()])?;
            } else if comment.lines_after() > 0 {
                write!(f, [soft_line_break_or_space()])?;
            } else {
                write!(f, [space()])?;
            }
            comment.mark_formatted();
        }
        Ok(())
    }
}
