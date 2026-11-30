use biome_analyze::{Rule, RuleDiagnostic, RuleSource, context::RuleContext, declare_lint_rule};
use biome_console::markup;
use biome_js_semantic::SemanticModel;
use biome_js_syntax::{
    AnyJsCallArgument, AnyJsExpression, JsCallArguments, JsCallExpression, JsNewExpression,
    JsNewOrCallExpression, JsRegexLiteralExpression, global_identifier, inner_string_text,
    static_value::StaticValue,
};
use biome_rowan::{AstNode, AstSeparatedList, TextRange, TextSize, declare_node_union};
use biome_rule_options::use_named_capture_group::UseNamedCaptureGroupOptions;

use crate::services::semantic::Semantic;
use crate::utils::same_reference::string_value;

declare_lint_rule! {
    /// Enforce using named capture groups in regular expression.
    ///
    /// Numbered capture groups like `(...)` can be difficult to work with,
    /// as they are matched by their position and not by a descriptive name.
    /// Named capture groups (`(?<name>...)`) associate a descriptive name
    /// with each match, making the regular expression more readable and
    /// its intent clearer.
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```js,expect_diagnostic
    /// /(ba[rz])/;
    /// ```
    ///
    /// ```js,expect_diagnostic
    /// /([0-9]{4})/;
    /// ```
    ///
    /// ```js,expect_diagnostic
    /// /(?:ab)(cd)/;
    /// ```
    ///
    /// ```js,expect_diagnostic
    /// new RegExp("(foo)");
    /// ```
    ///
    /// ```js,expect_diagnostic
    /// RegExp("(foo)");
    /// ```
    ///
    /// ### Valid
    ///
    /// ```js
    /// /(?<id>ba[rz])/;
    /// /(?:ba[rz])/;
    /// /ba[rz]/;
    /// /(?<year>[0-9]{4})-(?<month>[0-9]{2})/;
    /// new RegExp("(?<id>foo)");
    /// new RegExp(pattern);
    /// ```
    ///
    pub UseNamedCaptureGroup {
        version: "2.4.5",
        name: "useNamedCaptureGroup",
        language: "js",
        sources: &[RuleSource::Eslint("prefer-named-capture-group").same()],
        recommended: false,
    }
}

declare_node_union! {
    pub AnyUseNamedCaptureGroupQuery =
        JsCallExpression
        | JsNewExpression
        | JsRegexLiteralExpression
}

impl Rule for UseNamedCaptureGroup {
    type Query = Semantic<AnyUseNamedCaptureGroupQuery>;
    type State = TextRange;
    type Signals = Box<[Self::State]>;
    type Options = UseNamedCaptureGroupOptions;

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        let node = ctx.query();
        match node {
            AnyUseNamedCaptureGroupQuery::JsRegexLiteralExpression(regex) => {
                run_regex_literal(regex)
            }
            AnyUseNamedCaptureGroupQuery::JsNewExpression(node) => run_regexp_constructor(
                &JsNewOrCallExpression::from(node.clone()),
                ctx.model(),
            ),
            AnyUseNamedCaptureGroupQuery::JsCallExpression(node) => run_regexp_constructor(
                &JsNewOrCallExpression::from(node.clone()),
                ctx.model(),
            ),
        }
    }

    fn diagnostic(_: &RuleContext<Self>, state: &Self::State) -> Option<RuleDiagnostic> {
        Some(
            RuleDiagnostic::new(
                rule_category!(),
                state,
                markup! {
                    "Capture group is not named."
                },
            )
            .note(markup! {
                "Named capture groups improve readability by associating a descriptive name with each match. Use "<Emphasis>"(?<name>...)"</Emphasis>" instead of "<Emphasis>"(...)"</Emphasis>"."
            }),
        )
    }
}

/// Find byte offsets of unnamed capture groups in a regex pattern.
///
/// Returns a list of byte offsets (relative to pattern start) for each
/// unnamed capture group `(` found.
fn find_unnamed_capture_groups(pattern: &str) -> Vec<u32> {
    let mut result = Vec::new();
    let mut bytes = pattern.as_bytes().iter().enumerate().peekable();
    while let Some((i, &byte)) = bytes.next() {
        match byte {
            b'\\' => {
                bytes.next();
            }
            b'[' => {
                while let Some((_, &b)) = bytes.next() {
                    match b {
                        b'\\' => {
                            bytes.next();
                        }
                        b']' => break,
                        _ => {}
                    }
                }
            }
            b'(' => {
                if bytes.peek().is_some_and(|&(_, &b)| b == b'?') {
                    // `(?:`, `(?=`, `(?!`, `(?<=`, `(?<!`, `(?<name>` — skip
                } else {
                    result.push(i as u32);
                }
            }
            _ => {}
        }
    }
    result
}

fn is_regexp_object(expr: &AnyJsExpression, model: &SemanticModel) -> bool {
    match expr
        .clone()
        .omit_parentheses()
        .as_any_global_identifier_expression()
        .and_then(|e| global_identifier(&e))
    {
        Some((reference, name)) => match model.binding(&reference) {
            Some(_) if !reference.is_global_this() && !reference.has_name("window") => false,
            _ => name.text() == "RegExp",
        },
        None => false,
    }
}

fn parse_regexp_node(
    node: &JsNewOrCallExpression,
) -> Option<(AnyJsExpression, JsCallArguments)> {
    match node {
        JsNewOrCallExpression::JsNewExpression(node) => {
            let callee = node.callee().ok()?;
            let args = node.arguments()?;
            Some((callee, args))
        }
        JsNewOrCallExpression::JsCallExpression(node) => {
            let callee = node.callee().ok()?;
            let args = node.arguments().ok()?;
            Some((callee, args))
        }
    }
}

fn get_first_arg_expr(arguments: &JsCallArguments) -> Option<AnyJsExpression> {
    let first_arg = arguments.args().iter().next()?;
    let Ok(AnyJsCallArgument::AnyJsExpression(expr)) = first_arg else {
        return None;
    };
    Some(expr)
}

/// Try to compute precise TextRange for each unnamed group in a string literal.
/// Returns `Some` if the argument is a string literal without `\`, so that byte offsets
/// in the pattern map 1:1 to source positions. Returns `None` otherwise.
fn try_precise_string_ranges(arg_expr: &AnyJsExpression) -> Option<Box<[TextRange]>> {
    let AnyJsExpression::AnyJsLiteralExpression(
        biome_js_syntax::AnyJsLiteralExpression::JsStringLiteralExpression(string_lit),
    ) = arg_expr
    else {
        return None;
    };
    let token = string_lit.value_token().ok()?;
    let token_text = token.text_trimmed();
    let raw_inner = &token_text[1..token_text.len() - 1];
    // A `\` starts a string escape sequence, so the source text isn't the pattern
    // that `RegExp` receives: `"\\("` is the pattern `\(`, and `"\("` is `(`.
    if raw_inner.contains('\\') {
        return None;
    }
    let offsets = find_unnamed_capture_groups(raw_inner);
    if offsets.is_empty() {
        return Some(Default::default());
    }
    let content_start = token.text_trimmed_range().start() + TextSize::from(1);
    Some(
        offsets
            .into_iter()
            .map(|offset| {
                let start = content_start + TextSize::from(offset);
                TextRange::new(start, start + TextSize::from(1))
            })
            .collect(),
    )
}

fn run_regex_literal(node: &JsRegexLiteralExpression) -> Box<[TextRange]> {
    let Ok((pattern, _flags)) = node.decompose() else {
        return Default::default();
    };
    let pattern_text = pattern.text();
    let offsets = find_unnamed_capture_groups(pattern_text);
    if offsets.is_empty() {
        return Default::default();
    }
    let pattern_start = node.range().start() + TextSize::from(1);
    offsets
        .into_iter()
        .map(|offset| {
            let start = pattern_start + TextSize::from(offset);
            TextRange::new(start, start + TextSize::from(1))
        })
        .collect()
}

fn run_regexp_constructor(
    node: &JsNewOrCallExpression,
    model: &SemanticModel,
) -> Box<[TextRange]> {
    let Some((callee, arguments)) = parse_regexp_node(node) else {
        return Default::default();
    };
    if !is_regexp_object(&callee, model) {
        return Default::default();
    }
    let Some(arg_expr) = get_first_arg_expr(&arguments) else {
        return Default::default();
    };
    // Try precise per-group diagnostics for simple string literals (no escapes)
    if let Some(ranges) = try_precise_string_ranges(&arg_expr) {
        return ranges;
    }
    // Fallback: scan the decoded value and report a single diagnostic on the whole expression.
    let arg_expr = arg_expr.omit_parentheses();
    let Some(StaticValue::String(token)) = arg_expr.as_static_value() else {
        return Default::default();
    };
    let text = inner_string_text(&token);
    // A tag such as `String.raw` receives the template's source text, not its decoded value.
    let is_tagged_template = arg_expr
        .as_js_template_expression()
        .is_some_and(|template| template.tag().is_some());
    let pattern = if is_tagged_template {
        text.into()
    } else {
        let Some(pattern) = string_value(text) else {
            return Default::default();
        };
        pattern
    };
    if find_unnamed_capture_groups(&pattern).is_empty() {
        return Default::default();
    }
    Box::new([node.range()])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_unnamed_capture_groups() {
        assert_eq!(find_unnamed_capture_groups("(foo)"), vec![0]);
        assert_eq!(find_unnamed_capture_groups("(?:foo)"), Vec::<u32>::new());
        assert_eq!(find_unnamed_capture_groups("(?<name>foo)"), Vec::<u32>::new());
        assert_eq!(find_unnamed_capture_groups("(?=foo)"), Vec::<u32>::new());
        assert_eq!(find_unnamed_capture_groups("(?!foo)"), Vec::<u32>::new());
        assert_eq!(find_unnamed_capture_groups("(?<=foo)"), Vec::<u32>::new());
        assert_eq!(find_unnamed_capture_groups("(?<!foo)"), Vec::<u32>::new());
        assert_eq!(find_unnamed_capture_groups("(foo)(bar)"), vec![0, 5]);
        assert_eq!(find_unnamed_capture_groups("\\(foo)"), Vec::<u32>::new());
        assert_eq!(find_unnamed_capture_groups("\\\\(foo)"), vec![2]);
        assert_eq!(find_unnamed_capture_groups("[(]foo"), Vec::<u32>::new());
        assert_eq!(find_unnamed_capture_groups("[\\]]foo"), Vec::<u32>::new());
    }
}
