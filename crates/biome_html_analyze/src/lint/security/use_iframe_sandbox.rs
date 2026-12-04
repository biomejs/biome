use biome_analyze::{Ast, Rule, RuleDiagnostic, context::RuleContext, declare_lint_rule};
use biome_console::markup;
use biome_diagnostics::Severity;
use biome_html_syntax::T;
use biome_html_syntax::element_ext::AnyHtmlTagElement;
use biome_rowan::AstNode;
use biome_rule_options::use_iframe_sandbox::UseIframeSandboxOptions;

declare_lint_rule! {
    /// Require the `sandbox` attribute on `<iframe>` elements.
    ///
    /// An iframe can run content from another document. The `sandbox` attribute restricts
    /// capabilities such as scripts, forms, navigation, and popups. An empty `sandbox` applies all
    /// restrictions; individual `allow-*` tokens restore only the capabilities the frame needs.
    ///
    /// See [MDN's iframe sandbox reference](https://developer.mozilla.org/en-US/docs/Web/HTML/Reference/Elements/iframe#sandbox).
    ///
    /// The rule ignores an `iframe` with a spread attribute, such as `{...props}` or
    /// `v-bind="props"`, because the spread attribute can provide `sandbox`.
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```html,expect_diagnostic
    /// <iframe src="https://example.com"></iframe>
    /// ```
    ///
    /// ### Valid
    ///
    /// ```html
    /// <iframe src="https://example.com" sandbox="allow-popups"></iframe>
    /// ```
    ///
    pub UseIframeSandbox {
        version: "2.4.12",
        name: "useIframeSandbox",
        language: "html",
        recommended: false,
        severity: Severity::Error,
    }
}

impl Rule for UseIframeSandbox {
    type Query = Ast<AnyHtmlTagElement>;
    type State = ();
    type Signals = Option<Self::State>;
    type Options = UseIframeSandboxOptions;

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        let element = ctx.query();

        if element.tag_name_kind() != Some(T![iframe]) {
            return None;
        }

        if element.find_attribute_by_name("sandbox").is_none() && !element.has_dynamic_spread() {
            return Some(());
        }

        None
    }

    fn diagnostic(ctx: &RuleContext<Self>, _state: &Self::State) -> Option<RuleDiagnostic> {
        let node = ctx.query();
        Some(
            RuleDiagnostic::new(
                rule_category!(),
                node.range(),
                markup! {
                    "Iframe doesn't have the "<Emphasis>"sandbox"</Emphasis>" attribute."
                }
            )
            .note(markup! {
                "The sandbox attribute enables an extra set of restrictions for the content in the iframe, protecting against malicious scripts and other security threats."
            })
            .note(markup! {
                "Provide a "<Emphasis>"sandbox"</Emphasis>" attribute when using iframe elements."
            }),
        )
    }
}
