use biome_analyze::{
    Ast, FixKind, Rule, RuleDiagnostic, RuleSource, context::RuleContext, declare_lint_rule,
};
use biome_console::markup;
use biome_diagnostics::Severity;
use biome_html_syntax::{AnyHtmlAttribute, AnyHtmlElement, T};
use biome_rowan::{AstNode, BatchMutationExt};
use biome_rule_options::no_autofocus::NoAutofocusOptions;

use crate::HtmlRuleAction;

declare_lint_rule! {
    /// Enforce that the `autofocus` attribute is not used on elements.
    ///
    /// Autofocusing elements can cause usability issues for sighted and non-sighted users, alike.
    /// The `autofocus` attribute is allowed on `dialog` elements, elements with a `popover` attribute,
    /// and their descendants.
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```html,expect_diagnostic
    /// <input autofocus />
    /// ```
    ///
    /// ```html,expect_diagnostic
    /// <input autofocus="true" />
    /// ```
    ///
    /// ```html,expect_diagnostic
    /// <textarea autofocus>content</textarea>
    /// ```
    ///
    /// ### Valid
    ///
    /// ```html
    /// <input />
    /// ```
    ///
    /// ```html
    /// <div popover><input autofocus /></div>
    /// ```
    ///
    /// ```html
    /// <dialog><input autofocus /></dialog>
    /// ```
    ///
    /// ## Resources
    ///
    /// - [WHATWG HTML Standard, The autofocus attribute](https://html.spec.whatwg.org/multipage/interaction.html#attr-fe-autofocus)
    /// - [The accessibility of HTML 5 autofocus](https://brucelawson.co.uk/2009/the-accessibility-of-html-5-autofocus/)
    /// - [MDN Web Docs, HTMLElement: autofocus property](https://developer.mozilla.org/en-US/docs/Web/API/HTMLElement/autofocus)
    ///
    pub NoAutofocus {
        version: "2.4.0",
        name: "noAutofocus",
        language: "html",
        sources: &[RuleSource::EslintJsxA11y("no-autofocus").inspired()],
        recommended: true,
        severity: Severity::Error,
        fix_kind: FixKind::Unsafe,
    }
}

impl Rule for NoAutofocus {
    type Query = Ast<AnyHtmlAttribute>;
    type State = ();
    type Signals = Option<Self::State>;
    type Options = NoAutofocusOptions;

    fn run(ctx: &RuleContext<Self>) -> Option<Self::State> {
        let node = ctx.query();

        if !node.is_attribute_or_vue_binding("autofocus") {
            return None;
        }

        if node
            .syntax()
            .ancestors()
            .skip(1)
            .filter_map(AnyHtmlElement::cast)
            .any(|element| {
                element.tag_name_kind() == Some(T![dialog])
                    || element.find_attribute_or_vue_binding("popover").is_some()
            })
        {
            return None;
        }

        Some(())
    }

    fn diagnostic(ctx: &RuleContext<Self>, _state: &Self::State) -> Option<RuleDiagnostic> {
        let node = ctx.query();
        Some(
            RuleDiagnostic::new(
                rule_category!(),
                node.syntax().text_trimmed_range(),
                markup! {
                    "This element uses the "<Emphasis>"autofocus"</Emphasis>" attribute outside an allowed modal context."
                },
            )
            .note(markup! {
                "Autofocusing elements can disrupt navigation and confuse screen reader and keyboard users."
            }),
        )
    }

    fn action(ctx: &RuleContext<Self>, _state: &Self::State) -> Option<HtmlRuleAction> {
        let node = ctx.query();
        let mut mutation = ctx.root().begin();
        mutation.remove_node(node.clone());
        Some(HtmlRuleAction::new(
            ctx.metadata().action_category(ctx.category(), ctx.group()),
            ctx.metadata().applicability(),
            markup! { "Remove the "<Emphasis>"autofocus"</Emphasis>" attribute." }.to_owned(),
            mutation,
        ))
    }
}
