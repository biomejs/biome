use crate::services::semantic::Semantic;
use biome_analyze::{Rule, RuleDiagnostic, RuleSource, context::RuleContext, declare_lint_rule};
use biome_console::markup;
use biome_diagnostics::Severity;
use biome_js_semantic::SemanticModel;
use biome_js_syntax::{
    AnyJsxAttribute, AnyJsxAttributeName, JsSyntaxKind, JsxAttribute, inner_string_text,
    jsx_ext::AnyJsxElement, static_value::StaticValue, unescape_js_string,
};
use biome_rowan::{AstNode, TextRange};
use biome_rule_options::use_svg_view_box::UseSvgViewBoxOptions;

declare_lint_rule! {
    /// Require a non-empty `viewBox` attribute on `<svg>` elements.
    ///
    /// The [`viewBox` attribute](https://developer.mozilla.org/en-US/docs/Web/SVG/Reference/Attribute/viewBox)
    /// defines the area of the drawing that fits inside the SVG. Without it, resizing
    /// the element can crop the drawing or leave extra space around it.
    ///
    /// The rule skips custom components and dynamic values. A spread can supply
    /// or override `viewBox`, so the rule only checks a value after the last spread.
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```jsx,expect_diagnostic
    /// <svg width="24" height="24" />
    /// ```
    ///
    /// ```jsx,expect_diagnostic
    /// <svg {...props} viewBox="" />
    /// ```
    ///
    /// ### Valid
    ///
    /// ```jsx
    /// <>
    ///     <svg viewBox="0 0 24 24">
    ///         <circle cx="12" cy="12" r="10" />
    ///     </svg>
    ///     <svg viewBox={bounds} />
    ///     <svg {...props} />
    /// </>
    /// ```
    pub UseSvgViewBox {
        version: "2.6.12",
        name: "useSvgViewBox",
        language: "jsx",
        recommended: false,
        severity: Severity::Warning,
        sources: &[RuleSource::HtmlEslint("svg-require-viewbox").inspired()],
    }
}

pub enum Problem {
    Missing,
    Empty(TextRange),
    NonString(TextRange),
}

impl Rule for UseSvgViewBox {
    type Query = Semantic<AnyJsxElement>;
    type State = Problem;
    type Signals = Option<Self::State>;
    type Options = UseSvgViewBoxOptions;

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        let element = ctx.query();
        if !element.matches_name("svg").ok()? {
            return None;
        }

        // The last explicit value wins unless a later spread can override it.
        for prop in element.attributes().into_iter().rev() {
            let attribute = match prop {
                AnyJsxAttribute::JsxSpreadAttribute(_) | AnyJsxAttribute::JsMetavariable(_) => {
                    return None;
                }
                AnyJsxAttribute::JsxShorthandAttribute(shorthand) => {
                    if shorthand
                        .expression()
                        .ok()?
                        .as_js_reference_identifier()
                        .is_some_and(|name| name.has_name("viewBox"))
                    {
                        return None;
                    }
                    continue;
                }
                AnyJsxAttribute::JsxAttribute(attribute) => attribute,
            };
            let AnyJsxAttributeName::JsxName(name) = attribute.name().ok()? else {
                continue;
            };
            if name.value_token().ok()?.text_trimmed() == "viewBox" {
                return check_view_box(&attribute, ctx.model());
            }
        }

        Some(Problem::Missing)
    }

    fn diagnostic(ctx: &RuleContext<Self>, problem: &Self::State) -> Option<RuleDiagnostic> {
        let range = match problem {
            Problem::Missing => ctx.query().name().ok()?.range(),
            Problem::Empty(range) | Problem::NonString(range) => *range,
        };

        Some(
            RuleDiagnostic::new(
                rule_category!(),
                range,
                match problem {
                    Problem::Missing => markup! {
                        "This "<Emphasis>"<svg>"</Emphasis>" element is missing a "<Emphasis>"viewBox"</Emphasis>" attribute."
                    },
                    Problem::Empty(_) => markup! {
                        "This "<Emphasis>"viewBox"</Emphasis>" attribute is empty."
                    },
                    Problem::NonString(_) => markup! {
                        "This "<Emphasis>"viewBox"</Emphasis>" attribute needs a string value."
                    },
                },
            )
            .note("Without a viewBox, the drawing may be cropped when the SVG is resized.")
            .note(markup! {
                "Set "<Emphasis>"viewBox"</Emphasis>" to the drawing's minimum x and y coordinates, width, and height, for example "<Emphasis>"viewBox=\"0 0 24 24\""</Emphasis>"."
            }),
        )
    }
}

fn check_view_box(attribute: &JsxAttribute, model: &SemanticModel) -> Option<Problem> {
    let Some(initializer) = attribute.initializer() else {
        return Some(Problem::Empty(attribute.range()));
    };
    let value = initializer.value().ok()?;
    let value = if let Some(expression) = value.as_jsx_expression_attribute_value() {
        let expression = expression.expression().ok()?.inner_expression()?;
        if let Some(unary) = expression.as_js_unary_expression()
            && unary.is_void().ok()?
        {
            return Some(Problem::NonString(attribute.range()));
        }
        if expression
            .as_js_template_expression()
            .is_some_and(|template| template.tag().is_some())
        {
            return None;
        }
        let value = expression.as_static_value()?;
        if let Some(reference) = expression.as_js_reference_identifier()
            && model.binding(&reference).is_some()
        {
            return None;
        }
        value
    } else {
        value.as_static_value()?
    };

    let empty = match value {
        StaticValue::EmptyString(_) => true,
        StaticValue::String(token) => {
            let text = inner_string_text(&token);
            // JSX quotes preserve backslashes. Avoid decoding possible legacy
            // octal escapes, which unescape_js_string doesn't support.
            if token.kind() == JsSyntaxKind::JSX_STRING_LITERAL || text.contains("\\0") {
                text.trim().is_empty()
            } else {
                unescape_js_string(text).trim().is_empty()
            }
        }
        _ => return Some(Problem::NonString(attribute.range())),
    };
    empty.then(|| Problem::Empty(attribute.range()))
}
