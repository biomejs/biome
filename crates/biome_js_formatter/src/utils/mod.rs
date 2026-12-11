pub(crate) mod array;
mod assignment_like;
mod conditional;
mod format_binary_like_expression;
pub mod string_utils;

pub(crate) mod format_class;
pub(crate) mod format_modifiers;
pub(crate) mod format_node_without_comments;
pub(crate) mod function_body;
pub mod jsx;
pub(crate) mod member_chain;
pub(crate) mod object;
mod object_like;
mod object_pattern_like;
#[cfg(test)]
mod quickcheck_utils;
pub(crate) mod test_call;
pub(crate) mod test_each_template;
mod typescript;

use crate::context::Semicolons;
use crate::context::trailing_commas::FormatTrailingCommas;
use crate::prelude::*;
pub(crate) use assignment_like::{
    AnyJsAssignmentLike, AssignmentLikeLayout, with_assignment_layout,
};
use biome_formatter::trivia::FormatDanglingComments;
use biome_formatter::{Buffer, Expand, format_args, write};
use biome_js_syntax::{
    AnyJsExpression, AnyJsStatement, JsCallExpression, JsInitializerClause, JsLanguage,
    JsUnaryExpression, JsUnaryOperator, Modifier,
};
use biome_js_syntax::{JsSyntaxKind, JsSyntaxNode, JsSyntaxToken};
use biome_rowan::{AstNode, AstNodeList, Direction, SyntaxResult};
use biome_text_size::TextSize;
pub(crate) use conditional::{AnyJsConditional, ConditionalJsxChain, is_wrapped_jsx_chain_branch};
pub(crate) use object_like::JsObjectLike;
pub(crate) use object_pattern_like::JsObjectPatternLike;
pub(crate) use string_utils::*;
pub(crate) use typescript::{
    is_object_like_type, should_hug_type, single_member, single_member_chain,
    single_member_type_inner, single_member_wrapper_top,
};

/// Formats the dangling comments of an empty array, array pattern, object, tuple or type
/// literal.
///
/// Like Prettier, a single block comment stays between the brackets, as in `[/* comment */]`,
/// while line comments, several comments, or a multi-line comment break the container. When
/// `expand` is `always`, any comment breaks the container.
pub(crate) fn format_empty_container_comments<'a>(
    node: &'a JsSyntaxNode,
    f: &JsFormatter,
) -> FormatDanglingComments<'a, JsLanguage> {
    let comments = format_dangling_comments(node);
    if f.options().expand() == Expand::Always {
        comments.with_block_indent()
    } else {
        comments.with_soft_block_indent()
    }
}

/// Tests if expression is a long curried call
///
/// ```javascript
/// `connect(a, b, c)(d)`
/// ```
pub(crate) fn is_long_curried_call(expression: Option<&JsCallExpression>) -> bool {
    if let Some(expression) = expression
        && let Some(parent_call) = expression.parent::<JsCallExpression>()
        && let (Ok(arguments), Ok(parent_arguments)) =
            (expression.arguments(), parent_call.arguments())
    {
        let is_callee = matches!(
            parent_call.syntax().kind(),
            JsSyntaxKind::JS_CALL_EXPRESSION | JsSyntaxKind::JS_NEW_EXPRESSION
        );
        return is_callee
            && arguments.args().len() > parent_arguments.args().len()
            && !parent_arguments.args().is_empty();
    }

    false
}

/// Utility function to format the separators of the nodes that belong to the unions
/// of [biome_js_syntax::TsAnyTypeMember].
///
/// We can have two kind of separators: `,`, `;` or ASI.
/// Because of how the grammar crafts the nodes, the parent will add the separator to the node.
/// So here, we create - on purpose - an empty node.
pub(crate) struct FormatTypeMemberSeparator<'a> {
    token: Option<&'a JsSyntaxToken>,
}

impl<'a> FormatTypeMemberSeparator<'a> {
    pub fn new(token: Option<&'a JsSyntaxToken>) -> Self {
        Self { token }
    }
}

impl Format<JsFormatContext> for FormatTypeMemberSeparator<'_> {
    fn fmt(&self, f: &mut JsFormatter) -> FormatResult<()> {
        if let Some(separator) = self.token {
            format_removed(separator).fmt(f)
        } else {
            Ok(())
        }
    }
}

/// Utility function to format the node [biome_js_syntax::JsInitializerClause]
pub(crate) struct FormatInitializerClause<'a> {
    initializer: Option<&'a JsInitializerClause>,
}

impl<'a> FormatInitializerClause<'a> {
    pub fn new(initializer: Option<&'a JsInitializerClause>) -> Self {
        Self { initializer }
    }
}

impl Format<JsFormatContext> for FormatInitializerClause<'_> {
    fn fmt(&self, f: &mut JsFormatter) -> FormatResult<()> {
        if let Some(initializer) = self.initializer {
            write!(f, [space(), initializer.format()])
        } else {
            Ok(())
        }
    }
}

pub(crate) struct FormatInterpreterToken<'a> {
    token: Option<&'a JsSyntaxToken>,
}

impl<'a> FormatInterpreterToken<'a> {
    pub fn new(interpreter_token: Option<&'a JsSyntaxToken>) -> Self {
        Self {
            token: interpreter_token,
        }
    }
}

impl Format<JsFormatContext> for FormatInterpreterToken<'_> {
    fn fmt(&self, f: &mut JsFormatter) -> FormatResult<()> {
        if let Some(interpreter) = self.token {
            // Trim trailing spaces of the interpreter
            let interpreter_text = interpreter.text_trimmed();
            let trimmed_interpreter_text = interpreter_text.trim_end();
            let diff = (interpreter_text.len() - trimmed_interpreter_text.len()) as u32;
            let trimmed_range = interpreter
                .text_trimmed_range()
                .sub_end(TextSize::from(diff));

            // We replace the interpreter token by its trimmed version
            write!(
                f,
                [format_replaced(
                    interpreter,
                    &located_token_text(interpreter, trimmed_range)
                )]
            )?;

            match interpreter
                .next_token()
                .map_or(0, |next_token| get_lines_before_token(&next_token))
            {
                0 | 1 => write!(f, [hard_line_break()]),
                _ => write!(f, [empty_line()]),
            }
        } else {
            Ok(())
        }
    }
}

/// A statement in a list, with the empty line before it that Prettier keeps. That's an empty line
/// right after the previous statement that isn't empty, including one in front of its `;` unless
/// comments there stay with it: `a\n\n;b` formats as `a;\n\nb;`.
pub(crate) struct StatementLinesBefore<'a> {
    statement: &'a JsSyntaxNode,
    comments: &'a JsComments,
}

impl<'a> StatementLinesBefore<'a> {
    pub(crate) fn new(statement: &'a JsSyntaxNode, comments: &'a JsComments) -> Self {
        Self {
            statement,
            comments,
        }
    }

    /// Returns the line breaks from the end of `previous`'s line to the next content, skipping
    /// the empty statements between `previous` and this statement.
    fn lines_after(&self, previous: &JsSyntaxNode) -> usize {
        let (Some(mut token), Some(first_token)) =
            (previous.last_token(), self.statement.first_token())
        else {
            return 0;
        };

        let mut lines = 0;
        while token != first_token {
            let Some(next) = token.next_token() else {
                break;
            };
            token = next;
            for piece in token.leading_trivia().pieces() {
                if piece.is_newline() {
                    lines += 1;
                    if lines == 2 {
                        return lines;
                    }
                } else if lines > 0 && !piece.is_whitespace() {
                    return lines;
                }
            }
            if lines > 0 {
                return lines;
            }
        }
        lines
    }
}

impl LinesBefore for StatementLinesBefore<'_> {
    fn lines_before(&self) -> usize {
        let lines_before = get_lines_before(self.statement);
        let Some(previous) = self.statement.prev_sibling() else {
            return lines_before;
        };

        if previous.kind() == JsSyntaxKind::JS_EMPTY_STATEMENT {
            return match previous
                .siblings(Direction::Prev)
                .find(|sibling| sibling.kind() != JsSyntaxKind::JS_EMPTY_STATEMENT)
            {
                Some(statement) => self.lines_after(&statement),
                None => lines_before,
            };
        }

        let Some(semicolon) = previous
            .last_token()
            .filter(|token| token.kind() == JsSyntaxKind::SEMICOLON)
        else {
            return lines_before;
        };

        let semicolon_trivia = semicolon.leading_trivia().text_range();
        let comments_lead_statement = self
            .comments
            .leading_comments(self.statement)
            .first()
            .is_some_and(|comment| semicolon_trivia.contains_range(comment.piece().text_range()));
        if semicolon.has_leading_comments() && !comments_lead_statement {
            return lines_before;
        }

        lines_before.max(get_lines_before_token(&semicolon))
    }
}

/// Formats the body of a statement where it can either be a single statement, an empty statement,
/// or a block statement.
pub(crate) struct FormatStatementBody<'a> {
    body: &'a AnyJsStatement,
    force_space: bool,
}

impl<'a> FormatStatementBody<'a> {
    pub fn new(body: &'a AnyJsStatement) -> Self {
        Self {
            body,
            force_space: false,
        }
    }

    /// Prevents that the consequent is formatted on its own line and indented by one level and
    /// instead gets separated by a space.
    pub fn with_forced_space(mut self, forced: bool) -> Self {
        self.force_space = forced;
        self
    }
}

impl Format<JsFormatContext> for FormatStatementBody<'_> {
    fn fmt(&self, f: &mut Formatter<JsFormatContext>) -> FormatResult<()> {
        use AnyJsStatement::*;

        if let JsEmptyStatement(empty) = &self.body {
            // A suppressed body prints its comments without the separator before them, and keeps
            // an own-line comment on its own line.
            let comments = f.comments();
            if comments.is_suppressed(empty.syntax()) {
                let starts_line = comments
                    .leading_comments(empty.syntax())
                    .first()
                    .is_some_and(|comment| comment.lines_before() > 0);
                if starts_line {
                    write!(f, [hard_line_break()])?;
                } else {
                    write!(f, [space()])?;
                }
            }
            return write!(f, [empty.format()]);
        }

        let is_block = matches!(&self.body, JsBlockStatement(_));

        // A leading comment that starts its line or spans several lines puts the body on the
        // next line.
        let starts_on_next_line = f
            .comments()
            .leading_comments(self.body.syntax())
            .first()
            .is_some_and(|comment| comment.lines_before() > 0 || comment.kind().is_block());
        if starts_on_next_line {
            if is_block {
                write!(f, [hard_line_break(), self.body.format()])
            } else {
                write!(
                    f,
                    [indent(&format_args![hard_line_break(), self.body.format()])]
                )
            }
        } else if is_block || self.force_space {
            write!(f, [space(), self.body.format()])
        } else {
            write!(
                f,
                [indent(&format_args![
                    soft_line_break_or_space(),
                    self.body.format()
                ])]
            )
        }
    }
}

/// Formats the condition of an `if`, `while`, or `do...while` statement, or the object of a `with`
/// statement, between its parentheses. A logical expression negated by `!` or `!!` hugs the
/// parentheses instead of moving to its own line when it breaks:
///
/// ```javascript
/// if (!(
///   a ||
///   b
/// ));
/// ```
pub(crate) struct FormatStatementCondition<'a> {
    condition: &'a AnyJsExpression,
}

impl<'a> FormatStatementCondition<'a> {
    pub(crate) fn new(condition: &'a AnyJsExpression) -> Self {
        Self { condition }
    }
}

impl Format<JsFormatContext> for FormatStatementCondition<'_> {
    fn fmt(&self, f: &mut Formatter<JsFormatContext>) -> FormatResult<()> {
        let should_insert_space = f.options().delimiter_spacing().value();
        if is_negated_logical_expression(self.condition, f.comments()) {
            write!(
                f,
                [
                    maybe_space(should_insert_space),
                    self.condition.format(),
                    maybe_space(should_insert_space)
                ]
            )
        } else {
            write!(
                f,
                [group(&soft_block_indent_with_maybe_space(
                    &self.condition.format(),
                    should_insert_space
                ))]
            )
        }
    }
}

/// Returns `true` for `!(a || b)` and `!!(a || b)` without comments around the negation.
fn is_negated_logical_expression(expression: &AnyJsExpression, comments: &JsComments) -> bool {
    let Some(negation) = as_logical_not(expression.clone()).filter(|negation| {
        !comments.has_comments(negation.syntax()) && !comments.has_comments(expression.syntax())
    }) else {
        return false;
    };
    let Ok(argument) = negation.argument() else {
        return false;
    };
    let argument = match as_logical_not(argument.clone()) {
        Some(inner) => inner.argument(),
        None => Ok(argument),
    };
    matches!(
        argument.map(AnyJsExpression::omit_parentheses),
        Ok(AnyJsExpression::JsLogicalExpression(_))
    )
}

/// Returns `expression` without its parentheses if it is a `!` expression.
fn as_logical_not(expression: AnyJsExpression) -> Option<JsUnaryExpression> {
    match expression.omit_parentheses() {
        AnyJsExpression::JsUnaryExpression(unary)
            if unary.operator() == Ok(JsUnaryOperator::LogicalNot) =>
        {
            Some(unary)
        }
        _ => None,
    }
}

/// This function consumes a list of modifiers and applies a predictable sorting.
pub(crate) fn sort_modifiers_by_precedence<List, Node>(list: &List) -> Vec<Node>
where
    Node: AstNode<Language = JsLanguage>,
    List: AstNodeList<Language = JsLanguage, Node = Node>,
    Modifier: for<'a> From<&'a Node>,
{
    let mut nodes_and_modifiers = list.iter().collect::<Vec<Node>>();

    nodes_and_modifiers.sort_unstable_by_key(|node| Modifier::from(node));

    nodes_and_modifiers
}

pub(crate) type FormatStatementSemicolon<'a> = FormatOptionalSemicolon<'a>;

/// Formats a semicolon in a position where it is optional (not needed to maintain syntactical correctness).
///
/// * Inserts a new semicolon if it is absent and [JsFormatOptions::semicolons] is [Semicolons::Always].
/// * Removes the semicolon if it is present and [JsFormatOptions::semicolons] is [Semicolons::AsNeeded].
pub(crate) struct FormatOptionalSemicolon<'a> {
    semicolon: Option<&'a JsSyntaxToken>,
}

impl<'a> FormatOptionalSemicolon<'a> {
    pub(crate) fn new(semicolon: Option<&'a JsSyntaxToken>) -> Self {
        Self { semicolon }
    }
}

impl Format<JsFormatContext> for FormatOptionalSemicolon<'_> {
    fn fmt(&self, f: &mut Formatter<JsFormatContext>) -> FormatResult<()> {
        match f.options().semicolons() {
            Semicolons::Always => FormatSemicolon::new(self.semicolon).fmt(f),
            Semicolons::AsNeeded => match self.semicolon {
                None => Ok(()),
                Some(semicolon) => format_removed(semicolon).fmt(f),
            },
        }
    }
}

/// Format some code followed by an optional semicolon.
/// Performs semicolon insertion if it is missing in the input source, the [semicolons option](crate::JsFormatOptions::semicolons) is [Semicolons::Always], and the
/// preceding element isn't an bogus node
pub(crate) struct FormatSemicolon<'a> {
    semicolon: Option<&'a JsSyntaxToken>,
}

impl<'a> FormatSemicolon<'a> {
    pub fn new(semicolon: Option<&'a JsSyntaxToken>) -> Self {
        Self { semicolon }
    }
}

impl Format<JsFormatContext> for FormatSemicolon<'_> {
    fn fmt(&self, f: &mut JsFormatter) -> FormatResult<()> {
        match self.semicolon {
            Some(semicolon) => semicolon.format().fmt(f),
            None => {
                let is_after_bogus =
                    f.elements()
                        .start_tag(TagKind::Verbatim)
                        .is_some_and(|signal| match signal {
                            Tag::StartVerbatim(kind) => kind.is_bogus(),
                            _ => unreachable!(),
                        });

                if !is_after_bogus {
                    write!(f, [token(";")])?;
                }

                Ok(())
            }
        }
    }
}

/// A call like expression is one of:
///
/// - [JsNewExpression]
/// - [JsImportCallExpression]
/// - [JsCallExpression]
pub(crate) fn is_call_like_expression(expression: &AnyJsExpression) -> bool {
    matches!(
        expression,
        AnyJsExpression::JsNewExpression(_)
            | AnyJsExpression::JsImportCallExpression(_)
            | AnyJsExpression::JsCallExpression(_)
    )
}

/// Returns the expression inside any non-null assertions and parentheses, as `a()` in `(a())!`.
///
/// Unlike [AnyJsExpression::omit_type_wrappers], it keeps `as` and `satisfies` expressions,
/// which call and member layouts don't look through.
pub(crate) fn omit_non_null_and_parentheses(
    mut expression: AnyJsExpression,
) -> SyntaxResult<AnyJsExpression> {
    loop {
        expression = match expression {
            AnyJsExpression::TsNonNullAssertionExpression(non_null) => non_null.expression()?,
            AnyJsExpression::JsParenthesizedExpression(parenthesized) => {
                parenthesized.expression()?
            }
            expression => return Ok(expression),
        };
    }
}

/// This function is in charge to format the call arguments.
pub(crate) fn write_arguments_multi_line<S: Format<JsFormatContext>, I>(
    separated: I,
    f: &mut JsFormatter,
) -> FormatResult<()>
where
    I: Iterator<Item = S>,
{
    let mut iterator = separated.peekable();
    let mut join_with = f.join_with(soft_line_break_or_space());

    while let Some(element) = iterator.next() {
        let last = iterator.peek().is_none();

        if last {
            join_with.entry(&format_args![&element, FormatTrailingCommas::All]);
        } else {
            join_with.entry(&element);
        }
    }

    join_with.finish()
}
