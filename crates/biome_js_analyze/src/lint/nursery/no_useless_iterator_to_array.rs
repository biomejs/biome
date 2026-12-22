use crate::{
    JsRuleAction,
    services::typed::Typed,
    utils::{
        has_optional_chain,
        iterable::{IterableConsumer, outer_parentheses, static_method_call},
    },
};
use biome_analyze::{
    FixKind, Rule, RuleDiagnostic, RuleDomain, RuleSource, context::RuleContext, declare_lint_rule,
};
use biome_console::markup;
use biome_js_factory::make;
use biome_js_syntax::{
    AnyJsExpression, AnyJsFunction, JsArrayElementList, JsCallArgumentList, JsCallExpression,
    JsReferenceIdentifier, JsSpread, JsStaticMemberExpression, JsSyntaxToken,
};
use biome_js_type_info::ObjectSpreadMisuse;
use biome_module_graph::type_inference::TypeInferenceClassification;
use biome_rowan::{AstNode, AstSeparatedList, BatchMutationExt, TextRange, WalkEvent};
use biome_rule_options::no_useless_iterator_to_array::NoUselessIteratorToArrayOptions;

declare_lint_rule! {
    /// Disallow unnecessary calls to `.toArray()` on iterators.
    ///
    /// Calling `.toArray()` reads every item and stores it in a new array.
    /// You can use the iterator directly in the following places.
    ///
    /// - `for...of`, `for await...of`, and `yield*`.
    /// - Spreads in arrays, function calls, and constructor calls.
    /// - The constructors of `Map`, `WeakMap`, `Set`, `WeakSet`, and typed arrays.
    /// - `Array.from()`, typed array `.from()` methods, and `Object.fromEntries()`.
    /// - `Promise.all()`, `Promise.allSettled()`, `Promise.any()`, and `Promise.race()`.
    /// - Calls to `.every()`, `.find()`, `.forEach()`, `.reduce()`, and `.some()` with
    ///   an inline callback that doesn't need the array argument.
    ///
    /// The rule skips named callbacks because they might use the array argument.
    /// It also skips `.map()`, `.filter()`, and `.flatMap()` because these methods
    /// return an iterator when called on an iterator.
    ///
    /// The fix removes `.toArray()`. Check that the value is an iterator if it has a
    /// custom `.toArray()` method. Reading items one at a time can change when errors
    /// occur or leave items unread if a loop or callback stops early.
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```js,expect_diagnostic,file=invalid.js
    /// const unique = new Set(items.values().toArray());
    /// ```
    ///
    /// ```js,expect_diagnostic,file=invalid-method.js
    /// iterator.toArray().some(value => value > 0);
    /// ```
    ///
    /// ### Valid
    ///
    /// ```js,file=valid.js
    /// const unique = new Set(items.values());
    /// iterator.some(value => value > 0);
    /// iterator.toArray().some((value, index, array) => value === array[index + 1]);
    /// ```
    ///
    /// ## See Also
    ///
    /// - [`noUselessSpread`](https://biomejs.dev/linter/rules/no-useless-spread/) checks for unnecessary copies made with spread syntax.
    ///
    pub NoUselessIteratorToArray {
        version: "next",
        name: "noUselessIteratorToArray",
        language: "js",
        recommended: false,
        sources: &[RuleSource::EslintUnicorn("no-useless-iterator-to-array").same()],
        domains: &[RuleDomain::Types],
        fix_kind: FixKind::Unsafe,
    }
}

impl Rule for NoUselessIteratorToArray {
    type Query = Typed<JsCallExpression>;
    type State = (AnyJsExpression, TextRange, Consumer);
    type Signals = Option<Self::State>;
    type Options = NoUselessIteratorToArrayOptions;

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        let call = ctx.query();
        let (receiver, name) = static_method_call(call)?;
        if name.text_trimmed() != "toArray" || !call.arguments().ok()?.args().is_empty() {
            return None;
        }
        let expression = outer_parentheses(call.clone().into())?;
        let consumer = if let Some(spread) = expression.parent::<JsSpread>() {
            let list = spread.syntax().parent()?;
            if !JsArrayElementList::can_cast(list.kind())
                && !JsCallArgumentList::can_cast(list.kind())
            {
                return None;
            }
            Consumer::Spread
        } else if let Some(member) = expression.parent::<JsStaticMemberExpression>() {
            Consumer::Method(iterator_method(member)?)
        } else {
            Consumer::Iterable(IterableConsumer::from_conversion(
                &expression,
                ctx.model()?,
            )?)
        };

        // An optional chain can produce undefined, which some constructors accept.
        let inner = receiver.inner_expression()?;
        if inner.as_js_super_expression().is_some() || has_optional_chain(inner) {
            return None;
        }
        // A custom iterator can provide next() without implementing the
        // iterable protocol or the iterator helper used by the replacement.
        match ctx.classify_callable_member(&receiver, "next") {
            TypeInferenceClassification::NoMatch => return None,
            TypeInferenceClassification::Match => {
                let supported = match &consumer {
                    Consumer::Method(method) => {
                        ctx.classify_callable_member(&receiver, method.text_trimmed())
                            != TypeInferenceClassification::NoMatch
                    }
                    Consumer::Spread | Consumer::Iterable(_) => {
                        ctx.type_of_expression(&receiver)?.object_spread_misuse()
                            == Some(ObjectSpreadMisuse::Iterable)
                    }
                };
                if !supported {
                    return None;
                }
            }
            TypeInferenceClassification::Indeterminate => {}
        }
        Some((receiver, name.text_trimmed_range(), consumer))
    }

    fn diagnostic(
        _: &RuleContext<Self>,
        (_, range, consumer): &Self::State,
    ) -> Option<RuleDiagnostic> {
        let diagnostic = RuleDiagnostic::new(
            rule_category!(),
            *range,
            markup! { "This call to "<Emphasis>".toArray()"</Emphasis>" is unnecessary." },
        );
        Some(match consumer {
            Consumer::Iterable(target) => diagnostic.note(markup! {
                <Emphasis>{target}</Emphasis>" accepts an iterable directly, so you can skip creating an array."
            }),
            Consumer::Spread => diagnostic.note(markup! {
                "Spread the iterator directly to avoid creating an extra array."
            }),
            Consumer::Method(method) => diagnostic.note(markup! {
                "Call "<Emphasis>"."{method.text_trimmed()}"()"</Emphasis>" directly on the iterator to avoid creating an array."
            }),
        })
    }

    fn action(ctx: &RuleContext<Self>, (receiver, _, _): &Self::State) -> Option<JsRuleAction> {
        let call = ctx.query();
        let removed = call.range();
        if call.syntax().borrowed_tokens_with_comments().any(|token| {
            token
                .leading_trivia_pieces()
                .chain(token.trailing_trivia_pieces())
                .any(|piece| {
                    piece.kind().is_comment()
                        && removed.contains_range(piece.text_range())
                        && !receiver.range().contains_range(piece.text_range())
                })
        }) {
            return None;
        }

        let mut mutation = ctx.root().begin();
        // Keep the separator in `for (const x of(it.toArray)())`.
        let replacement = if call
            .callee()
            .ok()?
            .as_js_parenthesized_expression()
            .is_some()
        {
            make::parenthesized(receiver.clone()).into()
        } else {
            receiver.clone()
        };
        mutation.replace_node(AnyJsExpression::from(call.clone()), replacement);
        Some(JsRuleAction::new(
            ctx.metadata().action_category(ctx.category(), ctx.group()),
            ctx.metadata().applicability(),
            markup! { "Remove "<Emphasis>".toArray()"</Emphasis>"." },
            mutation,
        ))
    }
}

pub enum Consumer {
    Iterable(IterableConsumer),
    Spread,
    Method(JsSyntaxToken),
}

fn iterator_method(member: JsStaticMemberExpression) -> Option<JsSyntaxToken> {
    let call = outer_parentheses(member.into())?.parent::<JsCallExpression>()?;
    let (_, method) = static_method_call(&call)?;
    let args = call.arguments().ok()?.args();
    let max_parameters = match method.text_trimmed() {
        "every" | "find" | "forEach" | "some" if args.len() <= 1 => 2,
        "reduce" if (1..=2).contains(&args.len()) => 3,
        _ => return None,
    };
    if let Some(argument) = args.first() {
        let callback = argument
            .ok()?
            .as_any_js_expression()?
            .clone()
            .omit_type_wrappers()?;
        let function = AnyJsFunction::cast(callback.into_syntax())?;
        if let Some(parameters) = function.parenthesized_parameters() {
            let items = parameters.items();
            if items.len() > max_parameters
                || items
                    .last()
                    .is_some_and(|item| item.is_ok_and(|p| p.as_js_rest_parameter().is_some()))
            {
                return None;
            }
        }
        // Arrow functions inherit arguments from the enclosing function.
        if function.as_js_function_expression().is_some()
            && function.syntax().preorder_of_kinds(JsReferenceIdentifier::KIND_SET)
                .any(|event| matches!(event, WalkEvent::Enter(node) if node.text_trimmed() == "arguments"))
        {
            return None;
        }
    }
    Some(method)
}
