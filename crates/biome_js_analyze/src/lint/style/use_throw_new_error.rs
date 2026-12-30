use std::iter;

use biome_analyze::{
    FixKind, Rule, RuleDiagnostic, RuleSource, context::RuleContext, declare_lint_rule,
};
use biome_console::markup;
use biome_diagnostics::Severity;
use biome_js_factory::make;
use biome_js_semantic::SemanticModel;
use biome_js_syntax::{
    AnyJsExpression, AnyJsFunction, AnyJsOptionalChainExpression, JsCallExpression,
    JsNewExpression, JsParenthesizedExpression, JsReferenceIdentifier, JsSyntaxKind, T,
    binding_ext::AnyJsBindingDeclaration,
};
use biome_rowan::{AstNode, BatchMutationExt, TokenText};
use biome_rule_options::use_throw_new_error::UseThrowNewErrorOptions;

use crate::{JsRuleAction, services::semantic::Semantic};

declare_lint_rule! {
    /// Require `new` when throwing an error.
    ///
    /// While it's possible to instantiate `Error` without using the `new` keyword, it's better to be consistent: modern builtins require `new` to be instantiated.
    ///
    /// Rule matches errors when their name ends with the word "Error" and the first character is uppercase.
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```js,expect_diagnostic
    /// throw Error();
    /// ```
    /// ```js,expect_diagnostic
    /// throw TypeError('biome');
    /// ```
    /// ```js,expect_diagnostic
    /// throw lib.TypeError();
    /// ```
    ///
    /// ### Valid
    ///
    /// ```js
    /// throw new Error();
    /// ```
    /// ```js
    /// throw new TypeError('biome');
    /// ```
    /// ```js
    /// throw new lib.TypeError();
    /// ```
    ///
    pub UseThrowNewError {
        version: "1.8.0",
        name: "useThrowNewError",
        language: "js",
        sources: &[RuleSource::EslintUnicorn("throw-new-error").same()],
        recommended: false,
        severity: Severity::Information,
        fix_kind: FixKind::Unsafe,
    }
}

impl Rule for UseThrowNewError {
    type Query = Semantic<JsCallExpression>;
    type State = TokenText;
    type Signals = Option<Self::State>;
    type Options = UseThrowNewErrorOptions;

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        let node = ctx.query();

        if !is_in_throw_statement(node) || is_in_optional_chain(node) {
            return None;
        }

        let (name, reference) = match node.callee().ok()?.omit_parentheses() {
            AnyJsExpression::JsIdentifierExpression(ident_expr) => {
                let reference = ident_expr.name().ok()?;
                (
                    reference.value_token().ok()?.token_text_trimmed(),
                    Some(reference),
                )
            }
            AnyJsExpression::JsStaticMemberExpression(member_expr) => (
                member_expr
                    .member()
                    .ok()?
                    .value_token()
                    .ok()?
                    .token_text_trimmed(),
                None,
            ),
            _ => return None,
        };

        if !name.ends_with("Error") || !name.chars().next()?.is_uppercase() {
            return None;
        }

        let is_constructable = reference
            .and_then(|reference| declared_function(&reference, ctx.model()))
            .is_none_or(|function| {
                !matches!(function, AnyJsFunction::JsArrowFunctionExpression(_))
                    && !function.is_async()
                    && !function.is_generator()
            });

        is_constructable.then_some(name)
    }

    fn diagnostic(ctx: &RuleContext<Self>, state: &Self::State) -> Option<RuleDiagnostic> {
        let node = ctx.query();
        let name = state.text();

        Some(RuleDiagnostic::new(
            rule_category!(),
            node.range(),
            markup! {
                "Use "<Emphasis>"new "{name}"()"</Emphasis>" instead of "<Emphasis>{name}"()"</Emphasis>" when throwing an error."
            },
        ).note(markup! {
            "Instantiate "<Emphasis>"Error"</Emphasis>" with "<Emphasis>"new"</Emphasis>" keyword for consistency with modern builtins."
        }))
    }

    fn action(ctx: &RuleContext<Self>, _: &Self::State) -> Option<JsRuleAction> {
        let node = ctx.query();
        let mut mutation = ctx.root().begin();

        let new_expression = convert_call_expression_to_new_expression(node)?;

        mutation.replace_node::<AnyJsExpression>(node.clone().into(), new_expression.into());

        Some(JsRuleAction::new(
            ctx.metadata().action_category(ctx.category(), ctx.group()),
            ctx.metadata().applicability(),
            markup! { "Add "<Emphasis>"new"</Emphasis>" keyword." }.to_owned(),
            mutation,
        ))
    }
}

fn does_member_contains_call_expression(expr: &AnyJsExpression) -> Option<bool> {
    let mut current_node = expr.clone();

    loop {
        current_node = current_node.omit_parentheses();

        if let Some(static_member_expr) = current_node.as_js_static_member_expression() {
            current_node = static_member_expr.object().ok()?.clone();
        } else if current_node.as_js_call_expression().is_some() {
            return Some(true);
        } else {
            return None;
        }
    }
}

pub(crate) fn convert_call_expression_to_new_expression(
    expr: &JsCallExpression,
) -> Option<JsNewExpression> {
    let mut callee = expr.callee().ok()?;
    let leading_trivia_pieces = callee.syntax().first_leading_trivia()?.pieces();

    // To use `new` keyword, we need to wrap the callee in parentheses if it contains a call expression.
    // Example: `foo().bar()` -> `new (foo().bar())`
    if !JsParenthesizedExpression::can_cast(callee.syntax().kind())
        && does_member_contains_call_expression(&callee).is_some()
    {
        callee = AnyJsExpression::JsParenthesizedExpression(make::js_parenthesized_expression(
            make::token(T!['(']),
            callee,
            make::token(T![')']),
        ));
    }

    let new_token = make::token(T![new])
        .with_leading_trivia_pieces(leading_trivia_pieces)
        .with_trailing_space();

    callee = callee.with_leading_trivia_pieces([])?;

    Some(
        make::js_new_expression(new_token, callee)
            .with_arguments(expr.arguments().ok()?)
            .build(),
    )
}

/// Checks if the given expression is inside a `throw` statement.
fn is_in_throw_statement(expr: &JsCallExpression) -> bool {
    expr.syntax()
        .ancestors()
        .skip(1)
        .find(|ancestor| ancestor.kind() != JsSyntaxKind::JS_PARENTHESIZED_EXPRESSION)
        .is_some_and(|ancestor| ancestor.kind() == JsSyntaxKind::JS_THROW_STATEMENT)
}

/// Returns `true` if `call` is part of an optional chain, as in `a?.b.C()` or `C?.()`.
///
/// `new` can't be applied to such a call: `new a?.b.C()` is a syntax error. Parentheses end
/// the chain, so this returns `false` for `(a?.b).C()`, where `new (a?.b).C()` is valid.
fn is_in_optional_chain(call: &JsCallExpression) -> bool {
    iter::successors(
        Some(AnyJsOptionalChainExpression::from(call.clone())),
        |expression| {
            let mut object = expression.object().ok()?;
            // A non-null assertion doesn't end an optional chain: `a?.b!.C()` is one chain.
            while let AnyJsExpression::TsNonNullAssertionExpression(assertion) = object {
                object = assertion.expression().ok()?;
            }
            AnyJsOptionalChainExpression::cast(object.into_syntax())
        },
    )
    .any(|expression| expression.is_optional())
}

/// Returns the function that `reference` refers to, if it is declared in the same file and its
/// variable is never reassigned.
fn declared_function(
    reference: &JsReferenceIdentifier,
    model: &SemanticModel,
) -> Option<AnyJsFunction> {
    let binding = model.binding(reference)?;
    if binding.all_writes().next().is_some() {
        return None;
    }

    match binding.tree().declaration()? {
        AnyJsBindingDeclaration::JsVariableDeclarator(declarator) => AnyJsFunction::cast(
            declarator
                .initializer()?
                .expression()
                .ok()?
                .inner_expression()?
                .into_syntax(),
        ),
        AnyJsBindingDeclaration::JsFunctionDeclaration(declaration) => Some(declaration.into()),
        AnyJsBindingDeclaration::JsFunctionExpression(expression) => Some(expression.into()),
        AnyJsBindingDeclaration::JsFunctionExportDefaultDeclaration(declaration) => {
            Some(declaration.into())
        }
        _ => None,
    }
}
