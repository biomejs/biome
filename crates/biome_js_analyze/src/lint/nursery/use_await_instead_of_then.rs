use biome_analyze::{
    Ast, Rule, RuleDiagnostic, RuleSource, context::RuleContext, declare_lint_rule,
};
use biome_console::markup;
use biome_js_syntax::{
    AnyFunctionLike, AnyJsClass, AnyJsExpression, AnyJsMemberExpression, JsCallExpression,
    JsComputedMemberName, JsDecorator, JsGetterClassMember, JsGetterObjectMember, JsLanguage,
    JsPropertyClassMember, JsSetterClassMember, JsSetterObjectMember,
    JsStaticInitializationBlockClassMember,
};
use biome_rowan::{AstNode, SyntaxKindSet, TextRange};
use biome_rule_options::use_await_instead_of_then::UseAwaitInsteadOfThenOptions;

declare_lint_rule! {
    /// Require `await` instead of `.then()`, `.catch()`, and `.finally()` to read promise results.
    ///
    /// Code that uses `await` reads from top to bottom, like code that doesn't wait for anything.
    /// Chains of `.then()`, `.catch()`, and `.finally()` callbacks split the same logic across
    /// several functions, which makes it harder to follow and to share variables between steps.
    ///
    /// Inside a function, use `await` to get the value of a promise, and use
    /// `try`/`catch`/`finally` to handle errors and cleanup.
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```js,expect_diagnostic
    /// function example() {
    ///     return myPromise.then(doSomethingSync);
    /// }
    /// ```
    ///
    /// ```js,expect_diagnostic
    /// function example() {
    ///     return myPromise.catch(handleError);
    /// }
    /// ```
    ///
    /// ```js,expect_diagnostic
    /// function example() {
    ///     return myPromise.finally(cleanup);
    /// }
    /// ```
    ///
    /// ```js,expect_diagnostic
    /// async function example() {
    ///     await myPromise.then(doSomethingSync);
    /// }
    /// ```
    ///
    /// ### Valid
    ///
    /// ```js
    /// async function example() {
    ///     let value = await myPromise;
    ///     value = doSomethingSync(value);
    ///     return doSomethingElseAsync(value);
    /// }
    ///
    /// async function exampleTwo() {
    ///     try {
    ///         let value = await myPromise;
    ///         value = doSomethingSync(value);
    ///         return await doSomethingElseAsync(value);
    ///     } catch (error) {
    ///         handleError(error);
    ///     } finally {
    ///         cleanup();
    ///     }
    /// }
    ///
    /// function isThenable(value) {
    ///     return value && typeof value.then === "function";
    /// }
    /// ```
    ///
    pub UseAwaitInsteadOfThen {
        version: "2.6.11",
        name: "useAwaitInsteadOfThen",
        language: "js",
        sources: &[RuleSource::EslintPromise("prefer-await-to-then").inspired()],
        recommended: false,
    }
}

impl Rule for UseAwaitInsteadOfThen {
    type Query = Ast<JsCallExpression>;
    type State = PromiseMethod;
    type Signals = Option<Self::State>;
    type Options = UseAwaitInsteadOfThenOptions;

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        let call = ctx.query();
        let callee = callee_member(call)?;
        let method = match callee.member_name()?.text() {
            "then" => PromiseMethod::Then,
            "catch" => PromiseMethod::Catch,
            "finally" => PromiseMethod::Finally,
            _ => return None,
        };

        if !is_inside_function(call) {
            return None;
        }

        if is_cypress_chain(callee.object().ok()?) {
            return None;
        }

        Some(method)
    }

    fn diagnostic(ctx: &RuleContext<Self>, method: &Self::State) -> Option<RuleDiagnostic> {
        let range = member_range(&callee_member(ctx.query())?)?;
        Some(
            RuleDiagnostic::new(
                rule_category!(),
                range,
                markup! {
                    "This promise is handled with "<Emphasis>{method}</Emphasis>" instead of "<Emphasis>"await"</Emphasis>"."
                },
            )
            .note(markup! {
                "Callbacks split the logic across several functions, which makes the code harder to follow than code that uses "<Emphasis>"await"</Emphasis>"."
            })
            .note(markup! {
                "Use "<Emphasis>"await"</Emphasis>" in an "<Emphasis>"async"</Emphasis>" function, and "<Emphasis>"try"</Emphasis>"/"<Emphasis>"catch"</Emphasis>"/"<Emphasis>"finally"</Emphasis>" to handle errors and cleanup."
            }),
        )
    }
}

/// The promise method that a reported call uses.
#[derive(Clone, Copy)]
pub enum PromiseMethod {
    Then,
    Catch,
    Finally,
}

impl biome_console::fmt::Display for PromiseMethod {
    fn fmt(&self, fmt: &mut biome_console::fmt::Formatter<'_>) -> std::io::Result<()> {
        fmt.write_str(match self {
            Self::Then => ".then()",
            Self::Catch => ".catch()",
            Self::Finally => ".finally()",
        })
    }
}

/// The nodes that start a new function body or a class member body, where `await` can be used
/// instead of the promise methods.
const FUNCTION_SCOPE_KINDS: SyntaxKindSet<JsLanguage> = AnyFunctionLike::KIND_SET
    .union(JsGetterClassMember::KIND_SET)
    .union(JsSetterClassMember::KIND_SET)
    .union(JsGetterObjectMember::KIND_SET)
    .union(JsSetterObjectMember::KIND_SET)
    .union(JsPropertyClassMember::KIND_SET)
    .union(JsStaticInitializationBlockClassMember::KIND_SET);

/// The nodes where the search past a decorator stops. A decorator on a class member or on one of
/// its parameters stops at the member, which runs its body later, so the member is skipped. A
/// decorator on a class stops at the class, which has no body of its own. A decorator on an
/// exported class owns neither, so the search runs to the root.
const DECORATED_KINDS: SyntaxKindSet<JsLanguage> = FUNCTION_SCOPE_KINDS.union(AnyJsClass::KIND_SET);

/// Returns `true` if `call` runs inside the body of a function or class member.
///
/// A computed key, as `[key]` in `{ [key]() {} }`, and a decorator, as `@register(key)` in
/// `class C { @register(key) method(@inject(key) value) {} }`, run in the scope around the member,
/// so the member that owns them doesn't count.
fn is_inside_function(call: &JsCallExpression) -> bool {
    let mut ancestors = call.syntax().ancestors().skip(1);
    while let Some(node) = ancestors.next() {
        if JsComputedMemberName::can_cast(node.kind()) {
            ancestors.next();
        } else if JsDecorator::can_cast(node.kind()) {
            for node in ancestors.by_ref() {
                if DECORATED_KINDS.matches(node.kind()) {
                    break;
                }
            }
        } else if FUNCTION_SCOPE_KINDS.matches(node.kind()) {
            return true;
        }
    }
    false
}

/// Returns the member expression that `call` calls, as `promise.then` in `promise.then(callback)`.
fn callee_member(call: &JsCallExpression) -> Option<AnyJsMemberExpression> {
    AnyJsMemberExpression::cast(call.callee().ok()?.omit_parentheses().into_syntax())
}

/// Returns the range of the property name of `member`, as `then` in `promise.then` or `"then"` in
/// `promise["then"]`.
fn member_range(member: &AnyJsMemberExpression) -> Option<TextRange> {
    Some(match member {
        AnyJsMemberExpression::JsStaticMemberExpression(member) => member.member().ok()?.range(),
        AnyJsMemberExpression::JsComputedMemberExpression(member) => member.member().ok()?.range(),
    })
}

/// Returns `true` if `object` is a chain of method calls that starts with the identifier `cy`, as
/// `cy.get("button").click()`. Parentheses and TypeScript type syntax around each step are ignored.
fn is_cypress_chain(mut object: AnyJsExpression) -> bool {
    loop {
        let Some(unwrapped) = object.omit_type_wrappers() else {
            return false;
        };
        object = unwrapped;
        if let AnyJsExpression::JsIdentifierExpression(identifier) = &object {
            return identifier
                .name()
                .and_then(|name| name.value_token())
                .is_ok_and(|token| token.text_trimmed() == "cy");
        }
        let Some(next) = object
            .as_js_call_expression()
            .and_then(callee_member)
            .and_then(|member| member.object().ok())
        else {
            return false;
        };
        object = next;
    }
}
