use crate::prelude::*;
use crate::utils::{FormatSemicolon, FormatStatementSemicolon};
use crate::verbatim::{SuppressedNodeParentheses, SuppressedParentheses, format_suppressed_node};

use biome_formatter::{CstFormatContext, FormatContext, write};
use biome_js_syntax::expression_left_side::AnyJsExpressionLeftSide;
use biome_js_syntax::parentheses::NeedsParentheses;
use biome_js_syntax::{
    AnyJsAssignment, AnyJsAssignmentPattern, AnyJsExpression, AnyJsLiteralExpression,
    JsExpressionStatement, JsExpressionStatementFields, JsScript, JsSyntaxKind, JsSyntaxNode,
    JsUnaryOperator, T,
};
use biome_rowan::{AstNode, AstNodeList, Direction, SyntaxNodeOptionExt};

#[derive(Debug, Clone, Default)]
pub(crate) struct FormatJsExpressionStatement;

impl FormatNodeRule<JsExpressionStatement> for FormatJsExpressionStatement {
    fn fmt_node(&self, node: &JsExpressionStatement, f: &mut JsFormatter) -> FormatResult<()> {
        let needs_parentheses = self.needs_parentheses(node);

        if can_insert_semicolon(node, f) && (needs_parentheses || needs_semicolon(node, f)) {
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
        } else if is_let_before_declaration_start(node) {
            write!(f, [FormatSemicolon::new(semicolon_token.as_ref())])?;
        } else {
            write!(f, [FormatStatementSemicolon::new(semicolon_token.as_ref())])?;
        }

        if has_dangling_comments {
            write!(f, [space(), format_dangling_comments(node.syntax())])?;
        }

        Ok(())
    }

    fn fmt_suppressed(
        &self,
        node: &JsExpressionStatement,
        f: &mut JsFormatter,
    ) -> FormatResult<()> {
        write!(
            f,
            [format_suppressed_node(node.syntax())
                .with_leading_semicolon(needs_verbatim_asi_guard(node, f))]
        )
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

/// Returns `true` if the statement, printed as it is in the source, needs a leading `;` that
/// protects it from ASI.
pub(crate) fn needs_verbatim_asi_guard(node: &JsExpressionStatement, f: &JsFormatter) -> bool {
    can_insert_semicolon(node, f) && starts_with_asi_hazard(node, f)
}

/// Returns `true` if the statement may start with a `;` that protects it from ASI.
fn can_insert_semicolon(node: &JsExpressionStatement, f: &JsFormatter) -> bool {
    // Don't perform semicolon insertion if the previous statement is an bogus statement.
    let is_after_bogus =
        f.elements()
            .start_tag(TagKind::Verbatim)
            .is_some_and(|signal| match signal {
                Tag::StartVerbatim(kind) => kind.is_bogus(),
                _ => unreachable!(),
            });

    f.options().semicolons().is_as_needed()
        && !is_after_bogus
        && !is_vue_event_handler_statement(node, f)
        && !follows_let_with_semicolon(node, f)
}

/// Returns `true` if the source text of a statement in a statement list starts with a character
/// that continues the previous statement without a `;` in between.
fn starts_with_asi_hazard(node: &JsExpressionStatement, f: &JsFormatter) -> bool {
    if !is_in_statement_list(node) {
        return false;
    }
    let first_char = match f.context().source_map() {
        Some(source_map) => source_map
            .source()
            .text_slice(source_map.trimmed_source_range(node.syntax()))
            .char_at(0.into()),
        None => node.syntax().text_trimmed().char_at(0.into()),
    };
    is_asi_hazard(first_char)
}

/// Returns `true` if the suppressed expression `node` prints a first character that continues the
/// previous statement without a `;` in between.
fn suppressed_expression_starts_with_asi_hazard(
    node: &AnyJsExpressionLeftSide,
    f: &JsFormatter,
) -> bool {
    let parentheses = SuppressedNodeParentheses::new(
        node.syntax(),
        SuppressedParentheses::Source,
        true,
        f.context().source_map(),
    );
    is_asi_hazard(parentheses.first_char(node.syntax(), f))
}

fn is_asi_hazard(first_char: Option<char>) -> bool {
    first_char.is_some_and(|char| matches!(char, '[' | '(' | '`' | '+' | '-' | '/' | '<' | ':'))
}

/// Returns `true` if `node` is the identifier `let`, which a script can use as a name, and the
/// next statement in its list starts with a binding name or pattern. Without a `;` in between,
/// `let;\nfoo` would become the declaration `let\nfoo`.
fn is_let_before_declaration_start(node: &JsExpressionStatement) -> bool {
    let is_let = matches!(
        node.expression(),
        Ok(AnyJsExpression::JsIdentifierExpression(identifier))
            if identifier
                .name()
                .and_then(|name| name.value_token())
                .is_ok_and(|token| token.text_trimmed() == "let")
    );

    is_let
        && is_in_statement_list(node)
        && sibling_statement(node, Direction::Next)
            .and_then(|next| next.first_token())
            .is_some_and(|token| {
                let kind = token.kind();
                kind == JsSyntaxKind::IDENT
                    || kind.is_contextual_keyword()
                    || kind.is_future_reserved_keyword()
                    || matches!(kind, T!['['] | T!['{'])
            })
}

/// Returns `true` if the previous statement is a `let` that prints a `;`, which already protects
/// `node` from ASI.
fn follows_let_with_semicolon(node: &JsExpressionStatement, f: &JsFormatter) -> bool {
    sibling_statement(node, Direction::Prev)
        .and_then(JsExpressionStatement::cast)
        .is_some_and(|previous| {
            !f.comments().is_suppressed(previous.syntax())
                && is_let_before_declaration_start(&previous)
        })
}

/// Returns the closest statement before or after `node` in its list, skipping empty statements,
/// which the formatter can remove.
fn sibling_statement(node: &JsExpressionStatement, direction: Direction) -> Option<JsSyntaxNode> {
    node.syntax()
        .siblings(direction)
        .skip(1)
        .find(|sibling| sibling.kind() != JsSyntaxKind::JS_EMPTY_STATEMENT)
}

fn is_in_statement_list(node: &JsExpressionStatement) -> bool {
    matches!(
        node.syntax().parent().kind(),
        Some(JsSyntaxKind::JS_MODULE_ITEM_LIST | JsSyntaxKind::JS_STATEMENT_LIST)
    )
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
fn needs_semicolon(node: &JsExpressionStatement, f: &JsFormatter) -> bool {
    use AnyJsExpression::*;

    if !is_in_statement_list(node) {
        return false;
    }

    let Ok(expression) = node.expression() else {
        return false;
    };

    let mut expression: Option<AnyJsExpressionLeftSide> = Some(expression.into());

    while let Some(current) = expression.take() {
        if f.comments().is_suppressed(current.syntax()) {
            return suppressed_expression_starts_with_asi_hazard(&current, f);
        }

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
