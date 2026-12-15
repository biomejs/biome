#![expect(
    clippy::disallowed_methods,
    reason = "This rule compares CSS values that can span multiple tokens."
)]

use biome_analyze::{
    Ast, Rule, RuleDiagnostic, RuleSource, context::RuleContext, declare_lint_rule,
};
use biome_console::markup;
use biome_css_syntax::{
    AnyCssExpression, AnyCssFunction, CssFunction, CssLanguage, ScssInterpolation,
    ScssModuleMemberAccess, ScssVariable,
};
use biome_diagnostics::Severity;
use biome_rowan::AstNode;
use biome_rowan::AstSeparatedList;
use biome_rowan::SyntaxKindSet;
use biome_rule_options::no_invalid_direction_in_linear_gradient::NoInvalidDirectionInLinearGradientOptions;
use biome_string_case::StrLikeExtension;
use regex::Regex;
use std::sync::LazyLock;

use crate::utils::vendor_prefixed;

declare_lint_rule! {
    /// Disallow non-standard directions in linear gradients.
    ///
    /// A gradient direction must be either an angle with a unit, such as `45deg`, or a side or
    /// corner preceded by `to`, such as `to top` or `to bottom right`. Writing only `top` or a
    /// unitless number uses invalid or outdated syntax.
    ///
    /// A direction that contains a function call, such as `var(--direction)`, a Sass variable, an
    /// interpolation or a module member, such as `math.$pi`, isn't checked, because Biome doesn't
    /// evaluate it.
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```css,expect_diagnostic
    /// .foo { background: linear-gradient(top, #fff, #000); }
    /// ```
    ///
    /// ```css,expect_diagnostic
    /// .foo { background: linear-gradient(45, #fff, #000); }
    /// ```
    ///
    /// ### Valid
    ///
    /// ```css
    /// .foo { background: linear-gradient(to top, #fff, #000); }
    /// ```
    ///
    /// ```css
    /// .foo { background: linear-gradient(45deg, #fff, #000); }
    /// ```
    ///
    pub NoInvalidDirectionInLinearGradient {
        version: "1.9.0",
        name: "noInvalidDirectionInLinearGradient",
        language: "css",
        recommended: true,
        severity: Severity::Error,
        sources: &[RuleSource::Stylelint("function-linear-gradient-no-nonstandard-direction").same()],
    }
}

// It is necessary to find case-insensitive string.
// Also Check if 'in' is a word boundary.
// For examples,`to top in srgb` is valid but `to top insrgb` is not valid.
pub static IN_KEYWORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\bin\b").unwrap());

// This regex checks if a string consists of a number immediately followed by a unit, with no space between them.
// For examples, `45deg`, `45grad` is valid but `45 deg`, `45de` is not valid.
pub static ANGLE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[\d.]+(?:deg|grad|rad|turn)$").unwrap());

// This need for capture `side-or-corner` keyword from linear-gradient function.
// Ensure starts `side-or-corner` keyword `to` and ends with the keyword `side-or-corner`.
pub static DIRECTION_WITHOUT_TO: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(r"(?i)^({0})(?: ({0}))?$", "top|left|bottom|right")).unwrap()
});

impl Rule for NoInvalidDirectionInLinearGradient {
    type Query = Ast<CssFunction>;
    type State = AnyCssExpression;
    type Signals = Option<Self::State>;
    type Options = NoInvalidDirectionInLinearGradientOptions;

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        let node = ctx.query();
        let node_name = node.name().ok()?.to_trimmed_text();
        let linear_gradient_property = [
            "linear-gradient",
            "-webkit-linear-gradient",
            "-moz-linear-gradient",
            "-o-linear-gradient",
            "-ms-linear-gradient",
        ];
        if !linear_gradient_property.contains(&node_name.to_ascii_lowercase_cow().as_ref()) {
            return None;
        }
        let arguments = node.items();
        let first_expression = arguments.first()?.ok()?;
        if has_dynamic_value(&first_expression) {
            return None;
        }
        let first_expression_text = first_expression.to_trimmed_text();
        if IN_KEYWORD.is_match(&first_expression_text) {
            return None;
        }
        if let Some(first_byte) = first_expression_text.bytes().next()
            && first_byte.is_ascii_digit()
        {
            if ANGLE.is_match(&first_expression_text) {
                return None;
            }
            return Some(first_expression);
        }
        let direction_property = ["top", "left", "bottom", "right"];
        if !direction_property.iter().any(|&keyword| {
            first_expression_text
                .to_ascii_lowercase_cow()
                .contains(keyword)
        }) {
            return None;
        }
        let has_prefix = vendor_prefixed(&node_name);
        if !is_standdard_direction(&first_expression_text, has_prefix) {
            return Some(first_expression);
        }
        None
    }

    fn diagnostic(ctx: &RuleContext<Self>, node: &Self::State) -> Option<RuleDiagnostic> {
        let span = node.range();
        let has_prefix = vendor_prefixed(&ctx.query().name().ok()?.to_trimmed_text());
        Some(
            RuleDiagnostic::new(
                rule_category!(),
                span,
                markup! {
                    "Unexpected nonstandard direction"
                },
            )
            .note(markup! {
                "Browsers ignore a declaration that contains a direction they do not recognize, so the gradient is not applied."
            })
            .note(
                if has_prefix {
                    markup! {
                        "Use a direction that follows the syntax, such as an angle or a side or corner keyword like "<Emphasis>"top"</Emphasis>" or "<Emphasis>"bottom right"</Emphasis>"."
                    }
                } else {
                    markup! {
                        "Use a direction that follows the syntax, such as an angle or a keyword starting with "<Emphasis>"to"</Emphasis>"."
                    }
                }
            )
            .note(markup! {
                "See "<Hyperlink href="https://developer.mozilla.org/en-US/docs/Web/CSS/gradient/linear-gradient">"MDN web docs"</Hyperlink>" for more details."
            }),
        )
    }
}

const DYNAMIC_KINDS: SyntaxKindSet<CssLanguage> = AnyCssFunction::KIND_SET
    .union(ScssVariable::KIND_SET)
    .union(ScssInterpolation::KIND_SET)
    .union(ScssModuleMemberAccess::KIND_SET);

/// Whether the expression contains a CSS or Sass function call, a Sass variable, an interpolation
/// or a module member, such as `var(--dir)`, `$side`, `#{$dir}` or `math.$pi`. The rule doesn't
/// evaluate these, so it can't check the direction.
fn has_dynamic_value(expression: &AnyCssExpression) -> bool {
    expression
        .syntax()
        .descendants()
        .skip(1)
        .any(|node| DYNAMIC_KINDS.matches(node.kind()))
}

fn is_standdard_direction(direction: &str, has_prefix: bool) -> bool {
    let matches = match (has_prefix, direction.starts_with("to ")) {
        (true, false) => DIRECTION_WITHOUT_TO.captures(direction),
        (false, true) => DIRECTION_WITHOUT_TO.captures(&direction[3..]),
        _ => None,
    };
    if let Some(matches) = matches {
        match (matches.get(1), matches.get(2)) {
            (Some(_), None) => {
                return true;
            }
            (Some(first_direction), Some(second_direction)) => {
                if first_direction.as_str() != second_direction.as_str() {
                    return true;
                }
            }
            _ => return true,
        }
    }
    false
}
