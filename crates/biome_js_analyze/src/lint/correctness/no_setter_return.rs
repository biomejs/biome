use biome_analyze::context::RuleContext;
use biome_analyze::{
    Ast, Prerequisite, Prerequisites, Rule, RuleDiagnostic, RuleSource, declare_lint_rule,
};
use biome_console::markup;
use biome_diagnostics::Severity;
use biome_js_syntax::{JsLanguage, JsReturnStatement, JsSetterClassMember, JsSetterObjectMember};
use biome_rowan::{AstNode, declare_node_union};
use biome_rule_options::no_setter_return::NoSetterReturnOptions;

use crate::services::control_flow::AnyJsControlFlowRoot;

declare_lint_rule! {
    /// Disallow returning a value from a setter
    ///
    /// While returning a value from a setter does not produce an error, the returned value is being ignored. Therefore, returning a value from a setter is either unnecessary or a possible error.
    ///
    /// Only returning without a value is allowed, as it’s a control flow statement.
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```js,expect_diagnostic
    /// class A {
    ///     set foo(x) {
    ///         return x;
    ///     }
    /// }
    /// ```
    ///
    /// ```js,expect_diagnostic
    /// const b = {
    ///     set foo(x) {
    ///         return x;
    ///     },
    /// };
    /// ```
    ///
    /// ```js,expect_diagnostic
    /// const c = {
    ///     set foo(x) {
    ///         if (x) {
    ///             return x;
    ///         }
    ///     },
    /// };
    /// ```
    ///
    /// ### Valid
    ///
    /// ```js
    /// // early-return
    /// class A {
    ///     set foo(x) {
    ///         if (x) {
    ///             return;
    ///         }
    ///     }
    /// }
    /// ```
    ///
    /// ```js
    /// // not a setter
    /// class B {
    ///   set(x) {
    ///     return x;
    ///   }
    /// }
    /// ```
    pub NoSetterReturn {
        version: "1.0.0",
        name: "noSetterReturn",
        language: "js",
        sources: &[RuleSource::Eslint("no-setter-return").same()],
        recommended: true,
        severity: Severity::Error,
    }
}

declare_node_union! {
    pub JsSetterMember = JsSetterClassMember | JsSetterObjectMember
}

impl Rule for NoSetterReturn {
    type Query = Ast<JsReturnStatement>;
    type State = JsSetterMember;
    type Signals = Option<Self::State>;
    type Options = NoSetterReturnOptions;

    const PREREQUISITES: Prerequisites<JsLanguage> = Prerequisites::AnyOf(&[Prerequisite::Node(
        JsSetterClassMember::KIND_SET.union(JsSetterObjectMember::KIND_SET),
    )]);

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        let ret = ctx.query();
        // Do not take arg-less returns into account
        let _arg = ret.argument()?;
        ret.syntax()
            .ancestors()
            .skip(1)
            .find(|x| AnyJsControlFlowRoot::can_cast(x.kind()))
            .and_then(JsSetterMember::cast)
    }

    fn diagnostic(ctx: &RuleContext<Self>, setter: &Self::State) -> Option<RuleDiagnostic> {
        let ret = ctx.query();
        Some(
            RuleDiagnostic::new(
                rule_category!(),
                ret.range(),
                markup! {
                    "The setter should not "<Emphasis>"return"</Emphasis>" a value."
                },
            )
            .detail(setter.range(), "The setter is here:")
            .note("Returning a value from a setter is ignored."),
        )
    }
}
