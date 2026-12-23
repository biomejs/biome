use biome_analyze::{Rule, RuleDiagnostic, RuleSource, context::RuleContext, declare_lint_rule};
use biome_console::markup;
use biome_diagnostics::Severity;
use biome_html_syntax::{
    AnyHtmlAttribute, AnyHtmlAttributeInitializer, AnySvelteTemplateElement, AnyVueDirective,
    element_ext::AnyHtmlTagElement,
};
use biome_languages::HtmlFileSource;
use biome_rowan::{AstNode, AstNodeList};
use biome_rule_options::no_static_element_interactions::NoStaticElementInteractionsOptions;

use crate::{
    Aria,
    a11y::{has_event_handler, is_hidden_from_screen_reader},
    vue,
};

declare_lint_rule! {
    /// Require an appropriate role when a non-interactive element has event handlers.
    ///
    /// Elements such as `<div>` and `<span>` have no built-in interactive meaning. Adding a mouse,
    /// keyboard, or focus handler does not tell assistive technologies that the element behaves like
    /// a control. Prefer a native interactive element such as `<button>`. When that is not possible,
    /// add an appropriate [ARIA role](https://www.w3.org/TR/wai-aria-1.1/#usage_intro) so the control's
    /// purpose can be announced.
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```html,expect_diagnostic
    /// <div onclick="myFunction()"></div>
    /// ```
    ///
    /// ```html,expect_diagnostic
    /// <span onclick="myFunction()"></span>
    /// ```
    ///
    /// An `<a>` element without an `href` attribute is non-interactive.
    /// ```html,expect_diagnostic
    /// <a onclick="myFunction()"></a>
    /// ```
    ///
    /// ### Valid
    ///
    /// ```html
    /// <div role="button" onclick="myFunction()"></div>
    /// <span role="scrollbar" onclick="myFunction()"></span>
    /// <a href="http://example.com" onclick="myFunction()"></a>
    /// ```
    ///
    /// Custom components are not checked.
    /// ```astro
    /// <TestComponent onclick={doFoo} />
    /// ```
    ///
    /// Elements with a `popover` attribute are allowed.
    /// ```html
    /// <div popover="auto" onclick="this.hidePopover()">Popover content</div>
    /// ```
    ///
    pub NoStaticElementInteractions {
        version: "2.5.0",
        name: "noStaticElementInteractions",
        language: "html",
        sources: &[RuleSource::EslintJsxA11y("no-static-element-interactions").inspired()],
        recommended: true,
        severity: Severity::Error,
    }
}

impl Rule for NoStaticElementInteractions {
    type Query = Aria<AnyHtmlTagElement>;
    type State = ();
    type Signals = Option<Self::State>;
    type Options = NoStaticElementInteractionsOptions;

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        let node = ctx.query();

        // Custom components are not checked because we do not know what DOM will be used.
        if node.is_custom_component() {
            return None;
        }

        // Vue also renders `<component>`, unknown tags, and `is="vue:..."` elements as components.
        if ctx.source_type::<HtmlFileSource>().is_vue() && vue::is_component(node) {
            return None;
        }

        // Svelte special elements (e.g. `<svelte:window>`) are not real DOM elements.
        if node.is_svelte_special_element() {
            return None;
        }

        if is_hidden_from_screen_reader(node) {
            return None;
        }

        if ctx.aria_roles().is_not_static_element(node) {
            return None;
        }

        if has_popover_attribute(node) {
            return None;
        }

        if has_event_handler(EVENT_HANDLER_TYPES, node) {
            return Some(());
        }

        None
    }

    fn diagnostic(ctx: &RuleContext<Self>, _state: &Self::State) -> Option<RuleDiagnostic> {
        let node = ctx.query();
        Some(RuleDiagnostic::new(
            rule_category!(),
            node.range(),
            markup! {
                "Unexpected event handler on static element."
            },
        ).note(
            markup! {
                "Static elements should not be interactive. To add interactivity such as a mouse or key event listener to a static element, give the element an appropriate role value."
            }
        ))
    }
}

fn has_popover_attribute(element: &AnyHtmlTagElement) -> bool {
    let Some(attribute) = element.find_attribute_or_vue_binding("popover") else {
        return false;
    };

    // Vue and Svelte omit the attribute for `null`/`undefined`, but render `popover="false"` for `false`.
    match attribute {
        AnyHtmlAttribute::HtmlAttribute(attribute) => {
            let Some(value) = attribute
                .initializer()
                .and_then(|initializer| initializer.value().ok())
            else {
                return true;
            };

            let expression = match value {
                AnyHtmlAttributeInitializer::HtmlAttributeSingleTextExpression(expression) => {
                    expression
                }
                // A single-expression Svelte template like `popover="{null}"` passes the
                // expression value directly instead of stringifying it.
                AnyHtmlAttributeInitializer::SvelteTemplateAttributeValue(template) => {
                    let mut elements = template.elements().iter();
                    match (elements.next(), elements.next()) {
                        (
                            Some(AnySvelteTemplateElement::HtmlAttributeSingleTextExpression(
                                expression,
                            )),
                            None,
                        ) => expression,
                        _ => return true,
                    }
                }
                _ => return true,
            };

            !expression
                .expression()
                .ok()
                .and_then(|expr| expr.string_value())
                .is_some_and(|value| is_nullish_expression(&value))
        }
        AnyHtmlAttribute::AnyVueDirective(directive) => {
            let initializer = match directive {
                AnyVueDirective::VueDirective(directive) => directive.initializer(),
                AnyVueDirective::VueVBindShorthandDirective(directive) => directive.initializer(),
                _ => None,
            };

            !initializer
                .and_then(|initializer| initializer.value().ok())
                .and_then(|value| value.as_html_string()?.inner_string_text().ok())
                .is_some_and(|value| is_nullish_expression(&value))
        }
        _ => true,
    }
}

fn is_nullish_expression(value: &str) -> bool {
    let mut trimmed = value.trim();

    while let Some(inner) = trimmed
        .strip_prefix('(')
        .and_then(|rest| rest.strip_suffix(')'))
    {
        let balanced = inner.bytes().try_fold(0usize, |depth, byte| match byte {
            b'(' => Some(depth + 1),
            b')' => depth.checked_sub(1),
            _ => Some(depth),
        });

        if balanced != Some(0) {
            break;
        }

        trimmed = inner.trim();
    }

    matches!(trimmed, "null" | "undefined")
}

// Only check the focus, keyboard and mouse event handler types.
const EVENT_HANDLER_TYPES: &[&str] = &["focus", "keyboard", "mouse"];

#[test]
fn test_order() {
    assert!(EVENT_HANDLER_TYPES.is_sorted());
}
