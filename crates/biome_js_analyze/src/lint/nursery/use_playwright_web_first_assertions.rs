use crate::frameworks::{imported_member_name, playwright::LOCATOR_METHODS};
use crate::services::semantic::Semantic;
use biome_analyze::{
    Rule, RuleDiagnostic, RuleDomain, RuleSource, context::RuleContext, declare_lint_rule,
};
use biome_console::markup;
use biome_diagnostics::Severity;
use biome_js_semantic::SemanticModel;
use biome_js_syntax::{
    AnyJsExpression, AnyJsMemberExpression, JsCallArgumentList, JsCallArguments, JsCallExpression,
    JsFormalParameter, JsObjectBindingPattern, JsParameterList, JsParameters,
    binding_ext::AnyJsBindingDeclaration, static_value::StaticValue,
};
use biome_rowan::{AstNode, AstSeparatedList, TextRange};
use biome_rule_options::use_playwright_web_first_assertions::UsePlaywrightWebFirstAssertionsOptions;

declare_lint_rule! {
    /// Use retrying Playwright assertions to check locator state.
    ///
    /// Methods such as `isVisible()`, `isEnabled()`, and `isChecked()` read the locator's
    /// state once. The corresponding Playwright assertions retry until the locator
    /// matches or the assertion times out. This reduces failures when the page updates
    /// asynchronously.
    ///
    /// This rule checks awaited, zero-argument calls to those three methods on locators
    /// created from the built-in `page` fixture of an imported Playwright test. It checks
    /// boolean equality and truthiness assertions made with Playwright's `expect()` or
    /// `expect.soft()`.
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```js,expect_diagnostic
    /// import { expect, test } from "@playwright/test";
    ///
    /// test("shows the status", async ({ page }) => {
    ///     const status = page.getByRole("status");
    ///     expect(await status.isVisible()).toBe(true);
    /// });
    /// ```
    ///
    /// ### Valid
    ///
    /// ```js
    /// import { expect, test } from "@playwright/test";
    ///
    /// test("shows the status", async ({ page }) => {
    ///     const status = page.getByRole("status");
    ///     await expect(status).toBeVisible();
    /// });
    /// ```
    pub UsePlaywrightWebFirstAssertions {
        version: "2.6.12",
        name: "usePlaywrightWebFirstAssertions",
        language: "js",
        recommended: false,
        severity: Severity::Warning,
        sources: &[RuleSource::EslintPlaywright("prefer-web-first-assertions").inspired()],
        domains: &[RuleDomain::Playwright],
    }
}

impl Rule for UsePlaywrightWebFirstAssertions {
    type Query = Semantic<JsCallExpression>;
    type State = (TextRange, &'static str, bool);
    type Signals = Option<Self::State>;
    type Options = UsePlaywrightWebFirstAssertionsOptions;

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        let call = ctx.query();
        let matcher =
            AnyJsMemberExpression::cast(call.callee().ok()?.omit_parentheses().into_syntax())?;
        let matcher_name = matcher.member_name()?;
        let args = call.arguments().ok()?.args();
        let expected = match (matcher_name.text(), args.len()) {
            ("toBe" | "toEqual" | "toStrictEqual", 1) => {
                let argument = args.first()?.ok()?;
                let StaticValue::Boolean(value) = argument
                    .as_any_js_expression()?
                    .clone()
                    .omit_parentheses()
                    .as_static_value()?
                else {
                    return None;
                };
                value.text_trimmed() == "true"
            }
            ("toBeTruthy", 0) => true,
            ("toBeFalsy", 0) => false,
            _ => return None,
        };

        if call.is_optional_chain() {
            return None;
        }

        let subject = matcher.object().ok()?.omit_parentheses();
        let (expect_call, negated) =
            if let Some(modifier) = AnyJsMemberExpression::cast_ref(subject.syntax()) {
                if modifier.member_name()?.text() != "not" {
                    return None;
                }
                (modifier.object().ok()?.omit_parentheses(), true)
            } else {
                (subject, false)
            };
        let expect_call = expect_call.as_js_call_expression()?;
        if expect_call.is_optional_chain() {
            return None;
        }
        let expect_args = expect_call.arguments().ok()?.args();
        let argument = expect_args.first()?.ok()?;
        let argument = argument.as_any_js_expression()?.clone().omit_parentheses();
        let awaited = argument.as_js_await_expression()?;
        let probe = awaited.argument().ok()?.omit_parentheses();
        let probe_call = probe.as_js_call_expression()?;
        if probe_call.is_optional_chain() || !probe_call.arguments().ok()?.args().is_empty() {
            return None;
        }

        let probe_member = AnyJsMemberExpression::cast(
            probe_call.callee().ok()?.omit_parentheses().into_syntax(),
        )?;
        let probe_name = probe_member.member_name()?;
        let replacement = match probe_name.text() {
            "isVisible" => "toBeVisible",
            "isEnabled" => "toBeEnabled",
            "isChecked" => "toBeChecked",
            _ => return None,
        };
        let model = ctx.model();
        let expect_callee = expect_call.callee().ok()?.omit_parentheses();
        if !is_playwright_expect(&expect_callee, model) {
            return None;
        }
        playwright_locator(probe_member.object().ok()?, model)?;

        Some((probe_name.range(), replacement, expected == negated))
    }

    fn diagnostic(
        _: &RuleContext<Self>,
        &(range, matcher, negated): &Self::State,
    ) -> Option<RuleDiagnostic> {
        let modifier = if negated { "not." } else { "" };
        Some(
            RuleDiagnostic::new(
                rule_category!(),
                range,
                markup! { "This locator state is checked only once." },
            )
            .note(markup! {
                "The assertion can fail before an asynchronous page update completes."
            })
            .note(markup! {
                "Use the retrying " <Emphasis>{modifier}{matcher}"()"</Emphasis> " assertion and await its result."
            }),
        )
    }
}

fn is_playwright_import(expression: &AnyJsExpression, name: &str, model: &SemanticModel) -> bool {
    ["@playwright/test", "playwright/test"]
        .iter()
        .any(|package| {
            imported_member_name(expression, model, package)
                .is_some_and(|import| import.text_trimmed() == name)
        })
}

fn is_playwright_expect(callee: &AnyJsExpression, model: &SemanticModel) -> bool {
    if is_playwright_import(callee, "expect", model) {
        return true;
    }
    AnyJsMemberExpression::cast_ref(callee.syntax()).is_some_and(|member| {
        member
            .member_name()
            .is_some_and(|name| name.text() == "soft")
            && member.object().is_ok_and(|object| {
                is_playwright_import(&object.omit_parentheses(), "expect", model)
            })
    })
}

fn playwright_locator(mut receiver: AnyJsExpression, model: &SemanticModel) -> Option<()> {
    let mut receiver_kind = LocatorReceiver::Locator;
    loop {
        receiver = receiver.omit_parentheses();
        if receiver.is_optional_chain() {
            return None;
        }
        if let Some(call) = receiver.as_js_call_expression() {
            let member =
                AnyJsMemberExpression::cast(call.callee().ok()?.omit_parentheses().into_syntax())?;
            receiver_kind = receiver_kind.receiver_for_method(member.member_name()?.text())?;
            receiver = member.object().ok()?;
            continue;
        }

        let binding = model.binding(&receiver.as_js_reference_identifier()?)?;
        if binding.all_writes().next().is_some() {
            return None;
        }
        let declaration = binding.tree().declaration()?;
        if let AnyJsBindingDeclaration::JsVariableDeclarator(declarator) = declaration {
            let initializer = declarator.initializer()?.expression().ok()?;
            // Following only earlier initializers rules out cycles between aliases.
            if initializer.range().end() > receiver.range().start() {
                return None;
            }
            receiver = initializer;
            continue;
        }
        if !matches!(receiver_kind, LocatorReceiver::Any) {
            return None;
        }
        return page_fixture_call(&declaration, model);
    }
}

#[derive(Clone, Copy)]
enum LocatorReceiver {
    Any,
    Locator,
    FrameLocator,
    LocatorOrFrameLocator,
}

impl LocatorReceiver {
    fn receiver_for_method(self, name: &str) -> Option<Self> {
        use LocatorReceiver::{Any, FrameLocator, Locator, LocatorOrFrameLocator};

        match (name, self) {
            ("first" | "last" | "nth", Any) => Some(LocatorOrFrameLocator),
            ("first" | "last" | "nth", kind) => Some(kind),
            ("frameLocator", Any | FrameLocator | LocatorOrFrameLocator) => Some(Any),
            ("contentFrame", Any | FrameLocator | LocatorOrFrameLocator) => Some(Locator),
            ("owner", Any | Locator | LocatorOrFrameLocator) => Some(FrameLocator),
            ("filter" | "and" | "or", Any | Locator | LocatorOrFrameLocator) => Some(Locator),
            (name, Any | Locator | LocatorOrFrameLocator)
                if (name == "locator" || name.starts_with("getBy"))
                    && LOCATOR_METHODS.binary_search(&name).is_ok() =>
            {
                Some(Any)
            }
            _ => None,
        }
    }
}

fn page_fixture_call(declaration: &AnyJsBindingDeclaration, model: &SemanticModel) -> Option<()> {
    let property_name = match declaration {
        AnyJsBindingDeclaration::JsObjectBindingPatternShorthandProperty(property)
            if property.init().is_none() =>
        {
            property
                .identifier()
                .ok()?
                .as_js_identifier_binding()?
                .name_token()
                .ok()?
                .token_text_trimmed()
        }
        AnyJsBindingDeclaration::JsObjectBindingPatternProperty(property)
            if property.init().is_none() =>
        {
            property.member().ok()?.name()?
        }
        _ => return None,
    };
    if property_name.text() != "page" {
        return None;
    }

    let pattern = JsObjectBindingPattern::cast(declaration.syntax().grand_parent()?)?;
    let parameter = pattern.parent::<JsFormalParameter>()?;
    let parameters = parameter
        .parent::<JsParameterList>()?
        .parent::<JsParameters>()?;
    if parameters.items().first()?.ok()?.syntax() != parameter.syntax() {
        return None;
    }

    let callback = AnyJsExpression::cast(parameters.syntax().parent()?)?.outer_expression()?;
    let arguments = callback
        .parent::<JsCallArgumentList>()?
        .parent::<JsCallArguments>()?;
    if arguments.args().last()?.ok()?.syntax() != callback.syntax() {
        return None;
    }

    let callee = arguments
        .parent::<JsCallExpression>()?
        .callee()
        .ok()?
        .omit_parentheses();
    if is_playwright_import(&callee, "test", model) {
        return Some(());
    }

    let member = AnyJsMemberExpression::cast(callee.into_syntax())?;
    let method = member.member_name()?;
    if !matches!(
        method.text(),
        "only" | "skip" | "fixme" | "fail" | "beforeEach" | "afterEach"
    ) {
        return None;
    }
    let mut test = member.object().ok()?.omit_parentheses();
    if method.text() == "only"
        && let Some(modifier) = AnyJsMemberExpression::cast_ref(test.syntax())
        && modifier.member_name()?.text() == "fail"
    {
        test = modifier.object().ok()?.omit_parentheses();
    }
    is_playwright_import(&test, "test", model).then_some(())
}
