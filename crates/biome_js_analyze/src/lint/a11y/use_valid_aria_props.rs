use std::str::FromStr;

use crate::JsRuleAction;
use biome_analyze::context::RuleContext;
use biome_analyze::{Ast, FixKind, Rule, RuleDiagnostic, RuleSource, declare_lint_rule};
use biome_aria_metadata::AriaAttribute;
use biome_console::markup;
use biome_diagnostics::Severity;
use biome_js_factory::make;
use biome_js_syntax::JsxAttribute;
use biome_js_syntax::jsx_ext::AnyJsxElement;
use biome_rowan::{AstNode, AstNodeList, BatchMutationExt};
use biome_rule_options::use_valid_aria_props::UseValidAriaPropsOptions;

declare_lint_rule! {
    /// Disallow unknown `aria-*` attributes.
    ///
    /// ARIA (Accessible Rich Internet Applications) attributes describe an element to assistive
    /// technologies. Browsers ignore misspelled or unknown ARIA attributes, so users may not
    /// receive the element's intended name, state, or other accessibility information.
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```jsx, expect_diagnostic
    /// <input className="" aria-labell="" />
    /// ```
    ///
    /// ```jsx,expect_diagnostic
    /// <div aria-lorem="foobar" />;
    /// ```
    ///
    /// ### Valid
    ///
    /// ```jsx
    /// <input aria-label="Search" />
    /// ```
    ///
    /// ## Fix
    ///
    /// The unsafe fix renames the attribute when its name is one typo away from a single valid
    /// attribute, for example `aria-labeledby` becomes `aria-labelledby`. The fix removes the
    /// attribute in these cases:
    ///
    /// - no valid name is close enough
    /// - several valid names are equally close
    /// - the element already has the attribute with the valid name
    ///
    /// ## Accessibility guidelines
    /// - [WCAG 4.1.2](https://www.w3.org/WAI/WCAG21/Understanding/name-role-value)
    pub UseValidAriaProps {
        version: "1.0.0",
        name: "useValidAriaProps",
        language: "jsx",
        sources: &[
            RuleSource::EslintJsxA11y("aria-props").same(),
            RuleSource::EslintAstro("jsx-a11y/aria-props").same(),
        ],
        recommended: true,
        severity: Severity::Error,
        fix_kind: FixKind::Unsafe,
    }
}

impl Rule for UseValidAriaProps {
    type Query = Ast<AnyJsxElement>;
    type State = JsxAttribute;
    type Signals = Box<[Self::State]>;
    type Options = UseValidAriaPropsOptions;

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        let node = ctx.query();

        // check attributes that belong only to HTML elements
        if node.is_element() {
            let attributes: Vec<_> = node
                .attributes()
                .iter()
                .filter_map(|attribute| {
                    let attribute = attribute.as_jsx_attribute()?;
                    let attribute_name =
                        attribute.name().ok()?.as_jsx_name()?.value_token().ok()?;
                    if attribute_name.text_trimmed().starts_with("aria-")
                        && AriaAttribute::from_str(attribute_name.text_trimmed()).is_err()
                    {
                        Some(attribute.clone())
                    } else {
                        None
                    }
                })
                .collect();
            attributes
        } else {
            Vec::new()
        }
        .into_boxed_slice()
    }

    fn diagnostic(ctx: &RuleContext<Self>, attribute: &Self::State) -> Option<RuleDiagnostic> {
        let node = ctx.query();
        let attribute_name = attribute.name().ok()?.as_jsx_name()?.value_token().ok()?;
        Some(RuleDiagnostic::new(
            rule_category!(),
            node.range(),
            markup! {
                "The element contains invalid ARIA attribute(s)"
            },
        ).detail(
            attribute.range(),
            markup! {
                    <Emphasis>{attribute_name.text_trimmed()}</Emphasis>" is not a valid ARIA attribute."
                },
        ).note(markup! {
            "Assistive technologies ignore ARIA attributes that do not exist, so the attribute has no effect. It is often a typo."
        }))
    }

    fn action(ctx: &RuleContext<Self>, attribute: &Self::State) -> Option<JsRuleAction> {
        let mut mutation = ctx.root().begin();

        let name_token = attribute.name().ok()?.as_jsx_name()?.value_token().ok()?;
        if let Some(suggestion) = AriaAttribute::from_misspelled_name(name_token.text_trimmed())
            && ctx
                .query()
                .find_attribute_by_name(suggestion.as_str())
                .is_none()
        {
            mutation
                .replace_token_transfer_trivia(name_token, make::jsx_ident(suggestion.as_str()));
            return Some(JsRuleAction::new(
                ctx.metadata().action_category(ctx.category(), ctx.group()),
                ctx.metadata().applicability(),
                markup! { "Rename the attribute to "<Emphasis>{suggestion.as_str()}</Emphasis>"." }
                    .to_owned(),
                mutation,
            ));
        }

        mutation.remove_node(attribute.clone());

        Some(JsRuleAction::new(
            ctx.metadata().action_category(ctx.category(), ctx.group()),
            ctx.metadata().applicability(),

                markup! { "Remove the invalid "<Emphasis>"aria-*"</Emphasis>" attribute.
                Check the list of all "<Hyperlink href="https://developer.mozilla.org/en-US/docs/web/Accessibility/ARIA/Attributes#aria_attribute_types">"valid"</Hyperlink>" aria-* attributes." }
                    .to_owned(),
            mutation,
        ))
    }
}
