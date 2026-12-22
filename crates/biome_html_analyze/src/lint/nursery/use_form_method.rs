use biome_analyze::{
    Ast, Rule, RuleDiagnostic, RuleSource, context::RuleContext, declare_lint_rule,
};
use biome_console::markup;
use biome_diagnostics::Severity;
use biome_html_syntax::{
    AnyHtmlAttribute, AnyVueDirective, T, element_ext::AnyHtmlTagElement, inner_string_text,
};
use biome_rowan::{AstNode, TextRange};
use biome_rule_options::use_form_method::UseFormMethodOptions;

declare_lint_rule! {
    /// Require an explicit, valid `method` attribute on every `<form>` element.
    ///
    /// When `method` is missing or invalid, browsers default to `get`.
    /// This puts form data in the URL, where sensitive information can appear
    /// in browser history and server logs.
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```html,expect_diagnostic
    /// <form action="/login"></form>
    /// ```
    ///
    /// ```html,expect_diagnostic
    /// <form method="put"></form>
    /// ```
    ///
    /// ### Valid
    ///
    /// ```html
    /// <form action="/search" method="get"></form>
    /// <form action="/login" method="post"></form>
    /// <dialog><form method="dialog"></form></dialog>
    /// ```
    pub UseFormMethod {
        version: "2.6.12",
        name: "useFormMethod",
        language: "html",
        recommended: false,
        severity: Severity::Warning,
        sources: &[RuleSource::HtmlEslint("require-form-method").same()],
    }
}

pub enum State {
    Missing,
    MissingValue(TextRange),
    Invalid(TextRange),
}

impl Rule for UseFormMethod {
    type Query = Ast<AnyHtmlTagElement>;
    type State = State;
    type Signals = Option<Self::State>;
    type Options = UseFormMethodOptions;

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        let element = ctx.query();
        if element.tag_name_kind() != Some(T![form]) {
            return None;
        }

        let mut method = None;
        let mut has_spread = false;
        for attribute in element.attributes() {
            if method.is_none() && attribute.is_attribute_or_vue_binding("method") {
                method = Some(attribute);
                has_spread = false;
            } else if is_dynamic_spread(&attribute) {
                // A spread can supply the method or override an earlier value.
                has_spread = true;
            }
        }
        if has_spread {
            return None;
        }

        let Some(method) = method else {
            return Some(State::Missing);
        };
        let attribute = method.as_html_attribute()?;
        let Some(initializer) = attribute.initializer() else {
            return Some(State::MissingValue(attribute.range()));
        };
        let value = initializer.value().ok()?;
        let token = value.as_html_string()?.value_token().ok()?;
        let valid = if let Some(template) = token.text_trimmed().strip_prefix('`') {
            // Exclude Astro substitutions, keeping any quotes inside the template.
            value.as_static_value()?;
            is_valid_method(template.strip_suffix('`')?)
        } else {
            is_valid_method(&inner_string_text(&token))
        };
        (!valid).then(|| State::Invalid(attribute.range()))
    }

    fn diagnostic(ctx: &RuleContext<Self>, state: &Self::State) -> Option<RuleDiagnostic> {
        let range = match state {
            State::Missing => ctx.query().name().ok()?.range(),
            State::MissingValue(range) | State::Invalid(range) => *range,
        };
        Some(
            RuleDiagnostic::new(
                rule_category!(),
                range,
                match state {
                    State::Missing => markup! {
                        "This form is missing a "<Emphasis>"method"</Emphasis>" attribute."
                    },
                    State::MissingValue(_) => markup! {
                        "This "<Emphasis>"method"</Emphasis>" attribute has no value."
                    },
                    State::Invalid(_) => markup! {
                        "This form has an invalid "<Emphasis>"method"</Emphasis>" value."
                    },
                },
            )
            .note(markup! {
                "Browsers default to "<Emphasis>"get"</Emphasis>", which can expose form data in the URL."
            })
            .note(markup! {
                "Set "<Emphasis>"method"</Emphasis>" to "<Emphasis>"get"</Emphasis>", "<Emphasis>"post"</Emphasis>", or "<Emphasis>"dialog"</Emphasis>"."
            }),
        )
    }
}

fn is_valid_method(value: &str) -> bool {
    ["get", "post", "dialog"]
        .iter()
        .any(|method| value.eq_ignore_ascii_case(method))
}

fn is_dynamic_spread(attribute: &AnyHtmlAttribute) -> bool {
    match attribute {
        AnyHtmlAttribute::HtmlSpreadAttribute(_) => true,
        AnyHtmlAttribute::AnyVueDirective(AnyVueDirective::VueVBindShorthandDirective(_)) => {
            attribute.name().is_none()
        }
        AnyHtmlAttribute::AnyVueDirective(AnyVueDirective::VueDirective(directive)) => {
            directive.is_binding() && attribute.name().is_none()
        }
        _ => false,
    }
}
