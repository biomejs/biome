use biome_analyze::{
    Ast, FixKind, Rule, RuleDiagnostic, RuleSource, context::RuleContext, declare_lint_rule,
};
use biome_console::markup;
use biome_diagnostics::Severity;
use biome_js_factory::make;
#[expect(unused_imports)]
use biome_js_syntax::{
    AnyJsExpression, JsAssignmentExpression, JsBinaryExpression, JsCallArgumentList,
    JsCallArguments, JsCallExpression, JsConditionalExpression, JsLogicalExpression,
    JsNewExpression, JsParenthesizedExpression, JsSequenceExpression, JsSyntaxNode,
    JsUnaryExpression, JsUnaryOperator, OperatorPrecedence, T, is_in_boolean_context, is_negation,
};
use biome_rowan::{
    AstNode, AstSeparatedList, BatchMutationExt, TriviaPieceKind, declare_node_union,
};
use biome_rule_options::no_extra_boolean_cast::NoExtraBooleanCastOptions;

use crate::JsRuleAction;

pub enum ExtraBooleanCastType {
    /// !!x
    DoubleNegation,
    /// Boolean(x)
    BooleanCall,
}
declare_lint_rule! {
    /// Disallow unnecessary boolean casts
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```js,expect_diagnostic
    /// if (!Boolean(foo)) {
    /// }
    /// ```
    ///
    /// ```js,expect_diagnostic
    /// while (!!foo) {}
    /// ```
    ///
    /// ```js,expect_diagnostic
    /// let x = 1;
    /// do {
    /// 1 + 1;
    /// } while (Boolean(x));
    /// ```
    ///
    /// ```js,expect_diagnostic
    /// for (; !!foo; ) {}
    /// ```
    ///
    /// ```js,expect_diagnostic
    /// new Boolean(!!x);
    /// ```
    ///
    /// ### Valid
    /// ```js
    /// Boolean(!x);
    /// !x;
    /// !!x;
    /// ```
    pub NoExtraBooleanCast {
        version: "1.0.0",
        name: "noExtraBooleanCast",
        language: "js",
        sources: &[RuleSource::Eslint("no-extra-boolean-cast").same()],
        recommended: true,
        severity: Severity::Information,
        fix_kind: FixKind::Safe,
    }
}

/// Checks if the node is a `Boolean` Constructor Call
/// # Example
/// ```js
/// new Boolean(x);
/// ```
pub fn is_boolean_constructor_call(node: &JsSyntaxNode) -> Option<JsNewExpression> {
    let expr = JsCallArgumentList::cast_ref(node)?
        .parent::<JsCallArguments>()?
        .parent::<JsNewExpression>()?;

    expr.has_callee("Boolean").then_some(expr)
}

/// Check if the SyntaxNode is a `Boolean` Call Expression
/// ## Example
/// ```js
/// Boolean(x)
/// ```
fn is_boolean_call(node: &JsSyntaxNode) -> Option<bool> {
    let expr = JsCallExpression::cast_ref(node)?;
    Some(expr.has_callee("Boolean"))
}

declare_node_union! {
    pub AnyBooleanCastLike = JsUnaryExpression | JsCallExpression
}

impl AnyBooleanCastLike {
    pub(crate) fn as_any_js_expression(&self) -> AnyJsExpression {
        match self {
            Self::JsUnaryExpression(expr) => AnyJsExpression::JsUnaryExpression(expr.clone()),
            Self::JsCallExpression(expr) => AnyJsExpression::JsCallExpression(expr.clone()),
        }
    }
}

impl Rule for NoExtraBooleanCast {
    type Query = Ast<AnyBooleanCastLike>;
    type State = (AnyJsExpression, ExtraBooleanCastType);
    type Signals = Option<Self::State>;
    type Options = NoExtraBooleanCastOptions;

    fn run(ctx: &RuleContext<Self>) -> Option<Self::State> {
        let n = ctx.query();
        let parent = n.syntax().parent()?;

        // Check if parent `SyntaxNode` in any boolean `Type Coercion` context,
        // reference https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Global_Objects/Boolean
        let parent_node_in_boolean_cast_context = is_in_boolean_context(n.syntax())
            .unwrap_or(false)
            || is_boolean_constructor_call(&parent).is_some()
            || is_negation(&parent).is_some()
            || is_boolean_call(&parent).unwrap_or(false);
        // Convert `!!x` -> `x` if parent `SyntaxNode` in any boolean `Type Coercion` context
        if parent_node_in_boolean_cast_context {
            if let Some(result) = is_double_negation_ignore_parenthesis(n.syntax()) {
                return Some(result);
            };

            // Convert `Boolean(x)` -> `x` if parent `SyntaxNode` in any boolean `Type Coercion` context
            // Only if `Boolean` Call Expression have one `JsAnyExpression` argument
            if let Some(expr) = JsCallExpression::cast_ref(n.syntax()) {
                if expr.has_callee("Boolean") {
                    let arguments = expr.arguments().ok()?;
                    let len = arguments.args().len();
                    if len == 1 {
                        return arguments
                            .args()
                            .into_iter()
                            .next()?
                            .ok()
                            .map(|item| item.into_syntax())
                            .and_then(AnyJsExpression::cast)
                            .map(|expr| (expr, ExtraBooleanCastType::BooleanCall));
                    }
                }
                return None;
            }

            // Convert `new Boolean(x)` -> `x` if parent `SyntaxNode` in any boolean `Type Coercion` context
            // Only if `Boolean` Call Expression have one `JsAnyExpression` argument
            return JsNewExpression::cast_ref(n.syntax()).and_then(|expr| {
                if expr.has_callee("Boolean") {
                    let arguments = expr.arguments()?;
                    let len = arguments.args().len();
                    if len == 1 {
                        return arguments
                            .args()
                            .into_iter()
                            .next()?
                            .ok()
                            .map(|item| item.into_syntax())
                            .and_then(AnyJsExpression::cast)
                            .map(|expr| (expr, ExtraBooleanCastType::BooleanCall));
                    }
                }
                None
            });
        }
        None
    }

    fn diagnostic(ctx: &RuleContext<Self>, state: &Self::State) -> Option<RuleDiagnostic> {
        let node = ctx.query();
        let (_, extra_boolean_cast_type) = state;
        let (title, note) = match extra_boolean_cast_type {
            ExtraBooleanCastType::DoubleNegation => (
                "Avoid redundant double-negation.",
                "It is not necessary to use double-negation when a value will already be coerced to a boolean.",
            ),
            ExtraBooleanCastType::BooleanCall => (
                "Avoid redundant `Boolean` call",
                "It is not necessary to use `Boolean` call when a value will already be coerced to a boolean.",
            ),
        };
        Some(
            RuleDiagnostic::new(
                rule_category!(),
                node.range(),
                markup! {
                    {title}
                },
            )
            .note(note),
        )
    }

    fn action(ctx: &RuleContext<Self>, state: &Self::State) -> Option<JsRuleAction> {
        let node = ctx.query();
        let mut mutation = ctx.root().begin();
        let (node_to_replace, extra_boolean_cast_type) = state;
        let message = match extra_boolean_cast_type {
            ExtraBooleanCastType::DoubleNegation => "Remove redundant double-negation",
            ExtraBooleanCastType::BooleanCall => "Remove redundant `Boolean` call",
        };

        let mut replacement = node_to_replace.clone();

        // Check if removing the Boolean call requires preserving its grouping.
        if matches!(extra_boolean_cast_type, ExtraBooleanCastType::BooleanCall)
            && min_precedence_without_parentheses(node.syntax())
                .is_some_and(|min_precedence| needs_parentheses(node_to_replace, min_precedence))
        {
            replacement = parenthesize(replacement);
        }

        mutation.replace_node(node.as_any_js_expression(), replacement);

        Some(JsRuleAction::new(
            ctx.metadata().action_category(ctx.category(), ctx.group()),
            ctx.metadata().applicability(),
            markup! { {message} }.to_owned(),
            mutation,
        ))
    }
}

/// Returns the lowest precedence that an expression replacing `node` can have without parentheses,
/// or `None` if the parent of `node` accepts any expression.
fn min_precedence_without_parentheses(node: &JsSyntaxNode) -> Option<OperatorPrecedence> {
    let parent = node.parent()?;
    if let Some(unary) = JsUnaryExpression::cast_ref(&parent) {
        return Some(unary.operator().ok()?.precedence());
    }
    if let Some(logical) = JsLogicalExpression::cast_ref(&parent) {
        return Some(logical.operator().ok()?.precedence());
    }
    // Only the test is restricted: `a ? b : c ? 1 : 2` is parsed as `a ? b : (c ? 1 : 2)`.
    let conditional = JsConditionalExpression::cast_ref(&parent)?;
    (conditional.test().ok()?.syntax() == node).then_some(OperatorPrecedence::Coalesce)
}

/// Determines if `expr` needs parentheses where only `min_precedence` or higher is accepted.
fn needs_parentheses(expr: &AnyJsExpression, min_precedence: OperatorPrecedence) -> bool {
    // An arrow function is ranked as a primary expression, but `!() => 1` is a syntax error.
    matches!(expr, AnyJsExpression::JsArrowFunctionExpression(_))
        || expr
            .precedence()
            .is_ok_and(|precedence| precedence < min_precedence)
}

/// Wraps `expr` in parentheses, keeping its comments.
fn parenthesize(expr: AnyJsExpression) -> AnyJsExpression {
    let ends_with_line_comment = expr.syntax().last_token().is_some_and(|token| {
        token
            .trailing_trivia()
            .pieces()
            .any(|piece| piece.is_comments() && piece.text().starts_with("//"))
    });
    let mut r_paren = make::token(T![')']);
    if ends_with_line_comment {
        // Without a line break, the closing parenthesis would become part of the comment.
        r_paren = r_paren.with_leading_trivia([(TriviaPieceKind::Newline, "\n")]);
    }
    make::js_parenthesized_expression(make::token(T!['(']), expr, r_paren).into()
}

/// Check if the SyntaxNode is a Double Negation. Including the edge case
/// ```js
/// !(!x)
/// ```
/// Return [Rule::State] `(JsAnyExpression, ExtraBooleanCastType)` if it is a DoubleNegation Expression
///
fn is_double_negation_ignore_parenthesis(
    syntax: &biome_rowan::SyntaxNode<biome_js_syntax::JsLanguage>,
) -> Option<(AnyJsExpression, ExtraBooleanCastType)> {
    if let Some(negation_expr) = is_negation(syntax) {
        let argument = negation_expr.argument().ok()?;
        match argument {
            AnyJsExpression::JsUnaryExpression(expr)
                if expr.operator().ok()? == JsUnaryOperator::LogicalNot =>
            {
                expr.argument()
                    .ok()
                    .map(|argument| (argument, ExtraBooleanCastType::DoubleNegation))
            }
            // Check edge case `!(!xxx)`
            AnyJsExpression::JsParenthesizedExpression(expr) => {
                expr.expression().ok().and_then(|expr| {
                    is_negation(expr.syntax()).and_then(|negation| {
                        Some((
                            negation.argument().ok()?,
                            ExtraBooleanCastType::DoubleNegation,
                        ))
                    })
                })
            }
            _ => None,
        }
    } else {
        None
    }
}
