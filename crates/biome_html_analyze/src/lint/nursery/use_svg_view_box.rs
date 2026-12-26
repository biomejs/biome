use biome_analyze::{
    Ast, Rule, RuleDiagnostic, RuleSource, context::RuleContext, declare_lint_rule,
};
use biome_console::markup;
use biome_diagnostics::Severity;
use biome_html_syntax::{T, element_ext::AnyHtmlTagElement};
use biome_rowan::{AstNode, TextRange};
use biome_rule_options::use_svg_view_box::UseSvgViewBoxOptions;

declare_lint_rule! {
    /// Require a non-empty `viewBox` attribute on `<svg>` elements.
    ///
    /// The [`viewBox` attribute](https://developer.mozilla.org/en-US/docs/Web/SVG/Reference/Attribute/viewBox)
    /// defines the area of the drawing that fits inside the SVG. Without it, resizing
    /// the element can crop the drawing or leave extra space around it.
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```html,expect_diagnostic
    /// <svg width="24" height="24"></svg>
    /// ```
    ///
    /// ```html,expect_diagnostic
    /// <svg viewBox=""></svg>
    /// ```
    ///
    /// ### Valid
    ///
    /// ```html
    /// <svg viewBox="0 0 24 24">
    ///     <circle cx="12" cy="12" r="10" />
    /// </svg>
    /// ```
    pub UseSvgViewBox {
        version: "2.6.12",
        name: "useSvgViewBox",
        language: "html",
        recommended: false,
        severity: Severity::Warning,
        sources: &[RuleSource::HtmlEslint("svg-require-viewbox").same()],
    }
}

pub enum Problem {
    Missing,
    Empty(TextRange),
}

impl Rule for UseSvgViewBox {
    type Query = Ast<AnyHtmlTagElement>;
    type State = Problem;
    type Signals = Option<Self::State>;
    type Options = UseSvgViewBoxOptions;

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        let element = ctx.query();
        if element.tag_name_kind() != Some(T![svg]) {
            return None;
        }

        let Some(attribute) = element.find_attribute_or_vue_binding("viewBox") else {
            return (!element.has_dynamic_spread()).then_some(Problem::Missing);
        };
        if let Some(initializer) = attribute.as_html_attribute()?.initializer() {
            let value = initializer.value().ok()?;
            let text = value.as_html_string()?.inner_string_text().ok()?;
            if !text.trim().is_empty() {
                return None;
            }
        }

        (!element.has_trailing_dynamic_spread(&attribute))
            .then(|| Problem::Empty(attribute.range()))
    }

    fn diagnostic(ctx: &RuleContext<Self>, problem: &Self::State) -> Option<RuleDiagnostic> {
        let range = match problem {
            Problem::Missing => ctx.query().name().ok()?.range(),
            Problem::Empty(range) => *range,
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
                },
            )
            .note("Without a viewBox, the drawing may be cropped when the SVG is resized.")
            .note(markup! {
                "Set "<Emphasis>"viewBox"</Emphasis>" to the drawing's minimum x and y coordinates, width, and height, for example "<Emphasis>"viewBox=\"0 0 24 24\""</Emphasis>"."
            }),
        )
    }
}
