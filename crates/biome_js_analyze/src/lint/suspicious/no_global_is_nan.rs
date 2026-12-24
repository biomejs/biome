use crate::{JsRuleAction, services::semantic::Semantic};
use biome_analyze::{
    FixKind, Prerequisite, Prerequisites, Rule, RuleDiagnostic, context::RuleContext,
    declare_lint_rule,
};
use biome_console::markup;
use biome_diagnostics::Severity;
use biome_js_factory::make;
use biome_js_syntax::{
    AnyJsExpression, AnyJsMemberExpression, AnyPossibleGlobalIdentifier, JsLanguage, T,
    global_identifier,
};
use biome_rowan::{AstNode, BatchMutationExt};
use biome_rule_options::no_global_is_nan::NoGlobalIsNanOptions;

declare_lint_rule! {
    /// Use `Number.isNaN` instead of global `isNaN`.
    ///
    /// `Number.isNaN()` and `isNaN()` [do not have the same behavior](https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Global_Objects/isNaN#description).
    /// When the argument to `isNaN()` is not a number, the value is first coerced to a number.
    /// `Number.isNaN()` does not perform this coercion.
    /// Therefore, it is a more reliable way to test whether a value is `NaN`.
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```js,expect_diagnostic
    /// isNaN({}); // true
    /// ```
    ///
    /// ### Valid
    ///
    /// ```js
    /// Number.isNaN({}); // false
    /// ```
    ///
    pub NoGlobalIsNan {
        version: "1.0.0",
        name: "noGlobalIsNan",
        language: "js",
        recommended: true,
        severity: Severity::Warning,
        fix_kind: FixKind::Unsafe,
    }
}

impl Rule for NoGlobalIsNan {
    type Query = Semantic<AnyPossibleGlobalIdentifier>;
    type State = ();
    type Signals = Option<Self::State>;
    type Options = NoGlobalIsNanOptions;

    const PREREQUISITES: Prerequisites<JsLanguage> =
        Prerequisites::AnyOf(&[Prerequisite::Word("isNaN")]);

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        let node = ctx.query();
        let model = ctx.model();
        let (reference, name) = global_identifier(node)?;
        if name.text() != "isNaN" {
            return None;
        }
        model.binding(&reference).is_none().then_some(())
    }

    fn diagnostic(ctx: &RuleContext<Self>, _: &Self::State) -> Option<RuleDiagnostic> {
        let node = ctx.query();
        Some(
            RuleDiagnostic::new(
                rule_category!(),
                node.range(),
                markup! {
                    "Use "<Emphasis>"Number.isNaN"</Emphasis>" instead of the global "<Emphasis>"isNaN"</Emphasis>"."
                },
            )
            .note(markup! {
                "The global "<Emphasis>"isNaN"</Emphasis>" converts its argument to a number first, so a non-numeric value such as "<Emphasis>"\"foo\""</Emphasis>" is converted to "<Emphasis>"NaN"</Emphasis>" and the function returns "<Emphasis>"true"</Emphasis>"."
            })
            .note(markup! {
                "See "<Hyperlink href="https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Global_Objects/isNaN#description">"the MDN documentation"</Hyperlink>" for more details."
            }),
        )
    }

    fn action(ctx: &RuleContext<Self>, _: &Self::State) -> Option<JsRuleAction> {
        let node = ctx.query();
        let mut mutation = ctx.root().begin();
        let (old, new) = match node {
            AnyPossibleGlobalIdentifier::JsIdentifierExpression(expression) => (
                AnyJsExpression::from(node.clone()),
                make::js_static_member_expression(
                    make::js_identifier_expression(make::js_reference_identifier(make::ident(
                        "Number",
                    )))
                    .into(),
                    make::token(T![.]),
                    make::js_name(expression.name().ok()?.value_token().ok()?).into(),
                ),
            ),
            AnyPossibleGlobalIdentifier::AnyJsMemberExpression(member) => match member {
                AnyJsMemberExpression::JsStaticMemberExpression(expression) => (
                    AnyJsExpression::from(node.clone()),
                    make::js_static_member_expression(
                        make::js_static_member_expression(
                            expression.object().ok()?,
                            make::token(T![.]),
                            make::js_name(make::ident("Number")).into(),
                        )
                        .into(),
                        expression.operator_token().ok()?,
                        expression.member().ok()?,
                    ),
                ),
                AnyJsMemberExpression::JsComputedMemberExpression(expression) => {
                    let object = expression.object().ok()?;
                    (
                        object.clone(),
                        make::js_static_member_expression(
                            object,
                            make::token(T![.]),
                            make::js_name(make::ident("Number")).into(),
                        ),
                    )
                }
            },
        };
        mutation.replace_node(old, new.into());
        Some(JsRuleAction::new(
            ctx.metadata().action_category(ctx.category(), ctx.group()),
            ctx.metadata().applicability(),
            markup! {
                "Use "<Emphasis>"Number.isNaN"</Emphasis>" instead."
            }
            .to_owned(),
            mutation,
        ))
    }
}
