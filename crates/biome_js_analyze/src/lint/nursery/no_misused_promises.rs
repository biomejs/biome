use biome_analyze::{
    FixKind, Rule, RuleDiagnostic, RuleDomain, RuleSource, context::RuleContext, declare_lint_rule,
};
use biome_console::markup;
use biome_js_factory::make;
use biome_js_syntax::{
    AnyJsCallArgument, AnyJsExpression, JsCallArgumentList, JsCallExpression,
    JsConditionalExpression, JsNewExpression, JsSyntaxKind,
};
use biome_module_graph::type_inference::TypeInferenceClassification;
use biome_rowan::{AstNode, AstSeparatedList, BatchMutationExt};
use biome_rule_options::no_misused_promises::NoMisusedPromisesOptions;

use crate::{JsRuleAction, ast_utils::is_in_async_function, services::typed::Typed};

declare_lint_rule! {
    /// Disallow Promises to be used in places where they are almost certainly a
    /// mistake.
    ///
    /// In most cases, if you assign a `Promise` somewhere a `Promise` is not
    /// allowed, the TypeScript compiler will be able to catch such a mistake.
    /// But there are a few places where TypeScript allows them -- they're not
    /// _necessarily_ a mistake -- even though they could be considered almost
    /// certainly to be one.
    ///
    /// This rule disallows using Promises in such places.
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```js,expect_diagnostic,file=promise-in-condition.js
    /// const promise = Promise.resolve('value');
    /// if (promise) { /* This branch will always execute */ }
    /// ```
    ///
    /// ```js,expect_diagnostic,file=promise-in-ternary-condition.js
    /// const promise = Promise.resolve('value');
    /// const val = promise ? 123 : 456; // Always evaluates to `123`.
    /// ```
    ///
    /// ```js,expect_diagnostic,file=promise-in-filter.js
    /// // The following filter has no effect:
    /// const promise = Promise.resolve('value');
    /// [1, 2, 3].filter(() => promise);
    /// ```
    ///
    /// ```js,expect_diagnostic,file=promise-while-condition.js
    /// const promise = Promise.resolve('value');
    /// while (promise) { /* This is an endless loop */ }
    /// ```
    ///
    /// ```js,expect_diagnostic,file=spread-promise.js
    /// // Using a `Promise` as an iterable expands to nothing:
    /// const getData = () => fetch('/');
    /// console.log({ foo: 42, ...getData() });
    /// ```
    ///
    /// ```js,expect_diagnostic,file=promise-in-forEach.js
    /// // These `fetch`-es are not `await`-ed in order:
    /// [1, 2, 3].forEach(async value => {
    ///     await fetch(`/${value}`);
    /// });
    /// ```
    ///
    /// ### Valid
    ///
    /// ```js,file=valid-promises.js
    /// const promise = Promise.resolve('value');
    /// if (await promise) { /* Do something */ }
    ///
    /// const val = (await promise) ? 123 : 456;
    ///
    /// while (await promise) { /* Do something */ }
    ///
    /// const getData = () => fetch('/');
    /// console.log({ foo: 42, ...(await getData()) });
    ///
    /// // for-of puts `await` in outer context:
    /// for (const value of [1, 2, 3]) {
    ///     await doSomething(value);
    /// }
    /// ```
    ///
    pub NoMisusedPromises {
        version: "2.1.0",
        name: "noMisusedPromises",
        language: "ts",
        recommended: true,
        sources: &[RuleSource::EslintTypeScript("no-misused-promises").same()],
        fix_kind: FixKind::Unsafe,
        domains: &[RuleDomain::Types],
    }
}

pub enum NoMisusedPromisesState {
    Conditional,
    ConditionalReturn,
    Spread,
    VoidReturn,
}

impl Rule for NoMisusedPromises {
    type Query = Typed<AnyJsExpression>;
    type State = NoMisusedPromisesState;
    type Signals = Option<Self::State>;
    type Options = NoMisusedPromisesOptions;

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        let expression = ctx.query();
        if let Some(state) = misused_promise_expression_state(expression) {
            return match ctx.classify_expression_as_promise(expression) {
                TypeInferenceClassification::Match => Some(state),
                TypeInferenceClassification::NoMatch => None,
                TypeInferenceClassification::Indeterminate => {
                    (ctx.type_of_expression(expression)?.is_promise_instance() == Some(true))
                        .then_some(state)
                }
            };
        }
        if expression.as_any_js_literal_expression().is_some()
            || !expression
                .syntax()
                .parent()
                .is_some_and(|parent| JsCallArgumentList::can_cast(parent.kind()))
        {
            return None;
        }

        if ctx.classify_expression_as_promise_returning_function(expression)
            != TypeInferenceClassification::Match
        {
            return None;
        }
        find_misused_promise_returning_callback(ctx, expression)
    }

    fn diagnostic(ctx: &RuleContext<Self>, state: &Self::State) -> Option<RuleDiagnostic> {
        let node = ctx.query();
        match state {
            NoMisusedPromisesState::Conditional => Some(
                RuleDiagnostic::new(
                    rule_category!(),
                    node.range(),
                    markup! {
                        "A Promise was found where a conditional was expected."
                    },
                )
                .note(markup! {
                    "A Promise is always truthy, so this is most likely a mistake."
                })
                .note(markup! {
                    "You may have intended to `await` the Promise instead."
                }),
            ),
            NoMisusedPromisesState::ConditionalReturn => Some(
                RuleDiagnostic::new(
                    rule_category!(),
                    node.range(),
                    markup! {
                        "This function returns a Promise where a conditional "
                        "was expected."
                    },
                )
                .note(markup! {
                    "A Promise is always truthy, so this is most likely a mistake."
                })
                .note(markup! {
                    "You may have intended to `await` the Promise, but this "
                    "does not work inside a synchronous callback."
                }),
            ),
            NoMisusedPromisesState::VoidReturn => Some(
                RuleDiagnostic::new(
                    rule_category!(),
                    node.range(),
                    markup! {
                        "This function returns a Promise, but no return value "
                        "was expected."
                    },
                )
                .note(markup! {
                    "This may not have the desired result if you expect the "
                    "Promise to be `await`-ed."
                }),
            ),
            NoMisusedPromisesState::Spread => Some(
                RuleDiagnostic::new(
                    rule_category!(),
                    node.range(),
                    markup! {
                        "A Promise was found where an iterable was expected."
                    },
                )
                .note(markup! {
                    "The spread syntax is used to expand an iterable, but a "
                    "Promise needs to be `await`-ed to take its value."
                }),
            ),
        }
    }

    fn action(ctx: &RuleContext<Self>, state: &Self::State) -> Option<JsRuleAction> {
        use NoMisusedPromisesState::*;
        if matches!(state, ConditionalReturn | VoidReturn) {
            return None; // These cannot be automatically fixed.
        }

        let expression = ctx.query();

        if !is_in_async_function(expression.syntax()) {
            return None;
        }

        let mut mutation = ctx.root().begin();
        mutation.wrap_node(expression.clone(), |expression| {
            AnyJsExpression::JsAwaitExpression(make::js_await_expression(
                make::token(JsSyntaxKind::AWAIT_KW).with_trailing_space(),
                expression,
            ))
        });
        Some(JsRuleAction::new(
            ctx.metadata().action_category(ctx.category(), ctx.group()),
            ctx.metadata().applicability(),
            markup! { "Add await operator." }.to_owned(),
            mutation,
        ))
    }
}

fn misused_promise_expression_state(
    expression: &AnyJsExpression,
) -> Option<NoMisusedPromisesState> {
    let parent = expression.syntax().parent()?;
    let state = match parent.kind() {
        JsSyntaxKind::JS_CONDITIONAL_EXPRESSION
            if JsConditionalExpression::cast(parent).is_some_and(|conditional| {
                conditional.test().is_ok_and(|test| test == *expression)
            }) =>
        {
            NoMisusedPromisesState::Conditional
        }
        JsSyntaxKind::JS_DO_WHILE_STATEMENT => NoMisusedPromisesState::Conditional,
        JsSyntaxKind::JS_IF_STATEMENT => NoMisusedPromisesState::Conditional,
        JsSyntaxKind::JS_SPREAD => NoMisusedPromisesState::Spread,
        JsSyntaxKind::JS_WHILE_STATEMENT => NoMisusedPromisesState::Conditional,
        _ => return None,
    };

    Some(state)
}

fn find_misused_promise_returning_callback(
    ctx: &RuleContext<NoMisusedPromises>,
    expression: &AnyJsExpression,
) -> Option<NoMisusedPromisesState> {
    let argument = expression
        .syntax()
        .ancestors()
        .find_map(AnyJsCallArgument::cast)?;
    let argument_list = argument.parent::<JsCallArgumentList>()?;
    let argument_index = argument_list
        .iter()
        .position(|arg| arg.is_ok_and(|arg| arg == argument))?;

    let call_expression = argument_list
        .syntax()
        .ancestors()
        .skip(1)
        .find_map(JsCallExpression::cast);
    let argument_ty = if let Some(call_expression) = &call_expression {
        ctx.expected_argument_type(
            &call_expression.callee().ok()?,
            &argument_list,
            argument_index,
            false,
        )?
    } else {
        let new_expression = argument_list
            .syntax()
            .ancestors()
            .skip(1)
            .find_map(JsNewExpression::cast)?;
        ctx.expected_argument_type(
            &new_expression.callee().ok()?,
            &argument_list,
            argument_index,
            true,
        )?
    };

    // Array/ReadonlyArray/tuple methods such as `filter` declare a type guard
    // overload while `some` and `findIndex` return a boolean/index; all of
    // them evaluate the callback's return value as a truthiness condition.
    // Other callees may pair a type guard overload with one accepting a Promise.
    if call_expression.is_some_and(|call| {
        argument_index == 0
            && is_array_conditional_callback_call(
                ctx,
                &call,
                argument_ty.function_returns_type_predicate(),
            )
    }) {
        Some(NoMisusedPromisesState::ConditionalReturn)
    } else if argument_ty.function_returns_void() {
        Some(NoMisusedPromisesState::VoidReturn)
    } else {
        None
    }
}

/// Returns whether `call` invokes an array/`ReadonlyArray`/tuple method whose
/// first callback argument is evaluated as a conditional predicate.
fn is_array_conditional_callback_call(
    ctx: &RuleContext<NoMisusedPromises>,
    call: &JsCallExpression,
    returns_type_predicate: bool,
) -> bool {
    let Ok(AnyJsExpression::JsStaticMemberExpression(callee)) =
        call.callee().map(AnyJsExpression::omit_parentheses)
    else {
        return false;
    };
    let is_conditional_method = returns_type_predicate
        || callee
            .member()
            .ok()
            .and_then(|member| member.as_js_name().cloned())
            .and_then(|name| name.value_token().ok())
            .is_some_and(|token| {
                matches!(
                    token.text_trimmed(),
                    "some" | "findIndex" | "findLast" | "findLastIndex"
                )
            });
    is_conditional_method
        && callee
            .object()
            .ok()
            .and_then(|object| ctx.type_of_expression(&object))
            .is_some_and(|ty| ty.is_all_array_or_readonly_array_or_tuple())
}
