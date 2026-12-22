use crate::services::semantic::Semantic;
use biome_analyze::{Rule, RuleDiagnostic, RuleSource, context::RuleContext, declare_lint_rule};
use biome_console::markup;
use biome_deserialize::TextRange;
use biome_diagnostics::Severity;
use biome_js_syntax::{
    AnyFunctionLike, AnyJsExpression, JsCallExpression, JsIdentifierBinding, JsImport,
};
use biome_rowan::{AstNode, AstSeparatedList};
use biome_rule_options::no_misplaced_assertion::NoMisplacedAssertionOptions;

declare_lint_rule! {
    /// Checks that the assertion function, for example `expect`, is placed inside an `it()` function call.
    ///
    /// Placing (and using) the `expect` assertion function can result in unexpected behaviors when executing your testing suite.
    ///
    /// The rule will check for the following assertion calls:
    /// - `expect`
    /// - `assert`
    /// - `assertEquals`
    ///
    /// However, the rule will ignore the following assertion calls:
    /// - `expect.any`
    /// - `expect.anything`
    /// - `expect.closeTo`
    /// - `expect.arrayContaining`
    /// - `expect.objectContaining`
    /// - `expect.stringContaining`
    /// - `expect.stringMatching`
    /// - `expect.extend`
    /// - `expect.addEqualityTesters`
    /// - `expect.addSnapshotSerializer`
    ///
    /// If the assertion function is imported, the rule will check if they are imported from:
    /// - `"chai"`
    /// - `"node:assert"`
    /// - `"node:assert/strict"`
    /// - `"bun:test"`
    /// - `"vitest"`
    /// - Deno assertion module URL
    ///
    /// Check the [options](#options) if you need to change the defaults.
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```js,expect_diagnostic
    /// describe("describe", () => {
    ///     expect()
    /// })
    /// ```
    ///
    /// ```js,expect_diagnostic
    /// import assert from "node:assert";
    /// describe("describe", () => {
    ///     assert.equal()
    /// })
    /// ```
    ///
    /// ```js,expect_diagnostic
    /// import {test, expect} from "bun:test";
    /// expect(1, 2)
    /// ```
    ///
    /// ```js,expect_diagnostic
    /// import {assertEquals} from "https://deno.land/std@0.220.0/assert/mod.ts";
    ///
    /// assertEquals(url.href, "https://deno.land/foo.js");
    /// Deno.test("url test", () => {
    ///     const url = new URL("./foo.js", "https://deno.land/");
    /// });
    /// ```
    ///
    /// ### Valid
    ///
    /// ```js
    /// import assert from "node:assert";
    /// describe("describe", () => {
    ///     it("it", () => {
    ///         assert.equal()
    ///     })
    /// })
    /// ```
    ///
    /// ```js
    /// describe("describe", () => {
    ///     it("it", () => {
    ///         expect()
    ///     })
    /// })
    /// ```
    ///
    /// ```js
    /// test.each([1, 2, 3])('test', (a, b, expected) => {
    ///     expect(a + b).toBe(expected)
    /// })
    /// ```
    ///
    /// ```js
    /// import { waitFor } from '@testing-library/react';
    /// await waitFor(() => {
    ///   expect(111).toBe(222);
    /// });
    /// ```
    ///
    pub NoMisplacedAssertion {
        version: "1.8.0",
        name: "noMisplacedAssertion",
        language: "js",
        recommended: false,
        severity: Severity::Warning,
        sources: &[
            RuleSource::EslintJest("no-standalone-expect").inspired(),
            RuleSource::EslintVitest("no-standalone-expect").inspired(),
        ],
    }
}

const ASSERTION_FUNCTION_NAMES: [&str; 3] = ["assert", "assertEquals", "expect"];
const SPECIFIERS: [&str; 6] = [
    "chai",
    "node:assert",
    "node:assert/strict",
    "bun:test",
    "vitest",
    "/assert/mod.ts",
];
const EXCEPTION_MEMBERS_FOR_EXPECT: [&str; 10] = [
    "any",
    "anything",
    "closeTo",
    "arrayContaining",
    "objectContaining",
    "stringContaining",
    "stringMatching",
    "extend",
    "addEqualityTesters",
    "addSnapshotSerializer",
];

impl Rule for NoMisplacedAssertion {
    type Query = Semantic<JsCallExpression>;
    type State = TextRange;
    type Signals = Option<Self::State>;
    type Options = NoMisplacedAssertionOptions;

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        let call = ctx.query();
        let node = call.callee().ok()?;
        let model = ctx.model();

        if let Some(call_text) = node.to_assertion_call() {
            let assertion_call = node.get_callee_object_identifier()?;

            if call
                .syntax()
                .ancestors()
                .filter_map(JsCallExpression::cast)
                .any(|call_expression| {
                    call_expression
                        .callee()
                        .ok()
                        .and_then(may_extract_nested_expr)
                        .is_some_and(|callee| callee.contains_it_call())
                        || is_conditional_test_call_around(&call_expression, call)
                })
            {
                return None;
            }

            let is_exception = is_exception_for_expect(&node)?;
            let binding = model.binding(&assertion_call);
            if let Some(binding) = binding {
                let ident = JsIdentifierBinding::cast_ref(&binding.syntax())?;
                let import = ident.syntax().ancestors().find_map(JsImport::cast)?;
                let source_text = import.source_text().ok()?;
                if (ASSERTION_FUNCTION_NAMES.contains(&call_text.text()))
                    && (SPECIFIERS.iter().any(|specifier| {
                        // Deno is a particular case
                        if *specifier == "/assert/mod.ts" {
                            source_text.text().ends_with("/assert/mod.ts")
                                && source_text.text().starts_with("https://deno.land/std")
                        } else {
                            *specifier == source_text.text()
                        }
                    }))
                    && !is_exception
                {
                    return Some(assertion_call.range());
                }
            } else if ASSERTION_FUNCTION_NAMES.contains(&call_text.text()) && !is_exception {
                return Some(assertion_call.range());
            }
        }

        None
    }

    fn diagnostic(_ctx: &RuleContext<Self>, state: &Self::State) -> Option<RuleDiagnostic> {
        Some(
            RuleDiagnostic::new(
                rule_category!(),
                state,
                markup! {
                    "The assertion isn't inside a "<Emphasis>"it()"</Emphasis>", "<Emphasis>"test()"</Emphasis>" or "<Emphasis>"Deno.test()"</Emphasis>" function call."
                },
            )
            .note(markup! {
                "This will result in unexpected behaviours from your test suite."
            })
            .note(markup! {
                "Move the assertion inside a "<Emphasis>"it()"</Emphasis>", "<Emphasis>"test()"</Emphasis>" or "<Emphasis>"Deno.test()"</Emphasis>" function call."
            }),
        )
    }
}

/// Returns the nested expression if the callee is a call expression or a template expression.
fn may_extract_nested_expr(callee: AnyJsExpression) -> Option<AnyJsExpression> {
    match callee {
        AnyJsExpression::JsCallExpression(call_expr) => call_expr.callee().ok(),
        AnyJsExpression::JsTemplateExpression(template_expr) => template_expr.tag(),
        _ => Some(callee),
    }
}

/// Returns whether `call` is a Vitest conditional test, such as
/// `it.skipIf(condition)(name, fn)` or `test.runIf(condition).each(table)(name, fn)`,
/// and `assertion` is in its callback.
///
/// An assertion in the condition, in the table or in the name is not inside the test.
fn is_conditional_test_call_around(call: &JsCallExpression, assertion: &JsCallExpression) -> bool {
    let Some(mut condition_callee) = call
        .callee()
        .ok()
        .and_then(|callee| match callee.omit_parentheses() {
            // `it.skipIf(condition)` or `it.skipIf(condition).each(table)`
            AnyJsExpression::JsCallExpression(inner_call) => inner_call.callee().ok(),
            // it.skipIf(condition).each`table`
            AnyJsExpression::JsTemplateExpression(template) => template.tag(),
            _ => None,
        })
        .map(|callee| callee.omit_parentheses())
    else {
        return false;
    };
    // `it.skipIf(condition).each`
    if let AnyJsExpression::JsStaticMemberExpression(member) = &condition_callee
        && member
            .member()
            .ok()
            .and_then(|member| member.as_js_name()?.value_token().ok())
            .is_some_and(|name| matches!(name.text_trimmed(), "each" | "for"))
        && let Ok(AnyJsExpression::JsCallExpression(condition_call)) =
            member.object().map(|object| object.omit_parentheses())
        && let Ok(callee) = condition_call.callee()
    {
        condition_callee = callee.omit_parentheses();
    }

    condition_callee.contains_a_test_condition_pattern()
        && is_in_test_callback(call, assertion)
}

/// Returns whether `assertion` is in the callback of a test called with
/// `(name, callback, timeout?)` or `(name, options, callback)`.
///
/// If no argument is a function, the callback may be wrapped in a call, such as
/// `it.skipIf(condition)(name, withServer(() => {}))`. In that case, the assertion must be in a
/// function inside an argument that isn't an object of options. Otherwise it's evaluated before the
/// test runs, as in `it.skipIf(condition)(name, expect(1).toBe(1))`.
fn is_in_test_callback(call: &JsCallExpression, assertion: &JsCallExpression) -> bool {
    let Ok(arguments) = call.arguments() else {
        return false;
    };
    let arguments: Vec<_> = arguments
        .args()
        .iter()
        .skip(1)
        .filter_map(|argument| argument.ok()?.as_any_js_expression().cloned())
        .map(|argument| argument.omit_parentheses())
        .collect();
    let assertion_range = assertion.syntax().text_trimmed_range();
    let contains_assertion = |argument: &&AnyJsExpression| {
        argument
            .syntax()
            .text_trimmed_range()
            .contains_range(assertion_range)
    };

    if let Some(callback) = arguments
        .iter()
        .find(|argument| AnyFunctionLike::can_cast(argument.syntax().kind()))
    {
        return contains_assertion(&callback);
    }

    arguments
        .iter()
        .filter(|argument| !matches!(argument, AnyJsExpression::JsObjectExpression(_)))
        .find(contains_assertion)
        .is_some_and(|argument| {
            let argument_range = argument.syntax().text_trimmed_range();
            assertion
                .syntax()
                .ancestors()
                .take_while(|node| argument_range.contains_range(node.text_trimmed_range()))
                .any(|node| AnyFunctionLike::can_cast(node.kind()))
        })
}

/// Returns whether the assertion call is an exception for the `expect` assertion function.
fn is_exception_for_expect(node: &AnyJsExpression) -> Option<bool> {
    let assertion_call = node.get_callee_object_identifier()?;
    let callee_text = assertion_call.syntax().parent()?.text_trimmed();

    let parent = node.syntax().parent()?;
    let last_token = parent.last_token()?;
    let last_token_text = last_token.text_trimmed();

    let member = node.get_callee_member_name()?;
    let member_text = member.text_trimmed();

    Some(if callee_text == "expect" {
        EXCEPTION_MEMBERS_FOR_EXPECT.contains(&member_text)
            || EXCEPTION_MEMBERS_FOR_EXPECT.contains(&last_token_text)
    } else {
        false
    })
}
