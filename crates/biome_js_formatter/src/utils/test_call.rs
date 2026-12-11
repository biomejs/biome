use biome_js_syntax::{
    AnyJsCallArgument, AnyJsExpression, JsCallArgumentList, JsCallArguments, JsCallExpression,
    JsSyntaxNode,
};
use biome_rowan::{AstNode, AstSeparatedList, SyntaxResult};

/// Returns `Ok(true)` if `call` gets the test-call layout: a [test call](JsCallExpression::is_test_call_expression)
/// that isn't optional and has no comments around its arguments.
pub(crate) fn is_test_call(call: &JsCallExpression) -> SyntaxResult<bool> {
    let arguments = call.arguments()?;
    if call.is_optional() || has_comments_around_arguments(&arguments) {
        return Ok(false);
    }

    // A wrapper such as `inject(() => {})` is only a test call inside one, so the
    // enclosing call must pass the same checks.
    if let Some(parent) = wrapper_parent(call, &arguments) {
        return Ok(is_test_call(&parent)? && call.is_test_call_expression()?);
    }

    call.is_test_call_expression()
}

/// Returns the call that `call` is an argument of if `call` has a single function argument.
fn wrapper_parent(
    call: &JsCallExpression,
    arguments: &JsCallArguments,
) -> Option<JsCallExpression> {
    let mut args = arguments.args().iter();
    let is_function = matches!(
        (args.next(), args.next()),
        (
            Some(Ok(AnyJsCallArgument::AnyJsExpression(
                AnyJsExpression::JsArrowFunctionExpression(_)
                    | AnyJsExpression::JsFunctionExpression(_)
            ))),
            None
        )
    );
    if !is_function {
        return None;
    }

    call.parent::<JsCallArgumentList>()?
        .parent::<JsCallArguments>()?
        .parent::<JsCallExpression>()
}

/// Returns `Ok(true)` if `maybe_argument` is an argument of a [test call](is_test_call) with a
/// description, such as the callback of `it("name", () => {})`.
///
/// The callback of a single-argument wrapper, as in `it("name", inject(() => {}))`, isn't one.
pub(crate) fn is_test_call_argument(maybe_argument: &JsSyntaxNode) -> SyntaxResult<bool> {
    let call_expression = maybe_argument
        .parent()
        .and_then(JsCallArgumentList::cast)
        .filter(|args| args.len() > 1)
        .and_then(|args| args.syntax().grand_parent())
        .and_then(JsCallExpression::cast);

    call_expression.map_or(Ok(false), |call| is_test_call(&call))
}

/// Returns `true` if a comment sits directly before, between, or after the arguments.
/// Comments nested inside an argument don't count.
fn has_comments_around_arguments(arguments: &JsCallArguments) -> bool {
    if arguments
        .l_paren_token()
        .is_ok_and(|token| token.has_trailing_comments())
        || arguments
            .r_paren_token()
            .is_ok_and(|token| token.has_leading_comments())
    {
        return true;
    }

    arguments.args().elements().any(|element| {
        let node_has_comments = element.node().is_ok_and(|node| {
            let node = node.syntax();
            node.first_token()
                .is_some_and(|token| token.has_leading_comments())
                || node
                    .last_token()
                    .is_some_and(|token| token.has_trailing_comments())
        });
        let separator_has_comments = element.trailing_separator().is_ok_and(|separator| {
            separator.is_some_and(|separator| {
                separator.has_leading_comments() || separator.has_trailing_comments()
            })
        });
        node_has_comments || separator_has_comments
    })
}
