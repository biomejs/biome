use crate::prelude::*;
use crate::utils::FormatStatementSemicolon;

use biome_formatter::{CstFormatContext, write};
use biome_js_syntax::expression_left_side::AnyJsExpressionLeftSide;
use biome_js_syntax::parentheses::NeedsParentheses;
use biome_js_syntax::{
    AnyJsAssignment, AnyJsAssignmentPattern, AnyJsExpression, AnyJsLiteralExpression,
    JsExpressionStatement, JsExpressionStatementFields, JsScript, JsSyntaxKind, JsUnaryOperator, T,
};
use biome_rowan::{AstNode, AstNodeList, SyntaxNodeOptionExt};

#[derive(Debug, Clone, Default)]
pub(crate) struct FormatJsExpressionStatement;

impl FormatNodeRule<JsExpressionStatement> for FormatJsExpressionStatement {
    fn fmt_leading_comments(
        &self,
        node: &JsExpressionStatement,
        f: &mut JsFormatter,
    ) -> FormatResult<()> {
        // Insert an empty line when the previous statement has an empty line before semicolon,
        // or before the comments in front of it that lead this statement.
        if let Some(token) = node
            .syntax()
            .prev_sibling()
            .and_then(|sibling| sibling.last_token())
            && token.kind() == T![;]
            && get_lines_before_token(&token) > 1
            && (!token.has_leading_comments()
                || f.comments()
                    .leading_comments(node.syntax())
                    .first()
                    .is_some_and(|comment| {
                        token
                            .leading_trivia()
                            .text_range()
                            .contains_range(comment.piece().text_range())
                    }))
        {
            write!(f, [empty_line()])?;
        }

        write!(f, [format_leading_comments(node.syntax())])
    }

    fn fmt_node(&self, node: &JsExpressionStatement, f: &mut JsFormatter) -> FormatResult<()> {
        let needs_parentheses = self.needs_parentheses(node);
        let is_after_bogus = f
            .elements()
            .start_tag(TagKind::Verbatim)
            .is_some_and(|signal| match signal {
                Tag::StartVerbatim(kind) => kind.is_bogus(),
                _ => unreachable!(),
            });

        if f.options().semicolons().is_as_needed()
            // Don't perform semicolon insertion if the previous statement is an bogus statement.
            && !is_after_bogus
            && !is_vue_event_handler_statement(node, f)
            && (needs_parentheses || needs_semicolon(node))
        {
            write!(f, [token(";")])?;
        }

        if needs_parentheses {
            write!(f, [token("(")])?;
        }

        self.fmt_fields(node, f)?;

        if needs_parentheses {
            write!(f, [token(")")])?;
        }

        Ok(())
    }

    fn fmt_fields(&self, node: &JsExpressionStatement, f: &mut JsFormatter) -> FormatResult<()> {
        let JsExpressionStatementFields {
            expression,
            semicolon_token,
        } = node.as_fields();

        let has_dangling_comments = f.context().comments().has_dangling_comments(node.syntax());

        write!(f, [expression.format()])?;
        if is_vue_event_handler_statement(node, f) {
            // Vue calls the function that `handler` refers to, but doesn't call
            // it for `handler;`. Any other statement is written like an
            // expression, without a semicolon.
            match &semicolon_token {
                Some(semicolon_token) if is_vue_function_reference(&expression?) => {
                    write!(f, [semicolon_token.format()])?;
                }
                Some(semicolon_token) => write!(f, [format_removed(semicolon_token)])?,
                None => {}
            }
        } else {
            write!(f, [FormatStatementSemicolon::new(semicolon_token.as_ref())])?;
        }

        if has_dangling_comments {
            write!(f, [space(), format_dangling_comments(node.syntax())])?;
        }

        Ok(())
    }

    fn fmt_dangling_comments(
        &self,
        _: &JsExpressionStatement,
        _: &mut JsFormatter,
    ) -> FormatResult<()> {
        // Formatted inside of `fmt_fields`
        Ok(())
    }
}

/// Returns `true` if the statement is the only content of a Vue event handler,
/// such as `@click="count++"`.
fn is_vue_event_handler_statement(node: &JsExpressionStatement, f: &JsFormatter) -> bool {
    if !f
        .options()
        .source_type()
        .as_embedding_kind()
        .is_vue_event_handler()
    {
        return false;
    }

    let Some(list) = node.syntax().parent() else {
        return false;
    };
    list.kind() == JsSyntaxKind::JS_STATEMENT_LIST
        && list.children().count() == 1
        && list
            .parent()
            .and_then(JsScript::cast)
            .is_some_and(|script| script.directives().is_empty())
}

/// Returns `true` if Vue uses `expression` as the handler itself when it's the
/// whole value of an event handler, rather than running it as a statement.
fn is_vue_function_reference(expression: &AnyJsExpression) -> bool {
    match expression.clone().omit_parentheses() {
        AnyJsExpression::JsIdentifierExpression(identifier) => !identifier
            .name()
            .and_then(|name| name.value_token())
            .is_ok_and(|token| token.text_trimmed() == "undefined"),
        AnyJsExpression::JsStaticMemberExpression(_)
        | AnyJsExpression::JsComputedMemberExpression(_)
        | AnyJsExpression::JsArrowFunctionExpression(_)
        | AnyJsExpression::JsFunctionExpression(_) => true,
        _ => false,
    }
}

/// Returns `true` if a semicolon is required to keep the semantics of the program.
///
/// Semicolons are optional in most places in JavaScript, but they are sometimes required. Generally,
/// semicolons are necessary if an identifier + start of a statement may form a valid expression. For example:
///
/// ```javascript
/// a
/// ["b"]
/// ```
///
/// The above can either be the computed member expression `a["b"]` or the identifier `a` followed by an
/// expression statement `["b"]`.
///
/// Tokens that need a semicolon are:
///
/// * binary operators: `<`, `+`, `-`,  ...
/// * `[` or `(`
/// * ticks: `\``
fn needs_semicolon(node: &JsExpressionStatement) -> bool {
    use AnyJsExpression::*;

    if !matches!(
        node.syntax().parent().kind(),
        Some(JsSyntaxKind::JS_MODULE_ITEM_LIST | JsSyntaxKind::JS_STATEMENT_LIST)
    ) {
        return false;
    }

    let Ok(expression) = node.expression() else {
        return false;
    };

    let mut expression: Option<AnyJsExpressionLeftSide> = Some(expression.into());

    while let Some(current) = expression.take() {
        let needs_semi = match &current {
            AnyJsExpressionLeftSide::AnyJsExpression(expression) => match expression {
                JsArrayExpression(_)
                | JsParenthesizedExpression(_)
                | AnyJsLiteralExpression(self::AnyJsLiteralExpression::JsRegexLiteralExpression(
                    _,
                ))
                | TsTypeAssertionExpression(_)
                | JsArrowFunctionExpression(_)
                | JsxTagExpression(_) => true,

                JsTemplateExpression(template) => template.tag().is_none(),
                JsUnaryExpression(unary) => matches!(
                    unary.operator(),
                    Ok(JsUnaryOperator::Plus | JsUnaryOperator::Minus)
                ),

                _ => false,
            },
            AnyJsExpressionLeftSide::JsPrivateName(_) => false,
            AnyJsExpressionLeftSide::AnyJsAssignmentPattern(assignment) => matches!(
                assignment,
                AnyJsAssignmentPattern::JsArrayAssignmentPattern(_)
                    | AnyJsAssignmentPattern::AnyJsAssignment(
                        AnyJsAssignment::JsParenthesizedAssignment(_)
                            | AnyJsAssignment::TsTypeAssertionAssignment(_)
                    )
            ),
        };

        if needs_semi || current.needs_parentheses() {
            return true;
        }

        expression = match current.left_expression() {
            Some(inner) => Some(inner),
            None => return false,
        };
    }

    false
}
