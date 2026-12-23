use std::str::FromStr;

use biome_analyze::{
    Ast, FixKind, Rule, RuleDiagnostic, RuleSource, context::RuleContext, declare_lint_rule,
};
use biome_aria_metadata::AriaAttribute;
use biome_console::markup;
use biome_diagnostics::Severity;
use biome_html_syntax::{
    AnyHtmlAttribute, AnyVueDirective, HtmlSyntaxToken, element_ext::AnyHtmlTagElement,
};
use biome_rowan::{AstNode, BatchMutationExt, TokenText};
use biome_rule_options::use_valid_aria_props::UseValidAriaPropsOptions;
use biome_string_case::StrLikeExtension;

use crate::HtmlRuleAction;

declare_lint_rule! {
    /// Disallow unknown `aria-*` attributes.
    ///
    /// ARIA (Accessible Rich Internet Applications) attributes describe an element to assistive
    /// technologies. Browsers ignore misspelled or unknown ARIA attributes, so users may not
    /// receive the intended name, state, or other accessibility information.
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```html,expect_diagnostic
    /// <input type="text" aria-labell="" />
    /// ```
    ///
    /// ```html,expect_diagnostic
    /// <div aria-lorem="foobar"></div>
    /// ```
    ///
    /// ### Valid
    ///
    /// ```html
    /// <input type="text" aria-label="Enter your name" />
    /// <div aria-hidden="true"></div>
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
    /// - the attribute is a Vue binding without a value, such as `:aria-labell`, because its name
    ///   also selects the variable to read
    ///
    /// ## Accessibility guidelines
    /// - [WCAG 4.1.2](https://www.w3.org/WAI/WCAG21/Understanding/name-role-value)
    pub UseValidAriaProps {
        version: "2.5.0",
        name: "useValidAriaProps",
        language: "html",
        sources: &[RuleSource::EslintJsxA11y("aria-props").inspired()],
        recommended: true,
        severity: Severity::Error,
        fix_kind: FixKind::Unsafe,
    }
}

impl Rule for UseValidAriaProps {
    type Query = Ast<AnyHtmlAttribute>;
    type State = ();
    type Signals = Option<Self::State>;
    type Options = UseValidAriaPropsOptions;

    fn run(ctx: &RuleContext<Self>) -> Option<Self::State> {
        let attr = ctx.query();
        let name = extract_attribute_name(attr)?;
        let name_lower = name.to_ascii_lowercase_cow();
        if name_lower.starts_with("aria-") && AriaAttribute::from_str(&name_lower).is_err() {
            Some(())
        } else {
            None
        }
    }

    fn diagnostic(ctx: &RuleContext<Self>, _state: &Self::State) -> Option<RuleDiagnostic> {
        let attr = ctx.query();
        let name = extract_attribute_name(attr)?;
        Some(
            RuleDiagnostic::new(
                rule_category!(),
                attr.range(),
                markup! {
                    "The element contains an invalid ARIA attribute."
                },
            )
            .detail(
                attr.range(),
                markup! {
                    <Emphasis>{name.text()}</Emphasis>" is not a valid ARIA attribute."
                },
            ),
        )
    }

    fn action(ctx: &RuleContext<Self>, _state: &Self::State) -> Option<HtmlRuleAction> {
        let attr = ctx.query();
        let mut mutation = ctx.root().begin();

        let name_token = attribute_name_token(attr)?;
        let name_lower = name_token.text_trimmed().to_ascii_lowercase_cow();
        if !is_vue_same_name_shorthand(attr)
            && let Some(suggestion) = AriaAttribute::from_misspelled_name(&name_lower)
            && attr
                .syntax()
                .ancestors()
                .find_map(AnyHtmlTagElement::cast)
                .is_some_and(|element| {
                    element
                        .find_attribute_or_vue_binding(suggestion.as_str())
                        .is_none()
                })
        {
            let new_token =
                HtmlSyntaxToken::new_detached(name_token.kind(), suggestion.as_str(), [], []);
            mutation.replace_token_transfer_trivia(name_token, new_token);
            return Some(HtmlRuleAction::new(
                ctx.metadata().action_category(ctx.category(), ctx.group()),
                ctx.metadata().applicability(),
                markup! { "Rename the attribute to "<Emphasis>{suggestion.as_str()}</Emphasis>"." }
                    .to_owned(),
                mutation,
            ));
        }

        mutation.remove_node(attr.clone());
        Some(HtmlRuleAction::new(
            ctx.metadata().action_category(ctx.category(), ctx.group()),
            ctx.metadata().applicability(),
            markup! { "Remove the invalid "<Emphasis>"aria-*"</Emphasis>" attribute.
                Check the list of all "<Hyperlink href="https://developer.mozilla.org/en-US/docs/web/Accessibility/ARIA/Attributes#aria_attribute_types">"valid"</Hyperlink>" aria-* attributes." }
                .to_owned(),
            mutation,
        ))
    }
}

fn extract_attribute_name(attr: &AnyHtmlAttribute) -> Option<TokenText> {
    Some(attribute_name_token(attr)?.token_text_trimmed())
}

/// Returns whether `attr` is a Vue binding without a value, such as `:id`.
///
/// Vue derives the bound variable from the argument, so renaming the argument
/// also changes the value.
fn is_vue_same_name_shorthand(attr: &AnyHtmlAttribute) -> bool {
    match attr {
        AnyHtmlAttribute::AnyVueDirective(AnyVueDirective::VueVBindShorthandDirective(d)) => {
            d.initializer().is_none()
        }
        AnyHtmlAttribute::AnyVueDirective(AnyVueDirective::VueDirective(d)) => {
            d.is_binding() && d.initializer().is_none()
        }
        _ => false,
    }
}

fn attribute_name_token(attr: &AnyHtmlAttribute) -> Option<HtmlSyntaxToken> {
    match attr {
        AnyHtmlAttribute::HtmlAttribute(a) => a.name().ok()?.value_token().ok(),
        AnyHtmlAttribute::AnyVueDirective(vue) => match vue {
            AnyVueDirective::VueVBindShorthandDirective(d) => d
                .arg()
                .ok()?
                .arg()?
                .as_vue_static_argument()?
                .name_token()
                .ok(),
            AnyVueDirective::VueDirective(d) => {
                if !d.is_binding() {
                    return None;
                }
                d.arg()?.arg()?.as_vue_static_argument()?.name_token().ok()
            }
            _ => None,
        },
        _ => None,
    }
}
