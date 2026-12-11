use crate::js::expressions::sequence_expression::FormatJsSequenceExpression;
use crate::prelude::*;
use crate::utils::{FormatOptionalSemicolon, FormatStatementSemicolon};
use crate::verbatim::FormatInParentParentheses;

use biome_formatter::{CstFormatContext, format_args, write};
use biome_js_syntax::binary_like_expression::AnyJsBinaryLikeExpression;
use biome_js_syntax::expression_left_side::AnyJsExpressionLeftSide;
use biome_js_syntax::{
    AnyJsExpression, JsReturnStatement, JsSequenceExpression, JsSyntaxToken, JsThrowStatement,
};
use biome_rowan::{SyntaxResult, declare_node_union};

#[derive(Debug, Clone, Default)]
pub(crate) struct FormatJsReturnStatement;

impl FormatNodeRule<JsReturnStatement> for FormatJsReturnStatement {
    fn fmt_fields(&self, node: &JsReturnStatement, f: &mut JsFormatter) -> FormatResult<()> {
        AnyJsStatementWithArgument::from(node.clone()).fmt(f)
    }

    fn fmt_dangling_comments(
        &self,
        _: &JsReturnStatement,
        _: &mut JsFormatter,
    ) -> FormatResult<()> {
        // Formatted inside of `JsAnyStatementWithArgument`
        Ok(())
    }
}

declare_node_union! {
    pub(super) AnyJsStatementWithArgument = JsThrowStatement | JsReturnStatement
}

impl Format<JsFormatContext> for AnyJsStatementWithArgument {
    fn fmt(&self, f: &mut Formatter<JsFormatContext>) -> FormatResult<()> {
        write!(f, [self.operation_token().format()])?;

        let argument = self.argument()?;

        if let Some(semicolon) = self.semicolon_token() {
            if let Some(argument) = argument {
                write!(f, [space(), FormatReturnLikeArgument::new(&argument)])?;
            }

            let comments = f.context().comments();
            let has_dangling_comments = comments.has_dangling_comments(self.syntax());

            let is_last_comment_line = comments
                .trailing_comments(self.syntax())
                .last()
                .or_else(|| comments.dangling_comments(self.syntax()).last())
                .is_some_and(|comment| comment.kind().is_line());

            if is_last_comment_line {
                write!(f, [FormatOptionalSemicolon::new(Some(&semicolon))])?;
            }

            if has_dangling_comments {
                write!(f, [space(), format_dangling_comments(self.syntax())])?;
            }

            if !is_last_comment_line {
                write!(f, [FormatOptionalSemicolon::new(Some(&semicolon))])?;
            }

            Ok(())
        } else {
            if let Some(argument) = &argument {
                write!(f, [space(), FormatReturnLikeArgument::new(argument)])?;
            }

            write!(f, [FormatStatementSemicolon::new(None)])
        }
    }
}

impl AnyJsStatementWithArgument {
    fn operation_token(&self) -> SyntaxResult<JsSyntaxToken> {
        match self {
            Self::JsThrowStatement(throw) => throw.throw_token(),
            Self::JsReturnStatement(ret) => ret.return_token(),
        }
    }

    fn argument(&self) -> SyntaxResult<Option<AnyJsExpression>> {
        match self {
            Self::JsThrowStatement(throw) => throw.argument().map(Some),
            Self::JsReturnStatement(ret) => Ok(ret.argument()),
        }
    }

    fn semicolon_token(&self) -> Option<JsSyntaxToken> {
        match self {
            Self::JsThrowStatement(throw) => throw.semicolon_token(),
            Self::JsReturnStatement(ret) => ret.semicolon_token(),
        }
    }
}

/// Formats the argument of `return`, `throw`, or `yield`, wrapping it in parentheses
/// when it has leading comments or when a sequence or binary argument breaks.
pub(crate) struct FormatReturnLikeArgument<'a> {
    argument: &'a AnyJsExpression,
}

impl<'a> FormatReturnLikeArgument<'a> {
    pub(crate) fn new(argument: &'a AnyJsExpression) -> Self {
        Self { argument }
    }
}

impl Format<JsFormatContext> for FormatReturnLikeArgument<'_> {
    fn fmt(&self, f: &mut Formatter<JsFormatContext>) -> FormatResult<()> {
        let argument = self.argument;
        let is_suppressed = f.comments().is_suppressed(argument.syntax());

        // A JSX tag prints its comments in its own parentheses, unless it's suppressed.
        if has_argument_leading_comments(argument, f.context().comments())
            && (!matches!(argument, AnyJsExpression::JsxTagExpression(_)) || is_suppressed)
        {
            match argument {
                // These parentheses replace the assignment's own.
                AnyJsExpression::JsAssignmentExpression(assignment) if !is_suppressed => write!(
                    f,
                    [
                        token("("),
                        block_indent(&assignment.format().with_options(false)),
                        token(")")
                    ]
                ),
                _ => write!(
                    f,
                    [
                        token("("),
                        block_indent(
                            &FormatInParentParentheses::new(argument).replacing_own_parentheses()
                        ),
                        token(")")
                    ]
                ),
            }
        } else if let AnyJsExpression::JsSequenceExpression(sequence) = argument
            && !is_suppressed
        {
            write!(
                f,
                [
                    format_leading_comments(sequence.syntax()),
                    group(&format_args![
                        token("("),
                        soft_block_indent(&FormatSequenceWithoutComments { sequence }),
                        token(")")
                    ]),
                    format_trailing_comments(sequence.syntax())
                ]
            )
        } else if AnyJsBinaryLikeExpression::can_cast(argument.syntax().kind()) && !is_suppressed {
            write!(
                f,
                [group(&format_args![
                    if_group_breaks(&token("(")),
                    soft_block_indent(&argument.format()),
                    if_group_breaks(&token(")"))
                ])]
            )
        } else {
            write!(f, [argument.format()])
        }
    }
}

/// Formats a sequence without its comments, which the caller prints outside its parentheses.
struct FormatSequenceWithoutComments<'a> {
    sequence: &'a JsSequenceExpression,
}

impl Format<JsFormatContext> for FormatSequenceWithoutComments<'_> {
    fn fmt(&self, f: &mut Formatter<JsFormatContext>) -> FormatResult<()> {
        FormatJsSequenceExpression::default().fmt_node(self.sequence, f)
    }
}

/// Tests if the passed in argument has any leading comments. This is the case if
/// * the argument has any leading comment
/// * the argument's left side has any leading comment (see [get_expression_left_side]).
///
/// Traversing the left nodes is necessary in case the first node is parenthesized because
/// parentheses will be removed (and be re-added by the return statement, but only if the argument breaks)
fn has_argument_leading_comments(argument: &AnyJsExpression, comments: &JsComments) -> bool {
    let mut current: Option<AnyJsExpressionLeftSide> = Some(argument.clone().into());

    while let Some(expression) = current {
        if comments.has_leading_own_line_comment(expression.syntax()) {
            return true;
        }

        if comments
            .leading_comments(argument.syntax())
            .iter()
            .any(|comment| comment.piece().has_newline())
        {
            return true;
        };

        current = expression.left_expression();
    }

    false
}
