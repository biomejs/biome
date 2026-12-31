use biome_analyze::{
    FixKind, Rule, RuleDiagnostic, RuleDomain, RuleSource, context::RuleContext,
    declare_lint_rule,
};
use biome_console::markup;
use biome_js_factory::make;
use biome_js_syntax::{
    AnyJsArrayElement, AnyJsExpression, JsCallExpression, JsExpressionStatement, JsForStatement,
    JsSequenceExpression, JsStaticMemberExpression, JsUnaryExpression,
};
use biome_rowan::{AstNode, AstSeparatedList, BatchMutationExt};
use biome_rule_options::no_array_reverse::NoArrayReverseOptions;

use crate::{JsRuleAction, services::typed::Typed};

declare_lint_rule! {
    /// Prefer `toReversed()` over `reverse()`.
    ///
    /// [`reverse()`](https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Global_Objects/Array/reverse)
    /// reverses the array in place, so other code that uses the array also sees it reversed.
    /// [`toReversed()`](https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Global_Objects/Array/toReversed)
    /// returns a reversed copy and leaves the original array unchanged.
    ///
    /// The rule only reports calls on values that type inference identifies as arrays or tuples,
    /// and calls on spread copies such as `[...items].reverse()`.
    /// Calls whose return value isn't used, such as `array.reverse();`, are allowed by default.
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```ts,file=invalid-copy.ts,expect_diagnostic
    /// declare const items: Set<number>;
    /// const reversed = [...items].reverse();
    /// ```
    ///
    /// ```ts,file=invalid.ts,expect_diagnostic
    /// const array: number[] = [1, 2, 3];
    /// const reversed = array.reverse();
    /// ```
    ///
    /// ### Valid
    ///
    /// ```ts,file=valid.ts
    /// const array: number[] = [1, 2, 3];
    /// const reversed = array.toReversed();
    /// array.reverse();
    /// ```
    ///
    /// ## Options
    ///
    /// ### `allowExpressionStatement`
    ///
    /// Default: `true`
    ///
    /// When `false`, `reverse()` calls whose return value isn't used are also reported.
    ///
    /// ```json,options
    /// {
    ///     "options": {
    ///         "allowExpressionStatement": false
    ///     }
    /// }
    /// ```
    ///
    /// #### Invalid
    ///
    /// ```ts,file=invalid-statement.ts,expect_diagnostic,use_options
    /// const array: number[] = [1, 2, 3];
    /// array.reverse();
    /// ```
    ///
    /// #### Valid
    ///
    /// ```ts,file=valid-statement.ts,use_options
    /// const array: number[] = [1, 2, 3];
    /// const reversed = array.toReversed();
    /// ```
    ///
    pub NoArrayReverse {
        version: "2.6.12",
        name: "noArrayReverse",
        language: "js",
        sources: &[RuleSource::EslintUnicorn("no-array-reverse").same()],
        recommended: false,
        fix_kind: FixKind::Unsafe,
        domains: &[RuleDomain::Types],
    }
}

impl Rule for NoArrayReverse {
    type Query = Typed<JsCallExpression>;
    type State = ReversedCall;
    type Signals = Option<Self::State>;
    type Options = NoArrayReverseOptions;

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        let call = ctx.query();
        let member = reverse_member(call)?;
        let receiver = member.object().ok()?;

        let reversed = if is_spread_copy(&receiver) {
            ReversedCall::Copy
        } else if is_result_discarded(call) {
            if ctx.options().allow_expression_statement() {
                return None;
            }
            ReversedCall::Statement
        } else {
            ReversedCall::ResultUsed
        };

        if reversed != ReversedCall::Copy
            && !ctx
                .type_of_expression(&receiver)
                .is_some_and(|ty| ty.is_all_array_or_tuple())
        {
            return None;
        }

        Some(reversed)
    }

    fn diagnostic(ctx: &RuleContext<Self>, reversed: &Self::State) -> Option<RuleDiagnostic> {
        let method = reverse_member(ctx.query())?.member().ok()?;
        Some(match reversed {
            ReversedCall::ResultUsed | ReversedCall::Statement => RuleDiagnostic::new(
                rule_category!(),
                method.range(),
                markup! {
                    <Emphasis>"reverse()"</Emphasis>" changes the order of the items in the original array."
                },
            )
            .note(markup! {
                "Other code that uses the same array also sees the items in reverse order, which is easy to miss."
            })
            .note(if *reversed == ReversedCall::Statement {
                markup! {
                    "Store the result of "<Emphasis>"toReversed()"</Emphasis>" in a variable instead. "<Emphasis>"toReversed()"</Emphasis>" returns a new array in reverse order and leaves the original array unchanged."
                }
            } else {
                markup! {
                    "Use "<Emphasis>"toReversed()"</Emphasis>" instead. It returns a new array in reverse order and leaves the original array unchanged."
                }
            }),
            ReversedCall::Copy => RuleDiagnostic::new(
                rule_category!(),
                method.range(),
                markup! {
                    "A new array is created only to be reversed with "<Emphasis>"reverse()"</Emphasis>"."
                },
            )
            .note(markup! {
                <Emphasis>"toReversed()"</Emphasis>" returns a reversed copy of an array and leaves the original array unchanged."
            })
            .note(markup! {
                "Use "<Emphasis>"toReversed()"</Emphasis>" instead. If the copied value is an array, you can also remove the copy and call "<Emphasis>"toReversed()"</Emphasis>" on the array directly."
            }),
        })
    }

    fn action(ctx: &RuleContext<Self>, reversed: &Self::State) -> Option<JsRuleAction> {
        // Replacing `array.reverse();` with `array.toReversed();` would remove the only effect of
        // the statement.
        if *reversed == ReversedCall::Statement {
            return None;
        }
        let member = reverse_member(ctx.query())?;
        let method = member.member().ok()?;
        let method_token = method.as_js_name()?.value_token().ok()?;

        let mut mutation = ctx.root().begin();
        mutation.replace_token_transfer_trivia(method_token, make::ident("toReversed"));

        Some(JsRuleAction::new(
            ctx.metadata().action_category(ctx.category(), ctx.group()),
            ctx.metadata().applicability(),
            markup! {
                "Use "<Emphasis>"toReversed()"</Emphasis>" instead."
            }
            .to_owned(),
            mutation,
        ))
    }
}

/// The kind of a reported `reverse()` call.
#[derive(Clone, Copy, Eq, PartialEq)]
pub enum ReversedCall {
    /// A call on an array that other code may still use, whose return value is used, as in
    /// `const reversed = array.reverse()`.
    ResultUsed,
    /// A call on an array that other code may still use, whose return value is thrown away, as in
    /// `array.reverse();`.
    Statement,
    /// A call on a copy made only to be reversed, as in `[...array].reverse()`.
    Copy,
}

/// Returns the `object.reverse` callee of a call like `object.reverse()`, or `None` for any
/// other call.
///
/// Calls with arguments and calls like `object.reverse?.()` aren't matched.
fn reverse_member(call: &JsCallExpression) -> Option<JsStaticMemberExpression> {
    if call.is_optional() || !call.arguments().ok()?.args().is_empty() {
        return None;
    }
    let callee = call.callee().ok()?.omit_parentheses();
    let AnyJsExpression::JsStaticMemberExpression(member) = callee else {
        return None;
    };
    let method = member.member().ok()?;
    if method.as_js_name()?.value_token().ok()?.text_trimmed() != "reverse" {
        return None;
    }
    Some(member)
}

/// Returns `true` if `expression` is an array literal that only spreads another value, such as
/// `[...array]`.
fn is_spread_copy(expression: &AnyJsExpression) -> bool {
    let AnyJsExpression::JsArrayExpression(array) = expression.clone().omit_parentheses() else {
        return false;
    };
    let elements = array.elements();
    elements.len() == 1
        && matches!(
            elements.first(),
            Some(Ok(AnyJsArrayElement::JsSpread(_)))
        )
}

/// Returns `true` if the return value of `call` is thrown away without being read, as in
/// `array.reverse();`, `void array.reverse()`, `array.reverse(), other()`, or the first and last
/// clauses of a `for` loop.
fn is_result_discarded(call: &JsCallExpression) -> bool {
    let Some(outer) = AnyJsExpression::from(call.clone()).outer_expression() else {
        return false;
    };
    let Some(parent) = outer.syntax().parent() else {
        return false;
    };
    if JsExpressionStatement::can_cast(parent.kind()) {
        return true;
    }
    if let Some(unary) = JsUnaryExpression::cast_ref(&parent) {
        return unary.is_void() == Ok(true);
    }
    if let Some(sequence) = JsSequenceExpression::cast_ref(&parent) {
        // `outer_expression()` already looks through the right side of a sequence, so `outer`
        // is the left side here.
        return sequence
            .left()
            .is_ok_and(|left| left.syntax() == outer.syntax());
    }
    if let Some(for_statement) = JsForStatement::cast(parent) {
        // The value of the condition is read. The values of the initializer and update are not.
        return for_statement
            .test()
            .is_none_or(|test| test.syntax() != outer.syntax());
    }
    false
}
