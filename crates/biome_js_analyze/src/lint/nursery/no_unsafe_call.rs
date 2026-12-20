use crate::services::typed::Typed;
use biome_analyze::{
    Rule, RuleDiagnostic, RuleDomain, RuleSource, context::RuleContext, declare_lint_rule,
};
use biome_console::markup;
use biome_diagnostics::Severity;
use biome_js_syntax::{JsCallExpression, JsNewExpression, JsTemplateExpression};
use biome_rowan::{AstNode, TextRange, declare_node_union};
use biome_rule_options::no_unsafe_call::NoUnsafeCallOptions;

declare_lint_rule! {
    /// Disallow calling values typed as `any` or the built-in `Function` type.
    ///
    /// TypeScript cannot check arguments or return values when the called value
    /// has one of these types. This also applies to constructors and tagged templates.
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```ts,expect_diagnostic
    /// const callback = JSON.parse("{}");
    /// callback();
    /// ```
    ///
    /// ```ts,expect_diagnostic
    /// declare const callback: Function;
    /// callback();
    /// ```
    ///
    /// ### Valid
    ///
    /// ```ts
    /// declare const callback: (name: string) => void;
    /// callback("hello");
    /// ```
    pub NoUnsafeCall {
        version: "next",
        name: "noUnsafeCall",
        language: "ts",
        recommended: true,
        severity: Severity::Error,
        sources: &[RuleSource::EslintTypeScript("no-unsafe-call").inspired()],
        domains: &[RuleDomain::Types],
    }
}

declare_node_union! {
    pub AnyUnsafeCall = JsCallExpression | JsNewExpression | JsTemplateExpression
}

#[derive(Clone, Copy)]
pub enum UnsafeCallType {
    Any,
    Function,
}

impl Rule for NoUnsafeCall {
    type Query = Typed<AnyUnsafeCall>;
    type State = (TextRange, UnsafeCallType);
    type Signals = Option<Self::State>;
    type Options = NoUnsafeCallOptions;

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        let callee = match ctx.query() {
            AnyUnsafeCall::JsCallExpression(call) => call.callee().ok()?,
            AnyUnsafeCall::JsNewExpression(new) => new.callee().ok()?,
            AnyUnsafeCall::JsTemplateExpression(template) => template.tag()?,
        }
        .omit_parentheses();
        let ty = ctx.type_of_expression(&callee)?;
        let kind = if ty.is_any_keyword() {
            UnsafeCallType::Any
        } else if ty.is_builtin_function_instance() {
            UnsafeCallType::Function
        } else {
            return None;
        };
        Some((callee.range(), kind))
    }

    fn diagnostic(ctx: &RuleContext<Self>, state: &Self::State) -> Option<RuleDiagnostic> {
        let (range, kind) = *state;
        let type_name = match kind {
            UnsafeCallType::Any => "any",
            UnsafeCallType::Function => "Function",
        };
        let action = match ctx.query() {
            AnyUnsafeCall::JsCallExpression(_) => "called",
            AnyUnsafeCall::JsNewExpression(_) => "used as a constructor",
            AnyUnsafeCall::JsTemplateExpression(_) => "used as a template tag",
        };
        Some(
            RuleDiagnostic::new(
                rule_category!(),
                range,
                markup! { "A value of type "<Emphasis>{type_name}</Emphasis>" is "{action}"." },
            )
            .note(markup! { "TypeScript cannot check that the value accepts these arguments or returns the expected type." })
            .note(markup! { "Give the value a specific function type. For untrusted data, check its type before calling it." }),
        )
    }
}
