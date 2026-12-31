use biome_analyze::{
    Rule, RuleDiagnostic, RuleDomain, RuleSource, context::RuleContext, declare_lint_rule,
};
use biome_console::markup;
use biome_diagnostics::Severity;
use biome_js_syntax::{JsCallExpression, JsModule};
use biome_rowan::{AstNode, TextRange};
use biome_rule_options::no_vue_expose_after_await::NoVueExposeAfterAwaitOptions;
use biome_vue_semantic::ComponentKind;

use crate::frameworks::vue::vue_setup::{
    AnyVueSetupCode, ExposeFunction, filter_map_vue_setup_calls_after_await, vue_setup_function,
    vue_setup_function_parameters,
};
use crate::services::vue::VueComponent;

declare_lint_rule! {
    /// Disallow calling `expose()` or `defineExpose()` after an `await` in `setup()`.
    ///
    /// `expose()` and `defineExpose()` choose which properties of a component a parent component
    /// can use through a template ref. Vue expects them to be called before the component's setup
    /// code pauses at its first `await`. The setup code is the `setup()` function, or all the code
    /// in `<script setup>`. A call that comes after the pause runs too late, so the parent
    /// component might not receive the exposed properties.
    ///
    /// This rule reports these calls when they come after an `await`:
    ///
    /// - `expose()` from the second parameter of `setup()`, written as `setup(props, { expose })`
    ///   or as `setup(props, context)` followed by `context.expose()`.
    /// - `defineExpose()` in `<script setup>`.
    ///
    /// An `await` inside a nested function doesn't count, because it doesn't pause the setup code.
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```vue,expect_diagnostic
    /// <script>
    /// export default {
    ///   async setup(props, { expose }) {
    ///     await fetchUser();
    ///     expose({ reload });
    ///   },
    /// };
    /// </script>
    /// ```
    ///
    /// ```vue,expect_diagnostic
    /// <script setup>
    /// await fetchUser();
    /// defineExpose({ reload });
    /// </script>
    /// ```
    ///
    /// ### Valid
    ///
    /// ```vue
    /// <script>
    /// export default {
    ///   async setup(props, { expose }) {
    ///     expose({ reload });
    ///     await fetchUser();
    ///   },
    /// };
    /// </script>
    /// ```
    ///
    /// ```vue
    /// <script setup>
    /// defineExpose({ reload });
    /// await fetchUser();
    /// </script>
    /// ```
    ///
    pub NoVueExposeAfterAwait {
        version: "2.6.7",
        name: "noVueExposeAfterAwait",
        language: "js",
        recommended: true,
        severity: Severity::Error,
        domains: &[RuleDomain::Vue],
        sources: &[RuleSource::EslintVueJs("no-expose-after-await").same()],
    }
}

impl Rule for NoVueExposeAfterAwait {
    type Query = VueComponent;
    type State = ExposeAfterAwait;
    type Signals = Box<[Self::State]>;
    type Options = NoVueExposeAfterAwaitOptions;

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        let component = ctx.query();
        let vue_model = ctx.vue_model();
        let model = ctx.model();

        let (code, expose) = if component.kind() == ComponentKind::Setup {
            let Some(module) = vue_model.node(component).and_then(JsModule::cast) else {
                return [].into();
            };
            (
                AnyVueSetupCode::JsModule(module),
                ExposeFunction::DefineExpose,
            )
        } else {
            let Some(setup) = vue_setup_function(component, vue_model) else {
                return [].into();
            };
            let Some(expose) = vue_setup_function_parameters(&setup)
                .as_ref()
                .and_then(ExposeFunction::from_setup_parameters)
            else {
                return [].into();
            };
            let Ok(body) = setup.body() else {
                return [].into();
            };
            (AnyVueSetupCode::AnyJsFunctionBody(body), expose)
        };

        filter_map_vue_setup_calls_after_await(&code, |call, first_await| {
            expose.is_called_by(&call, model).then(|| ExposeAfterAwait {
                call,
                kind: expose.kind(),
                first_await,
            })
        })
    }

    fn diagnostic(_ctx: &RuleContext<Self>, state: &Self::State) -> Option<RuleDiagnostic> {
        let kind = state.kind;
        Some(
            RuleDiagnostic::new(
                rule_category!(),
                state.call.range(),
                markup! {
                    "This "<Emphasis>{kind}</Emphasis>" call comes after an "<Emphasis>"await"</Emphasis>", so it runs too late."
                },
            )
            .detail(
                state.first_await,
                markup! {
                    "The component's setup code pauses here. A parent component might not receive the exposed properties."
                },
            )
            .note(markup! {
                "Call "<Emphasis>{kind}</Emphasis>" before the first "<Emphasis>"await"</Emphasis>"."
            }),
        )
    }
}

pub struct ExposeAfterAwait {
    call: JsCallExpression,
    kind: ExposeKind,
    /// The range of the first `await` keyword that pauses the setup code before the call.
    first_await: TextRange,
}

#[derive(Clone, Copy)]
pub enum ExposeKind {
    Expose,
    DefineExpose,
}

impl biome_console::fmt::Display for ExposeKind {
    fn fmt(&self, fmt: &mut biome_console::fmt::Formatter<'_>) -> std::io::Result<()> {
        fmt.write_str(match self {
            Self::Expose => "expose()",
            Self::DefineExpose => "defineExpose()",
        })
    }
}

impl ExposeFunction {
    const fn kind(&self) -> ExposeKind {
        match self {
            Self::Destructured(_) | Self::Context(_) => ExposeKind::Expose,
            Self::DefineExpose => ExposeKind::DefineExpose,
        }
    }
}
