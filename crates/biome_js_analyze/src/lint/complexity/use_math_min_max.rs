use crate::{JsRuleAction, services::semantic::Semantic, utils::is_node_equal};
use biome_analyze::{
    FixKind, Rule, RuleDiagnostic, RuleSource, context::RuleContext, declare_lint_rule,
};
use biome_console::markup;
use biome_diagnostics::Severity;
use biome_js_factory::{make, syntax::T};
use biome_js_semantic::SemanticModel;
use biome_js_syntax::{
    AnyJsArrayElement, AnyJsBinding, AnyJsBindingPattern, AnyJsCallArgument, AnyJsExpression,
    AnyJsFunction, AnyJsMemberExpression, AnyTsType, JsArrayExpression, JsAssignmentExpression,
    JsBigintLiteralExpression, JsBinaryOperator, JsCallArgumentList, JsCallArguments,
    JsCallExpression, JsConditionalExpression, JsFormalParameter, JsIdentifierExpression,
    JsImportCallExpression, JsInitializerClause, JsLanguage, JsNewExpression, JsParameterList,
    JsParameters, JsPostUpdateExpression, JsPreUpdateExpression, JsReferenceIdentifier,
    JsSyntaxNode, JsSyntaxToken, JsUnaryExpression, JsUnaryOperator, JsVariableDeclarator,
    WalkEvent, binding_ext::AnyJsBindingDeclaration,
};
use biome_rowan::{
    AstNode, AstSeparatedList, BatchMutationExt, Direction, SyntaxKindSet, SyntaxTriviaPiece,
    TriviaPieceKind,
};
use biome_rule_options::use_math_min_max::UseMathMinMaxOptions;

declare_lint_rule! {
    /// Prefer `Math.min()` and `Math.max()` over ternaries for simple comparisons.
    ///
    /// Replacing ternary comparisons like `a > b ? b : a` with `Math.min(a, b)` makes the intent clearer and keeps equivalent min/max comparisons consistent across a codebase.
    ///
    /// This rule only targets straightforward min/max ternaries and ignores operands that are obviously not numeric, such as `bigint` and `Date` values.
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```js,expect_diagnostic
    /// height > 50 ? 50 : height;
    /// ```
    ///
    /// ```js,expect_diagnostic
    /// height < 50 ? 50 : height;
    /// ```
    ///
    /// ### Valid
    ///
    /// ```js
    /// Math.min(height, 50);
    /// ```
    ///
    /// ```js
    /// Math.max(height, 50);
    /// ```
    ///
    /// ```js
    /// foo ? foo : bar;
    /// ```
    ///
    pub UseMathMinMax {
        version: "2.4.14",
        name: "useMathMinMax",
        language: "js",
        sources: &[RuleSource::EslintUnicorn("prefer-math-min-max").same()],
        recommended: true,
        severity: Severity::Warning,
        fix_kind: FixKind::Unsafe,
    }
}

impl Rule for UseMathMinMax {
    type Query = Semantic<JsConditionalExpression>;
    type State = UseMathMinMaxState;
    type Signals = Option<Self::State>;
    type Options = UseMathMinMaxOptions;

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        let conditional = ctx.query();
        let model = ctx.model();
        let comparison = extract_comparison(conditional)?;

        if !is_supported_comparison(model, conditional, &comparison) {
            return None;
        }

        let left_repeatability = operand_repeatability(&comparison.left)?;
        let right_repeatability = operand_repeatability(&comparison.right)?;

        if matches!(
            (left_repeatability, right_repeatability),
            (OperandRepeatability::DefinitelyNonIdempotent, _)
                | (_, OperandRepeatability::DefinitelyNonIdempotent)
        ) {
            return None;
        }

        Some(UseMathMinMaxState {
            preferred_method: classify_method(&comparison, conditional)?,
            can_fix: !matches!(
                (left_repeatability, right_repeatability),
                (OperandRepeatability::MaybeNonIdempotent, _)
                    | (_, OperandRepeatability::MaybeNonIdempotent)
            ),
        })
    }

    fn diagnostic(ctx: &RuleContext<Self>, state: &Self::State) -> Option<RuleDiagnostic> {
        let operation = match state.preferred_method {
            PreferredMathMethod::Min => "smaller",
            PreferredMathMethod::Max => "larger",
        };

        let diagnostic = RuleDiagnostic::new(
            rule_category!(),
            ctx.query().range(),
            markup! {
                "This ternary is selecting the "<Emphasis>{operation}</Emphasis>" of the same two operands, which can be simplified."
            },
        ).note(markup! {
            "Dedicated min/max functions like "<Emphasis>"Math."{state.preferred_method.as_str()}"()"</Emphasis>" are clearer and more concise for this purpose."
        });

        Some(if state.can_fix {
            diagnostic
        } else {
            diagnostic
                .note(markup! {
                    "Consider using "<Emphasis>"Math."{state.preferred_method.as_str()}"()"</Emphasis>" instead."
                })
                .note(markup! {
                    "Biome could not provide a fix because it can't guarantee that both arguments don't have side effects."
                })
        })
    }

    fn action(ctx: &RuleContext<Self>, state: &Self::State) -> Option<JsRuleAction> {
        if !state.can_fix {
            return None;
        }

        let conditional = ctx.query();
        let model = ctx.model();
        let comparison = extract_comparison(conditional)?;

        let callee = AnyJsExpression::JsStaticMemberExpression(make::js_static_member_expression(
            make::js_identifier_expression(make::js_reference_identifier(make::ident("Math")))
                .into(),
            make::token(T![.]),
            make::js_name(make::ident(state.preferred_method.as_str())).into(),
        ));

        let args = {
            let flattened_args = build_flattened_conditional_arguments(
                conditional,
                &comparison,
                state.preferred_method,
                model,
            )?;
            let separators = (1..flattened_args.len())
                .map(|_| make::token_decorated_with_space(T![,]))
                .collect::<Vec<_>>();

            make::js_call_arguments(
                make::token(T!['(']),
                make::js_call_argument_list(flattened_args, separators),
                make::token(T![')']),
            )
        };
        let replacement =
            AnyJsExpression::JsCallExpression(make::js_call_expression(callee, args).build());
        let replacement = replacement
            .prepend_trivia_pieces(conditional.syntax().first_leading_trivia()?.pieces())?
            .append_trivia_pieces(conditional.syntax().last_trailing_trivia()?.pieces())?;

        let mut mutation = ctx.root().begin();
        mutation.replace_node_discard_trivia(
            AnyJsExpression::JsConditionalExpression(conditional.clone()),
            replacement,
        );

        Some(JsRuleAction::new(
            ctx.metadata().action_category(ctx.category(), ctx.group()),
            ctx.metadata().applicability(),
            markup! {
                "Use "<Emphasis>"Math."{state.preferred_method.as_str()}"()"</Emphasis>" instead."
            }
            .to_owned(),
            mutation,
        ))
    }
}

#[derive(Debug, Clone, Copy)]
pub struct UseMathMinMaxState {
    preferred_method: PreferredMathMethod,
    can_fix: bool,
}

fn is_supported_comparison(
    model: &SemanticModel,
    conditional: &JsConditionalExpression,
    comparison: &ComparisonOperands,
) -> bool {
    !(has_unsupported_operand(model, &comparison.left)
        || has_unsupported_operand(model, &comparison.right)
        || has_unsupported_identifier_operand(model, &comparison.left).unwrap_or(false)
        || has_unsupported_identifier_operand(model, &comparison.right).unwrap_or(false)
        || has_non_numeric_reduce_parameter(&comparison.left, model).unwrap_or(false)
        || has_non_numeric_reduce_parameter(&comparison.right, model).unwrap_or(false)
        || has_shadowed_math(model, conditional))
}

fn build_flattened_conditional_arguments(
    conditional: &JsConditionalExpression,
    comparison: &ComparisonOperands,
    preferred_method: PreferredMathMethod,
    model: &SemanticModel,
) -> Option<Vec<AnyJsCallArgument>> {
    let test = conditional.test().ok()?.omit_parentheses();
    let binary = test.as_js_binary_expression()?;
    let consequent = conditional.consequent().ok()?;
    let alternate = conditional.alternate().ok()?;
    let operator_token = binary.operator_token().ok()?;
    let question_mark_token = conditional.question_mark_token().ok()?;
    let colon_token = conditional.colon_token().ok()?;

    let mut flattened_args = flatten_conditional_operand(
        conditional,
        &comparison.left,
        matching_branch_expression(&comparison.left, &consequent, &alternate)?,
        None,
        matching_branch_separator_token(
            &comparison.left,
            &consequent,
            &alternate,
            &question_mark_token,
            &colon_token,
        )?,
        preferred_method,
        model,
    )?;
    flattened_args.extend(flatten_conditional_operand(
        conditional,
        &comparison.right,
        matching_branch_expression(&comparison.right, &consequent, &alternate)?,
        Some(&operator_token),
        matching_branch_separator_token(
            &comparison.right,
            &consequent,
            &alternate,
            &question_mark_token,
            &colon_token,
        )?,
        preferred_method,
        model,
    )?);

    Some(flattened_args)
}

fn has_shadowed_math(model: &SemanticModel, conditional: &JsConditionalExpression) -> bool {
    model.scope(conditional.syntax()).ancestors().any(|scope| {
        scope
            .get_binding("Math")
            .is_some_and(|binding| binding.tree().declaration().is_some())
    })
}

fn matching_branch_expression<'a>(
    operand: &AnyJsExpression,
    consequent: &'a AnyJsExpression,
    alternate: &'a AnyJsExpression,
) -> Option<&'a AnyJsExpression> {
    let operand = unwrap_expression(operand.clone())?;
    let consequent_unwrapped = unwrap_expression(consequent.clone())?;
    let alternate_unwrapped = unwrap_expression(alternate.clone())?;

    if is_node_equal(operand.syntax(), consequent_unwrapped.syntax()) {
        Some(consequent)
    } else if is_node_equal(operand.syntax(), alternate_unwrapped.syntax()) {
        Some(alternate)
    } else {
        None
    }
}

fn attach_outer_comments(
    mut args: Vec<AnyJsCallArgument>,
    leading_comments: Vec<SyntaxTriviaPiece<JsLanguage>>,
    trailing_comments: Vec<SyntaxTriviaPiece<JsLanguage>>,
) -> Option<Vec<AnyJsCallArgument>> {
    if !leading_comments.is_empty() {
        let first = args.first_mut()?;
        *first = AnyJsCallArgument::AnyJsExpression(
            first
                .as_any_js_expression()?
                .clone()
                .prepend_trivia_pieces(leading_comments)?,
        );
    }
    if !trailing_comments.is_empty() {
        let last = args.last_mut()?;
        *last = AnyJsCallArgument::AnyJsExpression(
            last.as_any_js_expression()?
                .clone()
                .append_trivia_pieces(trailing_comments)?,
        );
    }
    Some(args)
}

/// Builds call arguments for a ternary operand and its matching branch expression, recursively
/// flattening same-method `Math.min`/`Math.max` calls and matching nested ternaries while carrying
/// over comment trivia from both occurrences.
fn flatten_conditional_operand(
    conditional: &JsConditionalExpression,
    condition_expression: &AnyJsExpression,
    branch_expression: &AnyJsExpression,
    condition_separator: Option<&JsSyntaxToken>,
    branch_separator: Option<&JsSyntaxToken>,
    preferred_method: PreferredMathMethod,
    model: &SemanticModel,
) -> Option<Vec<AnyJsCallArgument>> {
    let leading_comments = separator_comment_pieces(condition_separator)
        .into_iter()
        .chain(comment_pieces(
            conditional,
            condition_expression,
            CommentPosition::Leading,
        ))
        .chain(separator_comment_pieces(branch_separator))
        .chain(comment_pieces(
            conditional,
            branch_expression,
            CommentPosition::Leading,
        ))
        .collect::<Vec<_>>();
    let trailing_comments =
        comment_pieces(conditional, condition_expression, CommentPosition::Trailing)
            .into_iter()
            .chain(comment_pieces(
                conditional,
                branch_expression,
                CommentPosition::Trailing,
            ))
            .collect::<Vec<_>>();

    let branch_interior = interior_comment_texts(branch_expression);
    let source_expression = if branch_interior.is_empty() {
        condition_expression
    } else {
        let condition_interior = interior_comment_texts(condition_expression);
        if condition_interior == branch_interior {
            condition_expression
        } else if condition_interior.is_empty()
            && is_node_equal(condition_expression.syntax(), branch_expression.syntax())
        {
            branch_expression
        } else {
            return None;
        }
    };

    let args = match try_flatten_live_expression(source_expression, preferred_method, model) {
        Some(flattened) => flattened,
        None => vec![AnyJsCallArgument::AnyJsExpression(clean_argument(
            source_expression,
        )?)],
    };

    attach_outer_comments(args, leading_comments, trailing_comments)
}

fn interior_comment_texts(expression: &AnyJsExpression) -> Vec<String> {
    let first_token = expression.syntax().first_token();
    let last_token = expression.syntax().last_token();
    let mut comments = Vec::new();
    for token in expression.syntax().descendants_tokens(Direction::Next) {
        if first_token.as_ref() != Some(&token) {
            for piece in token.leading_trivia().pieces() {
                if piece.is_comments() {
                    comments.push(piece.text().to_string());
                }
            }
        }
        if last_token.as_ref() != Some(&token) {
            for piece in token.trailing_trivia().pieces() {
                if piece.is_comments() {
                    comments.push(piece.text().to_string());
                }
            }
        }
    }
    comments
}

fn matching_branch_separator_token<'a>(
    operand: &AnyJsExpression,
    consequent: &'a AnyJsExpression,
    alternate: &'a AnyJsExpression,
    question_mark_token: &'a JsSyntaxToken,
    colon_token: &'a JsSyntaxToken,
) -> Option<Option<&'a JsSyntaxToken>> {
    let operand = unwrap_expression(operand.clone())?;
    let consequent_unwrapped = unwrap_expression(consequent.clone())?;
    let alternate_unwrapped = unwrap_expression(alternate.clone())?;

    if is_node_equal(operand.syntax(), consequent_unwrapped.syntax()) {
        Some(Some(question_mark_token))
    } else if is_node_equal(operand.syntax(), alternate_unwrapped.syntax()) {
        Some(Some(colon_token))
    } else {
        None
    }
}

#[derive(Clone, Copy)]
enum CommentPosition {
    Leading,
    Trailing,
}

fn collect_comments_with_line_breaks(
    pieces: impl Iterator<Item = SyntaxTriviaPiece<JsLanguage>>,
) -> Vec<SyntaxTriviaPiece<JsLanguage>> {
    let mut result = Vec::new();
    let mut iter = pieces.peekable();
    while let Some(piece) = iter.next() {
        if piece.is_comments() {
            let needs_newline = piece.text().starts_with("//");
            result.push(piece);
            if needs_newline {
                if let Some(next) = iter.peek()
                    && next.is_newline()
                    && let Some(newline) = iter.next()
                {
                    result.push(newline);
                } else if let Some(newline) = make::token(T![;])
                    .with_trailing_trivia([(TriviaPieceKind::Newline, "\n")])
                    .trailing_trivia()
                    .pieces()
                    .next()
                {
                    result.push(newline);
                }
            }
        }
    }
    result
}

fn comment_pieces(
    conditional: &JsConditionalExpression,
    expression: &AnyJsExpression,
    position: CommentPosition,
) -> Vec<SyntaxTriviaPiece<biome_js_syntax::JsLanguage>> {
    let token = match position {
        CommentPosition::Leading => expression.syntax().first_token(),
        CommentPosition::Trailing => expression.syntax().last_token(),
    };

    let is_outer_edge = token.as_ref().is_some_and(|token| match position {
        CommentPosition::Leading => conditional
            .syntax()
            .first_token()
            .is_some_and(|first| first == *token),
        CommentPosition::Trailing => conditional
            .syntax()
            .last_token()
            .is_some_and(|last| last == *token),
    });

    if is_outer_edge {
        return Vec::new();
    }

    let Some(token) = token else {
        return Vec::new();
    };
    match position {
        CommentPosition::Leading => {
            collect_comments_with_line_breaks(token.leading_trivia().pieces())
        }
        CommentPosition::Trailing => {
            collect_comments_with_line_breaks(token.trailing_trivia().pieces())
        }
    }
}

fn separator_comment_pieces(
    token: Option<&JsSyntaxToken>,
) -> Vec<SyntaxTriviaPiece<biome_js_syntax::JsLanguage>> {
    let Some(token) = token else {
        return Vec::new();
    };
    collect_comments_with_line_breaks(token.trailing_trivia().pieces())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreferredMathMethod {
    Min,
    Max,
}

impl PreferredMathMethod {
    /// Returns the `Math` method name used in diagnostics and fixes.
    fn as_str(self) -> &'static str {
        match self {
            Self::Min => "min",
            Self::Max => "max",
        }
    }
}

struct ComparisonOperands {
    operator: JsBinaryOperator,
    left: AnyJsExpression,
    right: AnyJsExpression,
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
enum OperandRepeatability {
    /// The operand is a simple expression that can be safely repeated in the fix.
    Idempotent,
    /// The operand may have side effects or be expensive to compute, but we can't be sure. The fix is still correct, but we choose not to apply it automatically.
    ///
    /// It's important to note that we do not consider static member accesses (e.g. `obj.prop`) to be in this category, even though they could potentially have side effects via getters. This is because such patterns are common and often still worth fixing, and we don't want to rely on heuristics that attempt to detect getters.
    MaybeNonIdempotent,
    /// The operand has clear side effects, so applying the fix would change the behavior of the code. We don't want to apply the fix in this case.
    DefinitelyNonIdempotent,
}

/// Extracts the comparison expression, if its present.
///
/// ```js
/// const foo = a > b ? a : b
/// //          ^^^^^ this part
/// ```
fn extract_comparison(conditional: &JsConditionalExpression) -> Option<ComparisonOperands> {
    let test = conditional.test().ok()?.omit_parentheses();
    let binary = test.as_js_binary_expression()?;
    let operator = binary.operator().ok()?;

    if matches!(
        operator,
        JsBinaryOperator::GreaterThan
            | JsBinaryOperator::GreaterThanOrEqual
            | JsBinaryOperator::LessThan
            | JsBinaryOperator::LessThanOrEqual
    ) {
        Some(ComparisonOperands {
            operator,
            left: binary.left().ok()?,
            right: binary.right().ok()?,
        })
    } else {
        None
    }
}

/// Determine whether the given comparison is a min or max pattern, and which operand corresponds
/// to the selected branch of the ternary. The main business logic of this rule.
fn classify_method(
    comparison: &ComparisonOperands,
    conditional: &JsConditionalExpression,
) -> Option<PreferredMathMethod> {
    let consequent = unwrap_expression(conditional.consequent().ok()?)?;
    let alternate = unwrap_expression(conditional.alternate().ok()?)?;
    let left = unwrap_expression(comparison.left.clone())?;
    let right = unwrap_expression(comparison.right.clone())?;

    // Upstream compares the unwrapped operands textually so that `a as number` can still match
    // `a` in the selected branch while non-number assertions remain excluded.
    let left_matches_consequent = is_node_equal(left.syntax(), consequent.syntax());
    let left_matches_alternate = is_node_equal(left.syntax(), alternate.syntax());
    let right_matches_consequent = is_node_equal(right.syntax(), consequent.syntax());
    let right_matches_alternate = is_node_equal(right.syntax(), alternate.syntax());

    match comparison.operator {
        JsBinaryOperator::GreaterThan | JsBinaryOperator::GreaterThanOrEqual => {
            if left_matches_alternate && right_matches_consequent {
                Some(PreferredMathMethod::Min)
            } else if left_matches_consequent && right_matches_alternate {
                Some(PreferredMathMethod::Max)
            } else {
                None
            }
        }
        JsBinaryOperator::LessThan | JsBinaryOperator::LessThanOrEqual => {
            if left_matches_consequent && right_matches_alternate {
                Some(PreferredMathMethod::Min)
            } else if left_matches_alternate && right_matches_consequent {
                Some(PreferredMathMethod::Max)
            } else {
                None
            }
        }
        _ => None,
    }
}

fn operand_repeatability(expression: &AnyJsExpression) -> Option<OperandRepeatability> {
    let root = expression.syntax().clone();
    let mut has_potential_repeated_evaluation = false;

    for node in std::iter::once(root.clone()).chain(root.descendants()) {
        if JsAssignmentExpression::can_cast(node.kind())
            || JsPreUpdateExpression::can_cast(node.kind())
            || JsPostUpdateExpression::can_cast(node.kind())
        {
            return Some(OperandRepeatability::DefinitelyNonIdempotent);
        }

        if JsUnaryExpression::cast(node.clone())
            .is_some_and(|expression| expression.operator().ok() == Some(JsUnaryOperator::Delete))
        {
            return Some(OperandRepeatability::DefinitelyNonIdempotent);
        }

        if let Some(call) = JsCallExpression::cast(node.clone()) {
            if !is_repeatable_math_min_max_call(&call) {
                has_potential_repeated_evaluation = true;
            }
        } else if JsImportCallExpression::can_cast(node.kind())
            || JsNewExpression::can_cast(node.kind())
        {
            has_potential_repeated_evaluation = true;
        }
    }

    Some(if has_potential_repeated_evaluation {
        OperandRepeatability::MaybeNonIdempotent
    } else {
        OperandRepeatability::Idempotent
    })
}

/// Returns whether `call` is a non-optional `Math.min(...)` or `Math.max(...)` call without
/// spread arguments (which may consume a single-pass iterator on repeated evaluation).
///
/// Callers must have already verified that `Math` is not shadowed in the current scope.
fn is_repeatable_math_min_max_call(call: &JsCallExpression) -> bool {
    math_min_max_call_method(call).is_some()
        && call.arguments().ok().is_some_and(|arguments| {
            arguments
                .args()
                .iter()
                .all(|arg| matches!(arg, Ok(AnyJsCallArgument::AnyJsExpression(_))))
        })
}

/// Returns the method if `call` is a non-optional `Math.min(...)` or `Math.max(...)` call.
///
/// Callers must have already verified that `Math` is not shadowed in the current scope.
fn math_min_max_call_method(call: &JsCallExpression) -> Option<PreferredMathMethod> {
    if call.optional_chain_token().is_some() {
        return None;
    }
    let member = AnyJsMemberExpression::cast(call.callee().ok()?.omit_parentheses().into_syntax())?;
    if member.is_optional_chain() {
        return None;
    }
    let object = member
        .object()
        .ok()?
        .omit_parentheses()
        .as_js_identifier_expression()?
        .name()
        .ok()?;
    if object.name().ok()? != "Math" {
        return None;
    }
    match member.member_name()?.text() {
        "min" => Some(PreferredMathMethod::Min),
        "max" => Some(PreferredMathMethod::Max),
        _ => None,
    }
}

/// Recursively flattens `expression` (from the live semantic tree) when it is a non-optional
/// `Math.min`/`Math.max` call or a nested ternary matching `preferred_method` (without spreads or
/// inner wrapper comments).
fn flatten_live_expression(
    expression: &AnyJsExpression,
    preferred_method: PreferredMathMethod,
    model: &SemanticModel,
) -> Option<Vec<AnyJsCallArgument>> {
    let leading_comments =
        collect_comments_with_line_breaks(expression.syntax().first_leading_trivia()?.pieces());
    let trailing_comments =
        collect_comments_with_line_breaks(expression.syntax().last_trailing_trivia()?.pieces());
    let args = match try_flatten_live_expression(expression, preferred_method, model) {
        Some(flattened) => flattened,
        None => vec![AnyJsCallArgument::AnyJsExpression(clean_argument(
            expression,
        )?)],
    };
    attach_outer_comments(args, leading_comments, trailing_comments)
}

fn unwrap_parentheses_without_inner_comments(
    mut expression: AnyJsExpression,
    allow_outer_wrapper_comments: bool,
) -> Option<AnyJsExpression> {
    let mut is_outermost = allow_outer_wrapper_comments;
    while let AnyJsExpression::JsParenthesizedExpression(paren) = expression {
        let l_paren = paren.l_paren_token().ok()?;
        let r_paren = paren.r_paren_token().ok()?;
        if l_paren.has_trailing_comments()
            || r_paren.has_leading_comments()
            || (!is_outermost
                && (l_paren.has_leading_comments() || r_paren.has_trailing_comments()))
        {
            return None;
        }
        expression = paren.expression().ok()?;
        is_outermost = false;
    }
    Some(expression)
}

fn callee_has_inner_comments(callee: &AnyJsExpression, outer_expression: &AnyJsExpression) -> bool {
    let outer_first_token = outer_expression.syntax().first_token();
    callee
        .syntax()
        .descendants_tokens(Direction::Next)
        .any(|token| {
            token.has_trailing_comments()
                || (token.has_leading_comments() && outer_first_token.as_ref() != Some(&token))
        })
}

fn try_flatten_live_expression(
    expression: &AnyJsExpression,
    preferred_method: PreferredMathMethod,
    model: &SemanticModel,
) -> Option<Vec<AnyJsCallArgument>> {
    let current = unwrap_parentheses_without_inner_comments(expression.clone(), true)?;

    match &current {
        AnyJsExpression::JsCallExpression(call) => {
            if math_min_max_call_method(call) != Some(preferred_method) {
                return None;
            }
            let callee = call.callee().ok()?;
            let call_arguments = call.arguments().ok()?;
            let l_paren = call_arguments.l_paren_token().ok()?;
            let r_paren = call_arguments.r_paren_token().ok()?;

            // Avoid discarding comments attached to the inner call wrapper or its argument separators.
            if callee_has_inner_comments(&callee, expression)
                || l_paren.has_leading_comments()
                || l_paren.has_trailing_comments()
                || r_paren.has_leading_comments()
                || r_paren.has_trailing_comments()
                || call_arguments.args().separators().any(|separator| {
                    separator.is_ok_and(|token| {
                        token.has_leading_comments() || token.has_trailing_comments()
                    })
                })
            {
                return None;
            }

            let mut direct_args = Vec::new();
            for arg in call_arguments.args().iter() {
                let AnyJsCallArgument::AnyJsExpression(arg_expr) = arg.ok()? else {
                    return None;
                };
                direct_args.extend(flatten_live_expression(&arg_expr, preferred_method, model)?);
            }
            (!direct_args.is_empty()).then_some(direct_args)
        }
        AnyJsExpression::JsConditionalExpression(inner_cond) => {
            unwrap_parentheses_without_inner_comments(inner_cond.test().ok()?, false)?;
            let comparison = extract_comparison(inner_cond)?;
            if classify_method(&comparison, inner_cond) != Some(preferred_method)
                || !is_supported_comparison(model, inner_cond, &comparison)
                || operand_repeatability(&comparison.left)? != OperandRepeatability::Idempotent
                || operand_repeatability(&comparison.right)? != OperandRepeatability::Idempotent
            {
                return None;
            }

            build_flattened_conditional_arguments(inner_cond, &comparison, preferred_method, model)
        }
        _ => None,
    }
}

/// Removes trivia from an operand before inserting it into `Math.min()`/`Math.max()`.
///
/// This keeps the replacement call from inheriting leading or trailing comments/whitespace
/// that belong to the original ternary expression.
fn clean_argument(expression: &AnyJsExpression) -> Option<AnyJsExpression> {
    expression
        .clone()
        .trim_trivia()?
        .with_leading_trivia_pieces([])?
        .with_trailing_trivia_pieces([])
}

/// Detect whether the expression is obviously not compatible with `Math.min`/`Math.max`,
/// such as non-number literals, `bigint`, and `Date`.
fn has_unsupported_operand(model: &SemanticModel, expression: &AnyJsExpression) -> bool {
    unwrap_expression(expression.clone()).is_none_or(|expr| {
        is_non_number_literal(&expr) || is_bigint(model, &expr) || is_date_construction(&expr)
    })
}

fn has_non_numeric_reduce_parameter(
    expression: &AnyJsExpression,
    model: &SemanticModel,
) -> Option<bool> {
    let expression = unwrap_expression(expression.clone())?;
    let reference = expression.as_js_identifier_expression()?.name().ok()?;
    let binding = model.binding(&reference)?;
    if binding.all_writes().next().is_some() {
        return None;
    }
    let parameter = JsFormalParameter::cast(binding.syntax().parent()?)?;
    let parameter_list = parameter.parent::<JsParameterList>()?;
    let parameters = parameter_list.parent::<JsParameters>()?;
    let index = parameters
        .items()
        .iter()
        .position(|item| item.is_ok_and(|item| item.syntax() == parameter.syntax()))?;
    if index > 1 {
        return Some(false);
    }

    let function = parameters.parent::<AnyJsFunction>()?;
    let call = AnyJsExpression::cast_ref(function.syntax())?
        .outer_expression()?
        .parent::<JsCallArgumentList>()?
        .parent::<JsCallArguments>()?
        .parent::<JsCallExpression>()?;
    let mut arguments = call.arguments().ok()?.args().iter();
    let callback_argument = arguments.next()?.ok()?;
    let callback = callback_argument
        .as_any_js_expression()?
        .clone()
        .omit_type_wrappers()?;
    if callback.syntax() != function.syntax() {
        return None;
    }

    let member = reduce_member_expression(&call)?;
    let array = array_from_reduce_receiver(&member.object().ok()?, model)?;
    Some(match index {
        0 => match arguments.next() {
            None => array_has_known_non_numeric_element(&array, model),
            Some(Ok(initial)) => initial.as_any_js_expression().is_some_and(|initial| {
                has_non_numeric_reduction_value(initial, model).unwrap_or(false)
            }),
            Some(Err(_)) => false,
        },
        1 => array_has_known_non_numeric_element(&array, model),
        _ => false,
    })
}

fn array_from_reduce_receiver(
    receiver: &AnyJsExpression,
    model: &SemanticModel,
) -> Option<JsArrayExpression> {
    let receiver = receiver.clone().omit_type_wrappers()?;
    if let AnyJsExpression::JsArrayExpression(array) = receiver {
        return Some(array);
    }
    let AnyJsExpression::JsIdentifierExpression(identifier) = receiver else {
        return None;
    };
    let binding = model.binding(&identifier.name().ok()?)?;
    if binding.is_exported()
        || binding.all_writes().next().is_some()
        || !binding
            .all_reads()
            .all(|read| is_reduce_receiver_read(&read.syntax()).is_some())
    {
        return None;
    }

    let declaration = binding.tree().declaration()?;
    let declaration = declaration
        .parent_binding_pattern_declaration()
        .unwrap_or(declaration);
    let AnyJsBindingDeclaration::JsVariableDeclarator(declarator) = declaration else {
        return None;
    };
    if !matches!(
        declarator.id().ok()?,
        AnyJsBindingPattern::AnyJsBinding(AnyJsBinding::JsIdentifierBinding(_))
    ) || !declarator.declaration()?.is_const()
    {
        return None;
    }

    declarator
        .initializer()?
        .expression()
        .ok()?
        .omit_type_wrappers()?
        .as_js_array_expression()
        .cloned()
}

fn array_has_known_non_numeric_element(array: &JsArrayExpression, model: &SemanticModel) -> bool {
    array.elements().iter().any(|element| match element {
        Ok(AnyJsArrayElement::AnyJsExpression(expression)) => {
            has_non_numeric_reduction_value(&expression, model).unwrap_or(false)
        }
        _ => false,
    })
}

fn has_non_numeric_reduction_value(
    expression: &AnyJsExpression,
    model: &SemanticModel,
) -> Option<bool> {
    if has_unsupported_operand(model, expression) {
        return Some(true);
    }
    let expression = unwrap_expression(expression.clone())?;
    let reference = expression.as_js_identifier_expression()?.name().ok()?;
    let binding = model.binding(&reference)?;
    if binding.all_writes().next().is_some() {
        return None;
    }
    has_unsupported_identifier_operand(model, &expression)
}

fn reduce_member_expression(call: &JsCallExpression) -> Option<AnyJsMemberExpression> {
    let member =
        AnyJsMemberExpression::cast(call.callee().ok()?.omit_type_wrappers()?.into_syntax())?;
    matches!(member.member_name()?.text(), "reduce" | "reduceRight").then_some(member)
}

fn is_reduce_receiver_read(reference: &JsSyntaxNode) -> Option<()> {
    let identifier = JsIdentifierExpression::cast(reference.parent()?)?;
    let member = AnyJsExpression::cast_ref(identifier.syntax())?
        .outer_expression()?
        .parent::<AnyJsMemberExpression>()?;
    let call = AnyJsExpression::cast_ref(member.syntax())?
        .outer_expression()?
        .parent::<JsCallExpression>()?;
    let reduce_member = reduce_member_expression(&call)?;
    let object = reduce_member.object().ok()?.omit_type_wrappers()?;
    (member.syntax() == reduce_member.syntax() && object.syntax() == identifier.syntax())
        .then_some(())
}

/// Strip TS-only wrappers that do not change which value the ternary returns.
///
/// Returning `None` here lets the caller reject assertions like `as string`, where
/// the upstream rule intentionally avoids rewriting non-number comparisons.
fn unwrap_expression(expression: AnyJsExpression) -> Option<AnyJsExpression> {
    match expression.omit_parentheses() {
        AnyJsExpression::TsAsExpression(assertion) => {
            is_supported_numeric_annotation(&assertion.ty().ok()?)
                .then(|| unwrap_expression(assertion.expression().ok()?))?
        }
        AnyJsExpression::TsTypeAssertionExpression(assertion) => {
            is_supported_numeric_annotation(&assertion.ty().ok()?)
                .then(|| unwrap_expression(assertion.expression().ok()?))?
        }
        AnyJsExpression::TsNonNullAssertionExpression(assertion) => {
            unwrap_expression(assertion.expression().ok()?)
        }
        expression => Some(expression),
    }
}

/// Is the type annotation of a binding a supported numeric type? We want to allow `number` and `Number` annotations.
///
/// ```ts
/// let a: number = 5; // supported
/// let b: Number = 5; // supported
/// let c: string = "foo"; // not supported
/// ```
///
/// Ideally, we would use type information if its available, but right now we don't have a way to do that without forcing type information to be required for this rule.
/// Additionally, this is exactly what the upstream ESLint rule does, so at least we know it's a reasonable heuristic for avoiding common false positives.
fn is_supported_numeric_annotation(annotation: &AnyTsType) -> bool {
    annotation.as_ts_number_type().is_some()
        || annotation
            .as_ts_reference_type()
            .and_then(|reference| reference.name().ok())
            .is_some_and(|name| name.syntax().text_trimmed() == "Number")
}

/// Returns `true` if the expression contains a `bigint`, either directly or in the initializer of a
/// `const` variable it uses. Function bodies and call arguments are skipped, except `BigInt()`.
fn is_bigint(model: &SemanticModel, expression: &AnyJsExpression) -> bool {
    contains_bigint(expression.syntax(), Some(model))
}

/// Scans `node` for a `bigint` literal or `BigInt()` call. With a `model`, the initializers of the
/// `const` variables it uses are scanned too, without following their own variables.
fn contains_bigint(node: &JsSyntaxNode, model: Option<&SemanticModel>) -> bool {
    let mut preorder = node.preorder_of_kinds(BIGINT_SEARCH_KINDS);
    while let Some(event) = preorder.next() {
        let WalkEvent::Enter(node) = event else {
            continue;
        };
        if JsBigintLiteralExpression::can_cast(node.kind()) {
            return true;
        }
        if let Some(call) = JsCallExpression::cast_ref(&node) {
            if is_named_call(&call, "BigInt") || is_bigint_method_call(&call) {
                return true;
            }
        } else if let Some(reference) = JsReferenceIdentifier::cast_ref(&node) {
            if model
                .and_then(|model| const_initializer(model, &reference))
                .is_some_and(|initializer| contains_bigint(initializer.syntax(), None))
            {
                return true;
            }
        } else {
            preorder.skip_subtree();
        }
    }
    false
}

/// Returns the initializer of the `const` variable that `reference` refers to.
fn const_initializer(
    model: &SemanticModel,
    reference: &JsReferenceIdentifier,
) -> Option<AnyJsExpression> {
    let AnyJsBindingDeclaration::JsVariableDeclarator(declarator) =
        model.binding(reference)?.tree().declaration()?
    else {
        return None;
    };
    if !declarator.declaration()?.is_const() {
        return None;
    }
    declarator.initializer()?.expression().ok()
}

/// The nodes [`contains_bigint`] inspects: `bigint` literals, calls, variable references, and the
/// function bodies and call arguments it skips.
const BIGINT_SEARCH_KINDS: SyntaxKindSet<JsLanguage> = JsBigintLiteralExpression::KIND_SET
    .union(JsCallExpression::KIND_SET)
    .union(JsReferenceIdentifier::KIND_SET)
    .union(JsCallArguments::KIND_SET)
    .union(AnyJsFunction::KIND_SET);

/// Is it a `BigInt.asIntN()` or `BigInt.asUintN()` call?
fn is_bigint_method_call(call: &JsCallExpression) -> bool {
    call.callee()
        .ok()
        .and_then(|callee| AnyJsMemberExpression::cast(callee.omit_parentheses().into_syntax()))
        .is_some_and(|member| {
            member
                .member_name()
                .is_some_and(|name| matches!(name.text(), "asIntN" | "asUintN"))
                && member
                    .object()
                    .ok()
                    .and_then(|object| {
                        object
                            .omit_parentheses()
                            .as_js_identifier_expression()
                            .cloned()
                    })
                    .and_then(|identifier| identifier.name().ok())
                    .is_some_and(|name| name.name().is_ok_and(|name| name == "BigInt"))
        })
}

/// Checks whether an identifier operand is declared in a way that makes a `Math.min`/`Math.max`
/// replacement unsafe or misleading.
///
/// This mirrors the upstream rule's heuristic approach by inspecting binding syntax instead of
/// requiring full type information.
fn has_unsupported_identifier_operand(
    model: &SemanticModel,
    expression: &AnyJsExpression,
) -> Option<bool> {
    let unwrapped = unwrap_expression(expression.clone())?;
    let identifier = unwrapped.as_js_identifier_expression()?;
    let reference = identifier.name().ok()?;
    let binding = model.binding(&reference)?;
    let declaration = binding.tree().declaration()?;
    let pattern_default = match &declaration {
        AnyJsBindingDeclaration::JsArrayBindingPatternElement(element) => element.init(),
        AnyJsBindingDeclaration::JsObjectBindingPatternProperty(property) => property.init(),
        AnyJsBindingDeclaration::JsObjectBindingPatternShorthandProperty(property) => {
            property.init()
        }
        _ => None,
    };

    Some(
        match declaration
            .parent_binding_pattern_declaration()
            .unwrap_or(declaration)
        {
            AnyJsBindingDeclaration::JsFormalParameter(parameter) => {
                parameter_has_unsupported_metadata(model, &parameter)
                    || is_non_numeric_initializer(model, pattern_default)
            }
            AnyJsBindingDeclaration::JsVariableDeclarator(declarator) => {
                declarator_has_unsupported_metadata(model, &declarator)
            }
            _ => false,
        },
    )
}

/// Returns `true` when a parameter's annotation or default value suggests that it should not be
/// treated as a numeric operand.
fn parameter_has_unsupported_metadata(
    model: &SemanticModel,
    parameter: &JsFormalParameter,
) -> bool {
    parameter
        .type_annotation()
        .and_then(|annotation| annotation.ty().ok())
        .is_some_and(|annotation| !is_supported_numeric_annotation(&annotation))
        || is_non_numeric_initializer(model, parameter.initializer())
}

/// Returns `true` when a variable declarator's annotation or initializer suggests that it should
/// not be treated as a numeric operand.
fn declarator_has_unsupported_metadata(
    model: &SemanticModel,
    declarator: &JsVariableDeclarator,
) -> bool {
    declarator.variable_annotation().is_some_and(|annotation| {
        annotation
            .as_ts_type_annotation()
            .and_then(|annotation| annotation.ty().ok())
            .is_some_and(|annotation| !is_supported_numeric_annotation(&annotation))
    }) || is_non_numeric_initializer(model, declarator.initializer())
}

/// Returns `true` when an initializer or default value is clearly not a number.
fn is_non_numeric_initializer(
    model: &SemanticModel,
    initializer: Option<JsInitializerClause>,
) -> bool {
    initializer
        .and_then(|initializer| initializer.expression().ok())
        .is_some_and(|expression| {
            is_non_number_literal(&expression)
                || is_bigint(model, &expression)
                || is_date_construction(&expression)
        })
}

/// Detects literal initializers that are clearly not numbers.
///
/// ```js
/// const a = "text"; // true
/// const b = 10; // false
/// ```
fn is_non_number_literal(expression: &AnyJsExpression) -> bool {
    let expression = expression.clone().omit_parentheses();
    expression
        .as_any_js_literal_expression()
        .is_some_and(|literal| literal.as_js_number_literal_expression().is_none())
        || expression
            .as_js_template_expression()
            .is_some_and(|template| template.tag().is_none())
}

/// Is it a `new Date()`?
fn is_date_construction(expression: &AnyJsExpression) -> bool {
    expression
        .as_js_new_expression()
        .is_some_and(|new_expression| is_named_constructor(new_expression, "Date"))
}

/// Checks whether a call expression targets a specific bare identifier, such as `BigInt(...)`.
fn is_named_call(call: &JsCallExpression, name: &str) -> bool {
    call.callee()
        .ok()
        .map(|callee| callee.omit_parentheses())
        .and_then(|callee| callee.as_js_identifier_expression().cloned())
        .and_then(|identifier| identifier.name().ok())
        .and_then(|name_token| name_token.value_token().ok())
        .is_some_and(|token| token.text_trimmed() == name)
}

/// Checks whether a constructor expression targets a specific bare identifier, such as `new Date(...)`.
fn is_named_constructor(new_expression: &JsNewExpression, name: &str) -> bool {
    new_expression
        .callee()
        .ok()
        .map(|callee| callee.omit_parentheses())
        .and_then(|callee| callee.as_js_identifier_expression().cloned())
        .and_then(|identifier| identifier.name().ok())
        .and_then(|name_token| name_token.value_token().ok())
        .is_some_and(|token| token.text_trimmed() == name)
}

#[cfg(test)]
mod tests {
    use crate::{JsAnalyzerServices, analyze};
    use biome_analyze::{ActionFilter, AnalysisFilter, AnalyzerOptions, ControlFlow, RuleFilter};
    use biome_js_parser::{JsParserOptions, parse};
    use biome_languages::JsFileSource;

    fn apply_repeated_fixes(source: &str) -> (String, usize) {
        let mut current = source.to_string();
        let filter = RuleFilter::Rule("complexity", "useMathMinMax");
        let options = AnalyzerOptions::default();
        let mut passes = 0;

        loop {
            let parsed = parse(
                &current,
                JsFileSource::js_module(),
                JsParserOptions::default(),
            );
            let mut next_code = None;

            analyze(
                &parsed.tree(),
                AnalysisFilter {
                    enabled_rules: Some(std::slice::from_ref(&filter)),
                    ..AnalysisFilter::default()
                },
                &options,
                &[],
                JsAnalyzerServices::default(),
                |signal| {
                    if let Some(action) = signal.actions(ActionFilter::all()).next() {
                        next_code = Some(action.mutation.commit().to_string());
                        return ControlFlow::Break(());
                    }
                    ControlFlow::Continue(())
                },
            );

            match next_code {
                Some(updated) if updated != current && passes < 10 => {
                    current = updated;
                    passes += 1;
                }
                _ => return (current, passes),
            }
        }
    }

    #[test]
    fn repeated_fix_passes_flatten_matching_and_keep_mixed_nested() {
        let (matching, matching_passes) = apply_repeated_fixes(
            "(udprun < fbprun ? udprun : fbprun) < rlprun ? (udprun < fbprun ? udprun : fbprun) : rlprun;",
        );
        assert_eq!(matching_passes, 1);
        assert_eq!(matching, "Math.min(udprun , fbprun , rlprun);");

        let (mixed, mixed_passes) =
            apply_repeated_fixes("(a > b ? a : b) < c ? (a > b ? a : b) : c;");
        assert_eq!(mixed_passes, 2);
        assert_eq!(mixed, "Math.min((Math.max(a , b)) , c);");
    }
}
