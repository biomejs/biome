use biome_analyze::context::RuleContext;
use biome_analyze::{FixKind, Rule, RuleDiagnostic, RuleSource, declare_lint_rule};
use biome_aria_metadata::AriaRole;
use biome_console::markup;
use biome_diagnostics::Severity;
use biome_html_syntax::AnyHtmlAttribute;
use biome_html_syntax::element_ext::AnyHtmlTagElement;
use biome_rowan::{BatchMutationExt, TextRange, TokenText};
use biome_rule_options::no_noninteractive_tabindex::NoNoninteractiveTabindexOptions;

use crate::{Aria, HtmlRuleAction};

declare_lint_rule! {
    /// Require a negative integer `tabindex` on non-interactive elements.
    ///
    /// Pressing Tab moves keyboard focus through interactive controls. Adding a non-interactive
    /// element to that order creates a keyboard stop with no expected action and can confuse users.
    /// Assistive technologies can navigate structural content without adding it to the tab order.
    ///
    /// For a static value, only a negative integer is accepted. Zero, positive integers, empty
    /// values, and other text are reported. Dynamic values are not evaluated.
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```html,expect_diagnostic
    /// <div tabindex="0"></div>
    /// ```
    ///
    /// ```html,expect_diagnostic
    /// <div role="article" tabindex="0"></div>
    /// ```
    ///
    /// ```html,expect_diagnostic
    /// <article tabindex="0"></article>
    /// ```
    ///
    /// ### Valid
    ///
    /// ```html
    /// <div></div>
    /// ```
    ///
    /// ```html
    /// <button tabindex="0"></button>
    /// ```
    ///
    /// ```html
    /// <article tabindex="-1"></article>
    /// ```
    ///
    pub NoNoninteractiveTabindex {
        version: "2.5.0",
        name: "noNoninteractiveTabindex",
        language: "html",
        sources: &[RuleSource::EslintJsxA11y("no-noninteractive-tabindex").inspired()],
        recommended: true,
        severity: Severity::Error,
        fix_kind: FixKind::Unsafe,
    }
}

pub struct RuleState {
    attribute_range: TextRange,
    attribute: AnyHtmlAttribute,
    element_name: TokenText,
}

impl Rule for NoNoninteractiveTabindex {
    type Query = Aria<AnyHtmlTagElement>;
    type State = RuleState;
    type Signals = Option<Self::State>;
    type Options = NoNoninteractiveTabindexOptions;

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        let node = ctx.query();

        if !ctx.aria_roles().is_not_interactive_element(node) {
            return None;
        }

        let tabindex_attribute = node.find_attribute_or_vue_binding("tabindex")?;

        let value = tabindex_attribute.as_static_value()?;

        if is_negative_tabindex(value.text()) {
            return None;
        }

        // Elements with `aria-activedescendant` must be tabbable (`useAriaActivedescendantWithTabindex`),
        // so allow `tabindex` here to avoid conflicting diagnostics.
        if node
            .find_attribute_or_vue_binding("aria-activedescendant")
            .is_some()
        {
            return None;
        }

        let role_attribute = node.find_attribute_or_vue_binding("role");
        if let Some(role_attribute) = role_attribute
            && let Some(role_value) = role_attribute.as_static_value()
        {
            let role = AriaRole::from_roles(role_value.text().trim());
            if let Some(aria_role) = role
                && aria_role.is_interactive()
            {
                return None;
            }
        }
        // For dynamic role bindings (no static value), continue checking

        let element_name = node.tag_name()?;
        let attribute_range = tabindex_attribute.range();

        Some(RuleState {
            attribute_range,
            attribute: tabindex_attribute,
            element_name,
        })
    }

    fn diagnostic(_ctx: &RuleContext<Self>, state: &Self::State) -> Option<RuleDiagnostic> {
        let element_name = state.element_name.text();
        Some(
            RuleDiagnostic::new(
                rule_category!(),
                state.attribute_range,
                markup! {
                    "The HTML element "<Emphasis>{element_name}</Emphasis>" is non-interactive. Do not use "<Emphasis>"tabindex"</Emphasis>"."
                },
            )
            .note(markup! {
                "Adding non-interactive elements to the keyboard navigation flow can confuse users."
            }),
        )
    }

    fn action(ctx: &RuleContext<Self>, state: &Self::State) -> Option<HtmlRuleAction> {
        let mut mutation = ctx.root().begin();
        mutation.remove_node(state.attribute.clone());

        Some(HtmlRuleAction::new(
            ctx.metadata().action_category(ctx.category(), ctx.group()),
            ctx.metadata().applicability(),
            markup! { "Remove the "<Emphasis>"tabindex"</Emphasis>" attribute." }.to_owned(),
            mutation,
        ))
    }
}

/// Returns `true` only for valid integers strictly less than 0.
fn is_negative_tabindex(number_like_string: &str) -> bool {
    matches!(number_like_string.trim().parse::<i64>(), Ok(n) if n < 0)
}
