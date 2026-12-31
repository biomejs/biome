use biome_analyze::{
    Ast, Rule, RuleDiagnostic, RuleSource, context::RuleContext, declare_lint_rule,
};
use biome_console::markup;
use biome_diagnostics::Severity;
use biome_js_syntax::{
    inner_string_text, jsx_ext::AnyJsxElement, static_value::StaticValue, unescape_js_string,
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
    /// ```jsx,expect_diagnostic
    /// <form action="/login"></form>
    /// ```
    ///
    /// ```jsx,expect_diagnostic
    /// <form method="put"></form>
    /// ```
    ///
    /// ### Valid
    ///
    /// ```jsx
    /// <>
    ///     <form action="/search" method="get" />
    ///     <form action="/login" method="post" />
    ///     <dialog><form method="dialog" /></dialog>
    /// </>
    /// ```
    pub UseFormMethod {
        version: "2.6.12",
        name: "useFormMethod",
        language: "jsx",
        recommended: false,
        severity: Severity::Warning,
        sources: &[RuleSource::HtmlEslint("require-form-method").inspired()],
    }
}

pub enum State {
    Missing,
    MissingValue(TextRange),
    Invalid(TextRange),
}

impl Rule for UseFormMethod {
    type Query = Ast<AnyJsxElement>;
    type State = State;
    type Signals = Option<Self::State>;
    type Options = UseFormMethodOptions;

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        let element = ctx.query();
        if !element.matches_name("form").ok()? {
            return None;
        }

        let Some(method) = element.find_attribute_by_name("method") else {
            return (!element.has_spread_prop() && !element.has_shorthand_attribute("method"))
                .then_some(State::Missing);
        };
        if element.has_trailing_spread_prop(&method) {
            return None;
        }
        let Some(initializer) = method.initializer() else {
            return Some(State::MissingValue(method.range()));
        };
        let value = initializer.value().ok()?;
        let valid = if let Some(expression) = value.as_jsx_expression_attribute_value() {
            let expression = expression.expression().ok()?.inner_expression()?;
            if let Some(template) = expression.as_js_template_expression()
                && template.tag().is_some()
            {
                return None;
            }
            match expression.as_static_value()? {
                StaticValue::String(token) => {
                    let text = inner_string_text(&token);
                    // The string decoder doesn't support legacy octal escapes.
                    if text.contains("\\0") {
                        return None;
                    }
                    is_valid_method(&unescape_js_string(text))
                }
                // A local binding can shadow `undefined`.
                StaticValue::Undefined(_) => return None,
                _ => false,
            }
        } else {
            let value = value.as_static_value()?;
            if value.text().contains("&#") {
                return None;
            }
            is_valid_method(value.text())
        };
        (!valid).then(|| State::Invalid(method.range()))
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
