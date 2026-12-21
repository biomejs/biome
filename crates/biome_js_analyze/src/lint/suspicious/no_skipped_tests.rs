use biome_analyze::{
    FixKind, Rule, RuleDiagnostic, RuleDomain, RuleSource, context::RuleContext,
    declare_lint_rule,
};
use biome_console::markup;
use biome_diagnostics::Severity;
use biome_js_factory::make;
use biome_js_syntax::binding_ext::AnyJsBindingDeclaration;
use biome_js_syntax::{
    AnyJsCallArgument, AnyJsExpression, JsBinaryOperator, JsCallExpression, JsIfStatement, JsReferenceIdentifier,
    JsSyntaxKind, JsSyntaxNode,
};
use biome_rowan::{AstNode, AstSeparatedList, BatchMutationExt, TextRange};
use biome_rule_options::no_skipped_tests::NoSkippedTestsOptions;

use crate::JsRuleAction;
use crate::services::semantic::Semantic;
use biome_js_semantic::SemanticModel;
use crate::ast_utils::is_function_boundary;

declare_lint_rule! {
    /// Disallow disabled tests.
    ///
    /// Disabled tests are useful when developing and debugging, although they should not be committed in production.
    ///
    /// The rule detects the following patterns:
    /// - `describe.skip`, `it.skip`, `test.skip`
    /// - `describe.fixme`, `it.fixme`, `test.fixme`
    /// - `test.describe.skip`, `test.describe.fixme`
    /// - `test.describe.parallel.skip`, `test.describe.serial.skip`
    /// - `test.describe.parallel.fixme`, `test.describe.serial.fixme`
    /// - `test.step.skip`, `test.step.fixme`
    /// - `xdescribe`, `xit`, `xtest`
    /// - Bracket notation: `test["skip"]`, `test["fixme"]`
    /// - Bare `test.skip()` / `test.fixme()` calls (0 arguments)
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```js,expect_diagnostic
    /// describe.skip("test", () => {});
    /// ```
    ///
    /// ```js,expect_diagnostic
    /// test.skip("test", () => {});
    /// ```
    ///
    /// ```js,expect_diagnostic
    /// test.fixme("needs fixing", async () => {});
    /// ```
    ///
    /// ## Valid
    ///
    /// ```js
    /// test.only("test", () => {});
    /// test("test", () => {});
    /// ```
    ///
    /// ## Options
    ///
    /// The rule provides the option described below.
    ///
    /// ### allowConditional
    ///
    /// When set to `true`, the rule allows a test to skip itself from inside its body when the
    /// skip depends on a condition. This covers `test.skip()` and `test.fixme()` (or `it.skip()`
    /// and `it.fixme()`) inside an `if` block, and `test.skip(condition)` with an optional
    /// reason as the second argument.
    ///
    /// The rule still reports every other skipped test, including `describe.skip(condition)`.
    ///
    /// Default: `false`
    ///
    /// ```json,options
    /// {
    ///     "options": {
    ///         "allowConditional": true
    ///     }
    /// }
    /// ```
    ///
    /// ```js,use_options
    /// test("runs everywhere except Firefox", async ({ browserName }) => {
    ///     test.skip(browserName === "firefox", "Not supported on Firefox");
    /// });
    ///
    /// test("runs only on CI", async () => {
    ///     if (!process.env.CI) {
    ///         test.skip();
    ///     }
    /// });
    /// ```
    ///
    /// ```js,expect_diagnostic,use_options
    /// test.skip("test", () => {});
    /// ```
    ///
    pub NoSkippedTests {
        version: "1.6.0",
        name: "noSkippedTests",
        language: "js",
        recommended: false,
        severity: Severity::Warning,
        sources: &[
            RuleSource::EslintJest("no-disabled-tests").inspired(),
            RuleSource::EslintVitest("no-disabled-tests").inspired(),
            RuleSource::EslintPlaywright("no-skipped-test").inspired(),
        ],
        fix_kind: FixKind::Unsafe,
        domains: &[RuleDomain::Test],
    }
}

const FUNCTION_NAMES: [&str; 6] = ["skip", "fixme", "xdescribe", "xit", "xtest", "xsuite"];

impl Rule for NoSkippedTests {
    type Query = Semantic<JsCallExpression>;
    type State = SkipState;
    type Signals = Option<Self::State>;
    type Options = NoSkippedTestsOptions;

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        let node = ctx.query();
        let callee = node.callee().ok()?;

        // Path 1: Standard test call with skip/fixme/x-prefix (static member expressions)
        if node.is_test_call_expression().ok()?
            && callee.contains_a_test_pattern()
            && let Some(function_name) = callee.get_callee_member_name()
        {
            let name_text = function_name.text_trimmed();
            if FUNCTION_NAMES.contains(&name_text) {
                let annotation = if name_text == "fixme" {
                    "fixme"
                } else {
                    "skip"
                };
                return Some(SkipState {
                    range: function_name.text_trimmed_range(),
                    annotation,
                });
            }
        }

        // Path 2: Bare skip/fixme calls (e.g., test.skip() or test.fixme() with 0 args),
        // bracket notation (test["skip"]), and Playwright describe/step patterns
        if let Some(skip_state) =
            detect_bare_skip_call(node, &callee, ctx.options().allow_conditional(), ctx.model())
        {
            return Some(skip_state);
        }

        None
    }

    fn diagnostic(_: &RuleContext<Self>, state: &Self::State) -> Option<RuleDiagnostic> {
        Some(
            RuleDiagnostic::new(
                rule_category!(),
                state.range,
                markup! {
                    "Don't disable tests."
                },
            )
            .note("Disabling tests is useful when debugging or creating placeholder while working.")
            .note("If this is intentional, and you want to commit a disabled test, add a suppression comment.")
        )
    }

    fn action(ctx: &RuleContext<Self>, state: &Self::State) -> Option<JsRuleAction> {
        let node = ctx.query();
        let callee = node.callee().ok()?;

        let mut mutation = ctx.root().begin();

        if let Some(function_name) = callee.get_callee_member_name() {
            let replaced_function;
            match function_name.text_trimmed() {
                "skip" | "fixme" => {
                    find_and_remove_skip_member(
                        &callee,
                        function_name.text_trimmed(),
                        &mut mutation,
                    )?;
                }
                "xdescribe" => {
                    replaced_function = make::ident("describe");
                    mutation.replace_token(function_name, replaced_function);
                }
                "xit" => {
                    replaced_function = make::ident("it");
                    mutation.replace_token(function_name, replaced_function);
                }
                "xtest" => {
                    replaced_function = make::ident("test");
                    mutation.replace_token(function_name, replaced_function);
                }
                "xsuite" => {
                    replaced_function = make::ident("suite");
                    mutation.replace_token(function_name, replaced_function);
                }
                _ => {}
            }
        } else {
            // Computed member expression (bracket notation) or other Path 2 patterns
            find_and_remove_skip_member(&callee, state.annotation, &mut mutation)?;
        }

        Some(JsRuleAction::new(
            ctx.metadata().action_category(ctx.category(), ctx.group()),
            ctx.metadata().applicability(),
            markup! { "Enable the test." }.to_owned(),
            mutation,
        ))
    }
}

#[derive(Debug)]
pub struct SkipState {
    range: TextRange,
    /// The type of annotation: "skip" or "fixme".
    annotation: &'static str,
}

/// Detects bare `test.skip()` / `test.fixme()` calls that don't pass `is_test_call_expression()`
/// because they have 0, 1, or 2 non-string arguments.
///
/// Also detects Playwright-specific patterns:
/// - `test.describe.skip(...)`, `test.describe.fixme(...)`
/// - `test.describe.parallel.skip(...)`, `test.describe.serial.skip(...)`
/// - `test.step.skip(...)`, `test.step.fixme(...)`
///
/// When `allow_conditional` is `true`, a 0-arg `test`/`it` skip inside an `if` block and a
/// 1-2 arg conditional `test`/`it` skip aren't reported.
fn detect_bare_skip_call(
    call_expr: &JsCallExpression,
    callee: &AnyJsExpression,
    allow_conditional: bool,
    model: &SemanticModel,
) -> Option<SkipState> {
    // Collect the member names from the callee chain
    let names = collect_callee_names(callee)?;

    // Determine if this is a skip/fixme pattern
    let (annotation, name_range) = match names.as_slice() {
        // test.skip() / it.skip() / describe.skip() / suite.skip() / test.fixme() / it.fixme() / describe.fixme() / suite.fixme()
        [(_, _root), (range, name)]
            if matches!(_root.text(), "test" | "it" | "describe" | "suite")
                && (name.text() == "skip" || name.text() == "fixme") =>
        {
            (annotation_for(name.text()), *range)
        }
        // test.describe.skip() / test.describe.fixme() / test.suite.skip() / test.suite.fixme() / test.step.skip() / test.step.fixme()
        [(_, root), (_, middle), (range, name)]
            if root.text() == "test"
                && (middle.text() == "describe" || middle.text() == "suite" || middle.text() == "step")
                && (name.text() == "skip" || name.text() == "fixme") =>
        {
            (annotation_for(name.text()), *range)
        }
        // test.describe.parallel.skip() / test.describe.serial.skip() / test.suite.parallel.skip() / etc.
        [(_, root), (_, desc), (_, mode), (range, name)]
            if root.text() == "test"
                && (desc.text() == "describe" || desc.text() == "suite")
                && (mode.text() == "parallel" || mode.text() == "serial")
                && (name.text() == "skip" || name.text() == "fixme") =>
        {
            (annotation_for(name.text()), *range)
        }
        _ => return None,
    };

    // Check if this is already handled by Path 1 (is_test_call_expression).
    // For standard test calls like test.skip("name", fn), Path 1 handles it.
    // We only handle:
    //   - Bare calls with 0 args
    //   - Conditional calls (1-2 non-string args)
    //   - Playwright describe/step patterns
    let arg_count = call_expr
        .arguments()
        .ok()
        .map_or(0, |a| a.args().iter().count());

    // For 2-name chains (test.skip / it.skip / describe.skip):
    // - Standard test calls (2+ args with string first) are caught by Path 1,
    //   UNLESS the callee uses bracket notation (JsComputedMemberExpression),
    //   which get_callee_member_name() can't handle.
    // - We handle bare calls (0 args) and conditional calls (1-2 non-string args)
    let is_computed = matches!(callee, AnyJsExpression::JsComputedMemberExpression(_));

    if names.len() == 2 {
        let root_name = names[0].1.text();
        if root_name == "test" || root_name == "it" {
            // Standard test.skip("name", fn) with string first arg → handled by Path 1
            // (but not bracket notation, which Path 1 can't fix)
            if arg_count >= 2 && has_string_first_arg(call_expr) && !is_computed {
                return None;
            }
            // 0-arg bare skip/fixme
            if arg_count == 0 {
                if allow_conditional && is_inside_if_block(call_expr) {
                    return None;
                }
                return Some(SkipState {
                    range: name_range,
                    annotation,
                });
            }
            // 1-2 arg conditional skip
            if (arg_count == 1 || arg_count == 2) && !has_string_first_arg(call_expr) {
                // Only `test.skip(condition)` and `test.skip(condition, "reason")` are
                // conditional skips. Any other second argument, such as a callback
                // in `test.skip(name, () => {})` or `test.skip(name, callback)`, means
                // a named skipped test.
                if allow_conditional && is_conditional_skip_overload(call_expr, model) {
                    return None;
                }
                return Some(SkipState {
                    range: name_range,
                    annotation,
                });
            }
            // Bracket notation with standard test args: test["skip"]("name", fn)
            if is_computed {
                return Some(SkipState {
                    range: name_range,
                    annotation,
                });
            }
            // Standard static member: handled by Path 1
            return None;
        }
        if root_name == "describe" || root_name == "suite" {
            // describe.skip("name", fn) / suite.skip("name", fn) handled by Path 1 (unless bracket notation)
            if arg_count >= 1 && has_string_first_arg(call_expr) && !is_computed {
                return None;
            }
            return Some(SkipState {
                range: name_range,
                annotation,
            });
        }
    }

    // For 3+ name chains (Playwright patterns): always report
    // test.describe.skip("name", fn), test.step.skip("name", fn), etc.
    Some(SkipState {
        range: name_range,
        annotation,
    })
}

/// Returns `true` if the call is in the consequent or the `else` branch of an `if` statement
/// within the same function. A call in the condition of the `if` statement doesn't count.
/// Returns `true` when the call sits in the body or `else` branch of an `if` statement,
/// and that `if` belongs to the callback of a `test(...)` or `it(...)` call.
fn is_inside_if_block(call_expr: &JsCallExpression) -> bool {
    let mut child = call_expr.syntax().clone();
    let mut found_if = false;
    for ancestor in call_expr.syntax().ancestors().skip(1) {
        if is_function_boundary(ancestor.kind()) {
            return found_if && is_test_callback(&ancestor);
        }
        if !found_if
            && let Some(if_statement) = JsIfStatement::cast_ref(&ancestor)
            && if_statement
                .test()
                .is_ok_and(|test| test.syntax() != &child)
        {
            found_if = true;
        }
        child = ancestor;
    }
    false
}

/// Returns `true` when `function` is passed directly as an argument to a `test` or `it` call,
/// such as `test("name", async () => {})`, and not to `describe`, `suite` or a hook such as
/// `beforeAll` or `beforeEach`.
fn is_test_callback(function: &JsSyntaxNode) -> bool {
    let Some(call_expr) = function
        .ancestors()
        .skip(1)
        .take_while(|node| {
            matches!(
                node.kind(),
                JsSyntaxKind::JS_PARENTHESIZED_EXPRESSION
                    | JsSyntaxKind::JS_CALL_ARGUMENT_LIST
                    | JsSyntaxKind::JS_CALL_ARGUMENTS
                    | JsSyntaxKind::JS_CALL_EXPRESSION
            )
        })
        .find_map(JsCallExpression::cast)
    else {
        return false;
    };
    let Ok(callee) = call_expr.callee() else {
        return false;
    };
    let Some(names) = collect_callee_names(&callee) else {
        return false;
    };
    matches!(names.first(), Some((_, root)) if matches!(root.text(), "test" | "it"))
        && !names
            .iter()
            .any(|(_, name)| matches!(name.text(), "describe" | "suite" | "beforeAll" | "afterAll" | "beforeEach" | "afterEach"))
}

fn annotation_for(name: &str) -> &'static str {
    if name == "fixme" { "fixme" } else { "skip" }
}

/// Collects member names with their text ranges from a callee expression.
/// Returns names in "outside-in" order: `["test", "describe", "skip"]`
fn collect_callee_names(
    expr: &AnyJsExpression,
) -> Option<Vec<(TextRange, biome_rowan::TokenText)>> {
    let mut names = Vec::new();
    collect_callee_names_rec(expr, &mut names)?;
    Some(names)
}

fn collect_callee_names_rec(
    expr: &AnyJsExpression,
    names: &mut Vec<(TextRange, biome_rowan::TokenText)>,
) -> Option<()> {
    match expr {
        AnyJsExpression::JsIdentifierExpression(id) => {
            let name = id.name().ok()?;
            let token = name.value_token().ok()?;
            names.push((token.text_trimmed_range(), token.token_text_trimmed()));
            Some(())
        }
        AnyJsExpression::JsStaticMemberExpression(member) => {
            let object = member.object().ok()?;
            collect_callee_names_rec(&object, names)?;
            let m = member.member().ok()?;
            let n = m.as_js_name()?;
            let t = n.value_token().ok()?;
            names.push((t.text_trimmed_range(), t.token_text_trimmed()));
            Some(())
        }
        AnyJsExpression::JsComputedMemberExpression(member) => {
            let object = member.object().ok()?;
            collect_callee_names_rec(&object, names)?;
            if let Ok(expr) = member.member()
                && let Some(literal) = expr.as_any_js_literal_expression()
                && let Some(string_lit) = literal.as_js_string_literal_expression()
                && let Ok(inner) = string_lit.inner_string_text()
            {
                let token = string_lit.value_token().ok()?;
                names.push((token.text_trimmed_range(), inner));
                return Some(());
            }
            None
        }
        _ => None,
    }
}

/// Checks if a skip call is Playwright's conditional overload, `test.skip(condition, reason?)`.
fn is_conditional_skip_overload(call_expr: &JsCallExpression, model: &SemanticModel) -> bool {
    let Ok(args) = call_expr.arguments() else {
        return false;
    };
    let mut args = args.args().iter();
    let Some(Ok(first_arg)) = args.next() else {
        return false;
    };
    if matches!(first_arg, AnyJsCallArgument::JsSpread(_)) {
        // `test.skip(...args)` can stand for a named test, so it isn't treated as conditional.
        return false;
    }
    let Some(second_arg) = args.next() else {
        return true;
    };
    let Ok(AnyJsCallArgument::AnyJsExpression(reason)) = second_arg else {
        return false;
    };
    // A reason that is known to be a string. Anything else, such as a callback alias, a
    // parameter or an unresolved name, is treated as a test callback.
    is_string_valued(&reason, model, MAX_ALIAS_DEPTH)
}

/// How many `const a = b` aliases are followed when resolving a skip reason.
const MAX_ALIAS_DEPTH: u8 = 8;

/// Returns `true` only when `expression` can be shown to evaluate to a string: a string or
/// untagged template literal, a `+` with a string on either side, or a `const` variable that
/// holds one of these. Unknown values are treated as callbacks so that named skipped tests keep
/// being reported.
fn is_string_valued(expression: &AnyJsExpression, model: &SemanticModel, depth: u8) -> bool {
    if depth == 0 {
        return false;
    }
    match expression.clone().omit_parentheses() {
        AnyJsExpression::AnyJsLiteralExpression(lit) => lit.as_js_string_literal_expression().is_some(),
        AnyJsExpression::JsTemplateExpression(template) => template.tag().is_none(),
        AnyJsExpression::JsBinaryExpression(binary) => {
            binary
                .operator()
                .is_ok_and(|operator| operator == JsBinaryOperator::Plus)
                && [binary.left(), binary.right()].into_iter().any(|operand| {
                    operand.is_ok_and(|operand| is_string_valued(&operand, model, depth - 1))
                })
        }
        AnyJsExpression::JsIdentifierExpression(id) => id
            .name()
            .is_ok_and(|name| holds_known_string(&name, model, depth - 1)),
        _ => false,
    }
}

/// Returns `true` when `reference` is a `const` variable whose initialiser is string-valued.
/// A `let` or `var` binding may be reassigned to a callback, so it isn't trusted.
fn holds_known_string(reference: &JsReferenceIdentifier, model: &SemanticModel, depth: u8) -> bool {
    let Some(binding) = model.binding(reference) else {
        return false;
    };
    let Some(AnyJsBindingDeclaration::JsVariableDeclarator(declarator)) =
        binding.tree().declaration()
    else {
        return false;
    };
    if !declarator
        .declaration()
        .is_some_and(|declaration| declaration.is_const())
    {
        return false;
    }
    declarator
        .initializer()
        .and_then(|initializer| initializer.expression().ok())
        .is_some_and(|value| is_string_valued(&value, model, depth))
}

fn has_string_first_arg(call_expr: &JsCallExpression) -> bool {
    let Ok(args) = call_expr.arguments() else {
        return false;
    };
    let Some(first_arg) = args.args().iter().next() else {
        return false;
    };
    let Ok(first_arg) = first_arg else {
        return false;
    };
    let Some(expr) = first_arg.as_any_js_expression() else {
        return false;
    };
    matches!(
        expr,
        AnyJsExpression::AnyJsLiteralExpression(lit)
            if lit.as_js_string_literal_expression().is_some()
    ) || matches!(expr, AnyJsExpression::JsTemplateExpression(_))
}

/// Recursively find and remove the .skip or .fixme member from the expression chain
fn find_and_remove_skip_member(
    expr: &AnyJsExpression,
    target: &str,
    mutation: &mut biome_rowan::BatchMutation<biome_js_syntax::JsLanguage>,
) -> Option<()> {
    match expr {
        AnyJsExpression::JsStaticMemberExpression(member) => {
            let member_name = member.member().ok()?;
            let name_node = member_name.as_js_name()?;
            let name_text = name_node.value_token().ok()?;

            if name_text.text_trimmed() == target {
                let object = member.object().ok()?;
                mutation.replace_node(
                    AnyJsExpression::JsStaticMemberExpression(member.clone()),
                    object,
                );
                return Some(());
            }

            let obj = member.object().ok()?;
            find_and_remove_skip_member(&obj, target, mutation)
        }
        AnyJsExpression::JsComputedMemberExpression(member) => {
            let member_expr = member.member().ok()?;
            if let AnyJsExpression::AnyJsLiteralExpression(lit) = &member_expr
                && let Some(string_lit) = lit.as_js_string_literal_expression()
                && let Ok(inner) = string_lit.inner_string_text()
                && inner == target
            {
                let object = member.object().ok()?;
                mutation.replace_node(
                    AnyJsExpression::JsComputedMemberExpression(member.clone()),
                    object,
                );
                return Some(());
            }

            let obj = member.object().ok()?;
            find_and_remove_skip_member(&obj, target, mutation)
        }
        _ => None,
    }
}
