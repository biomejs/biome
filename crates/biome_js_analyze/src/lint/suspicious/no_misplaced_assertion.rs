use crate::services::semantic::Semantic;
use biome_analyze::{Rule, RuleDiagnostic, RuleSource, context::RuleContext, declare_lint_rule};
use biome_console::markup;
use biome_deserialize::TextRange;
use biome_diagnostics::Severity;
use biome_js_semantic::SemanticModel;
use biome_js_syntax::{
    AnyJsExpression, JsCallExpression, JsIdentifierBinding, JsImport, JsNamedImportSpecifier,
    JsReferenceIdentifier, JsVariableDeclarator,
};
use biome_rowan::AstNode;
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
                        .is_some_and(|callee| {
                            callee.contains_it_call()
                                || callee
                                    .to_it_call_alias()
                                    .is_some_and(|alias| is_extended_test(model, alias))
                        })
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

/// How many `extend()` declarations [`is_extended_test`] follows. The limit
/// ends the search when declarations refer to each other.
const MAX_EXTENDED_TEST_DEPTH: usize = 8;

/// Returns `true` if `reference` refers to a variable that holds a test
/// function created with `extend()`, as in
/// `const withTotal = test.extend({ total: 3 })`.
///
/// Resolves variables declared in the same file only.
fn is_extended_test(model: &SemanticModel, mut reference: JsReferenceIdentifier) -> bool {
    for _ in 0..MAX_EXTENDED_TEST_DEPTH {
        let Some(base) = model
            .binding(&reference)
            .and_then(|binding| binding.tree().parent::<JsVariableDeclarator>())
            .and_then(|declarator| declarator.initializer()?.expression().ok())
            .and_then(|initializer| extended_function(&initializer))
        else {
            return false;
        };
        if is_test_function(model, &base) {
            return true;
        }
        // The base can be another extended test.
        reference = base;
    }

    false
}

/// Returns the identifier that `expression` calls `extend()` on, such as
/// `test` in `test.extend(a).extend(b)`.
fn extended_function(expression: &AnyJsExpression) -> Option<JsReferenceIdentifier> {
    let mut expression = expression.inner_expression()?;
    let mut is_extended = false;
    loop {
        expression = match expression {
            AnyJsExpression::JsCallExpression(call) => {
                let callee = call.callee().ok()?.omit_parentheses();
                let member = callee.as_js_static_member_expression()?;
                let name = member.member().ok()?.as_js_name()?.value_token().ok()?;
                if name.text_trimmed() != "extend" {
                    return None;
                }
                is_extended = true;
                member.object().ok()?.omit_parentheses()
            }
            AnyJsExpression::JsIdentifierExpression(identifier) if is_extended => {
                return identifier.name().ok();
            }
            _ => return None,
        };
    }
}

/// Returns `true` if `reference` is named `test` or `it`, or refers to an
/// import of one of them under another name, as in
/// `import { test as base } from "vitest"`.
fn is_test_function(model: &SemanticModel, reference: &JsReferenceIdentifier) -> bool {
    if reference
        .value_token()
        .is_ok_and(|name| matches!(name.text_trimmed(), "test" | "it"))
    {
        return true;
    }

    model
        .binding(reference)
        .and_then(|binding| binding.tree().parent::<JsNamedImportSpecifier>())
        .and_then(|specifier| specifier.name().ok()?.value().ok())
        .is_some_and(|name| matches!(name.text_trimmed(), "test" | "it"))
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
