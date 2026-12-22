use crate::{
    JsRuleAction,
    services::semantic::Semantic,
    utils::{resolve_constant, same_reference::string_value},
};
use biome_analyze::{
    FixKind, Rule, RuleDiagnostic, RuleSource, context::RuleContext, declare_lint_rule,
};
use biome_console::markup;
use biome_js_factory::make;
use biome_js_syntax::{
    AnyJsExpression, JsArrayElementList, JsSpread, T, inner_string_text, static_value::StaticValue,
};
use biome_rowan::{AstNode, AstSeparatedList, BatchMutationExt};
use biome_rule_options::no_mismatched_array_spread_fallback::NoMismatchedArraySpreadFallbackOptions;

declare_lint_rule! {
    /// Use an empty value of the same type as the other branch when spreading a conditional expression into an array.
    ///
    /// Both `[]` and `""` add no elements when spread into an array. Matching the
    /// two branches makes it clear whether the spread adds array elements or
    /// characters from a string.
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```js,expect_diagnostic
    /// const items = [...(enabled ? [item] : "")];
    /// ```
    ///
    /// ```js,expect_diagnostic
    /// const letters = [...(enabled ? [] : "abc")];
    /// ```
    ///
    /// ### Valid
    ///
    /// ```js
    /// const items = [...(enabled ? [item] : [])];
    /// const letters = [...(enabled ? "" : "abc")];
    /// ```
    pub NoMismatchedArraySpreadFallback {
        version: "2.6.12",
        name: "noMismatchedArraySpreadFallback",
        language: "js",
        recommended: false,
        sources: &[RuleSource::EslintUnicorn("consistent-empty-array-spread").same()],
        // Arrays and strings can have different custom iterators.
        fix_kind: FixKind::Unsafe,
    }
}

impl Rule for NoMismatchedArraySpreadFallback {
    type Query = Semantic<JsSpread>;
    type State = AnyJsExpression;
    type Signals = Option<Self::State>;
    type Options = NoMismatchedArraySpreadFallbackOptions;

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        let spread = ctx.query();
        spread.parent::<JsArrayElementList>()?;
        let argument = spread.argument().ok()?.omit_parentheses();
        let conditional = argument.as_js_conditional_expression()?;
        let consequent = conditional.consequent().ok()?.omit_parentheses();
        let alternate = conditional.alternate().ok()?.omit_parentheses();

        for (string, array) in [(&consequent, &alternate), (&alternate, &consequent)] {
            // Prefer replacing the string when both literals are empty.
            if is_empty_string(string) {
                resolve_constant(array.clone(), ctx.model())?.as_js_array_expression()?;
                return Some(string.clone());
            }
            if array
                .as_js_array_expression()
                .is_some_and(|array| array.elements().is_empty())
            {
                static_string(&resolve_constant(string.clone(), ctx.model())?)?;
                return Some(array.clone());
            }
        }
        None
    }

    fn diagnostic(_ctx: &RuleContext<Self>, fallback: &Self::State) -> Option<RuleDiagnostic> {
        Some(
            RuleDiagnostic::new(
                rule_category!(),
                fallback.range(),
                if fallback.as_js_array_expression().is_some() {
                    markup! { "This branch uses an empty array, but the other branch is a string." }
                } else {
                    markup! { "This branch uses an empty string, but the other branch is an array." }
                },
            )
            .note(markup! {
                "Using the same type in both branches makes it clear whether the spread adds array elements or characters."
            }),
        )
    }

    fn action(ctx: &RuleContext<Self>, fallback: &Self::State) -> Option<JsRuleAction> {
        if fallback.syntax().has_inner_comments() {
            return None;
        }

        let replace_array = fallback.as_js_array_expression().is_some();
        let replacement = if replace_array {
            AnyJsExpression::AnyJsLiteralExpression(
                make::js_string_literal_expression(if ctx.preferred_quote().is_double() {
                    make::js_string_literal("")
                } else {
                    make::js_string_literal_single_quotes("")
                })
                .into(),
            )
        } else {
            make::js_array_expression(
                make::token(T!['[']),
                make::js_array_element_list([], []),
                make::token(T![']']),
            )
            .into()
        };
        let mut mutation = ctx.root().begin();
        mutation.replace_node(fallback.clone(), replacement);
        Some(JsRuleAction::new(
            ctx.metadata().action_category(ctx.category(), ctx.group()),
            ctx.metadata().applicability(),
            if replace_array {
                markup! { "Use an empty string." }
            } else {
                markup! { "Use an empty array." }
            },
            mutation,
        ))
    }
}

fn static_string(expression: &AnyJsExpression) -> Option<StaticValue> {
    if expression
        .as_js_template_expression()
        .is_some_and(|template| template.tag().is_some())
    {
        return None;
    }
    let value = expression.as_static_value()?;
    value.as_string_constant()?;
    Some(value)
}

fn is_empty_string(expression: &AnyJsExpression) -> bool {
    match static_string(expression) {
        Some(StaticValue::EmptyString(_)) => true,
        Some(StaticValue::String(token)) => {
            let text = inner_string_text(&token);
            text.is_empty()
                || (text.starts_with('\\') && string_value(text).is_some_and(|s| s.is_empty()))
        }
        _ => false,
    }
}
