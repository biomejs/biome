use crate::JsRuleAction;
use crate::services::typed::Typed;
use biome_analyze::{
    FixKind, Rule, RuleDiagnostic, RuleDomain, RuleSource, context::RuleContext,
    declare_lint_rule,
};
use biome_console::markup;
use biome_js_factory::make;
use biome_js_syntax::{
    AnyJsFunction, ClassMemberName, JsClassMemberList, JsMethodClassMember, JsMethodObjectMember,
    JsSyntaxToken, T, TextRange, TsReturnTypeAnnotation,
};
use biome_js_type_info::PromiseVariants;
use biome_rowan::{AstNode, AstNodeList, BatchMutationExt, declare_node_union};
use biome_rule_options::use_async_promise_function::UseAsyncPromiseFunctionOptions;

declare_lint_rule! {
    /// Require functions that return a Promise to be `async`.
    ///
    /// A function that returns a Promise without being `async` can throw an
    /// error or return a rejected Promise, and callers have to handle both.
    /// An `async` function only returns a rejected Promise.
    ///
    /// Functions that return a Promise only some of the time are also reported,
    /// unless they declare it in their return type, such as `Promise<string> | string`.
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```ts,expect_diagnostic,file=invalid-arrow.ts
    /// const load = () => Promise.resolve("value");
    /// ```
    ///
    /// ```ts,expect_diagnostic,file=invalid-function.ts
    /// function load(): Promise<string> {
    ///     return Promise.resolve("value");
    /// }
    /// ```
    ///
    /// ```ts,expect_diagnostic,file=invalid-method.ts
    /// class Loader {
    ///     load() {
    ///         return Promise.resolve("value");
    ///     }
    /// }
    /// ```
    ///
    /// ```ts,expect_diagnostic,file=invalid-mixed.ts
    /// function load(cached: boolean) {
    ///     return cached ? "value" : Promise.resolve("value");
    /// }
    /// ```
    ///
    /// ### Valid
    ///
    /// ```ts,file=valid.ts
    /// const load = async () => "value";
    ///
    /// async function loadAll(): Promise<string> {
    ///     return Promise.resolve("value");
    /// }
    ///
    /// function loadMaybe(cached: boolean): Promise<string> | string {
    ///     return cached ? "value" : Promise.resolve("value");
    /// }
    ///
    /// function count(): number {
    ///     return 1;
    /// }
    /// ```
    ///
    /// ## Options
    ///
    /// ### `allowAny`
    ///
    /// Default: `true`
    ///
    /// Whether functions whose return type is `any` or `unknown` are allowed
    /// to not be `async`. These functions might return a Promise. Set this
    /// option to `false` to report them.
    ///
    /// ```json,options
    /// {
    ///     "options": {
    ///         "allowAny": false
    ///     }
    /// }
    /// ```
    ///
    /// #### Invalid
    ///
    /// ```ts,expect_diagnostic,use_options,file=invalid-any.ts
    /// function parse(text: string): any {
    ///     return JSON.parse(text);
    /// }
    /// ```
    ///
    /// #### Valid
    ///
    /// ```ts,use_options,file=valid-any.ts
    /// async function parse(text: string): Promise<any> {
    ///     return JSON.parse(text);
    /// }
    /// ```
    ///
    /// ## See Also
    ///
    /// - If you want to report `async` functions that don't use `await`, see [`useAwait`](https://biomejs.dev/linter/rules/use-await/).
    pub UseAsyncPromiseFunction {
        version: "2.6.12",
        name: "useAsyncPromiseFunction",
        language: "ts",
        sources: &[RuleSource::EslintTypeScript("promise-function-async").inspired()],
        recommended: false,
        domains: &[RuleDomain::Types],
        fix_kind: FixKind::Unsafe,
    }
}

declare_node_union! {
    /// A function that can be made `async`.
    pub AnyAsyncCandidateFunction = AnyJsFunction | JsMethodClassMember | JsMethodObjectMember
}

/// What a function that isn't `async` returns.
pub enum MissingAsync {
    /// The function always returns a Promise.
    Promise,
    /// The function has no return type annotation and returns a Promise only
    /// some of the time.
    SometimesPromise,
    /// The function returns `any` or `unknown`.
    Any,
}

impl Rule for UseAsyncPromiseFunction {
    type Query = Typed<AnyAsyncCandidateFunction>;
    type State = MissingAsync;
    type Signals = Option<Self::State>;
    type Options = UseAsyncPromiseFunctionOptions;

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        let node = ctx.query();
        let return_type = match node {
            AnyAsyncCandidateFunction::AnyJsFunction(function) => {
                if function.is_async() || function.is_generator() || function.body().is_err() {
                    return None;
                }
                ctx.return_type_of_function(function)?
            }
            AnyAsyncCandidateFunction::JsMethodClassMember(method) => {
                if method.async_token().is_some() || method.star_token().is_some() {
                    return None;
                }
                let name = method.name().ok()?.name()?;
                if has_other_member_named(method, &name) {
                    return None;
                }
                match &name {
                    ClassMemberName::Public(name) => {
                        ctx.return_type_of_member(method.syntax(), name.text())?
                    }
                    ClassMemberName::Private(name) => ctx.return_type_of_member(
                        method.syntax(),
                        &format!("#{}", name.text()),
                    )?,
                }
            }
            AnyAsyncCandidateFunction::JsMethodObjectMember(method) => {
                if method.async_token().is_some() || method.star_token().is_some() {
                    return None;
                }
                let name = method.name().ok()?.name()?;
                ctx.return_type_of_member(method.syntax(), name.text())?
            }
        };

        if return_type.contains_any_or_unknown_keyword() {
            return (!ctx.options().allow_any()).then_some(MissingAsync::Any);
        }
        let has_annotation = return_type_annotation(node).is_some();
        match return_type.promise_variants()? {
            PromiseVariants::Single => Some(MissingAsync::Promise),
            // TypeScript requires the declared return type of an `async`
            // function to be a single `Promise<T>`, so an annotated union of
            // Promises can't be kept as is.
            PromiseVariants::All if !has_annotation => Some(MissingAsync::Promise),
            // An annotation that includes non-Promise types states that the
            // function intentionally doesn't always return a Promise.
            PromiseVariants::Some if !has_annotation => Some(MissingAsync::SometimesPromise),
            PromiseVariants::All | PromiseVariants::Some | PromiseVariants::None => None,
        }
    }

    fn diagnostic(ctx: &RuleContext<Self>, state: &Self::State) -> Option<RuleDiagnostic> {
        let node = ctx.query();
        let diagnostic = RuleDiagnostic::new(
            rule_category!(),
            head_range(node)?,
            match state {
                MissingAsync::Promise | MissingAsync::SometimesPromise => markup! {
                    "This function returns a Promise, but isn't "<Emphasis>"async"</Emphasis>"."
                },
                MissingAsync::Any => markup! {
                    "This function might return a Promise, but isn't "<Emphasis>"async"</Emphasis>"."
                },
            },
        )
        .note(markup! {
            "A function that returns a Promise without being "<Emphasis>"async"</Emphasis>" can either throw an error or return a rejected Promise, so callers have to handle both. An "<Emphasis>"async"</Emphasis>" function always reports errors through its Promise."
        });
        Some(match state {
            MissingAsync::Promise => diagnostic.note(markup! {
                "Add the "<Emphasis>"async"</Emphasis>" keyword to the function."
            }),
            MissingAsync::Any => diagnostic.note(markup! {
                "If the function returns a Promise, add the "<Emphasis>"async"</Emphasis>" keyword and change its return type to a Promise type. Otherwise, change its return type to the type it returns."
            }),
            MissingAsync::SometimesPromise => diagnostic.note(markup! {
                "Add the "<Emphasis>"async"</Emphasis>" keyword to the function. If the function is meant to return a Promise only some of the time, add a return type annotation that says so."
            }),
        })
    }

    fn action(ctx: &RuleContext<Self>, state: &Self::State) -> Option<JsRuleAction> {
        // A function returning `any` might not return a Promise at all, so
        // making it `async` could change what callers receive.
        if matches!(state, MissingAsync::Any) {
            return None;
        }
        let node = ctx.query();
        let mut mutation = ctx.root().begin();
        match node {
            AnyAsyncCandidateFunction::AnyJsFunction(function) => match function {
                AnyJsFunction::JsArrowFunctionExpression(arrow) => {
                    let fixed = if let Some(type_parameters) = arrow.type_parameters() {
                        let anchor = type_parameters.syntax().first_token()?;
                        arrow
                            .clone()
                            .with_type_parameters(Some(
                                type_parameters.with_leading_trivia_pieces([])?,
                            ))
                            .with_async_token(Some(make_async_token(&anchor)))
                    } else {
                        let parameters = arrow.parameters().ok()?;
                        let anchor = parameters.syntax().first_token()?;
                        arrow
                            .clone()
                            .with_parameters(parameters.with_leading_trivia_pieces([])?)
                            .with_async_token(Some(make_async_token(&anchor)))
                    };
                    mutation.replace_node(arrow.clone(), fixed);
                }
                AnyJsFunction::JsFunctionDeclaration(declaration) => {
                    let function_token = declaration.function_token().ok()?;
                    mutation.replace_node(
                        declaration.clone(),
                        declaration
                            .clone()
                            .with_async_token(Some(make_async_token(&function_token)))
                            .with_function_token(function_token.with_leading_trivia_pieces([])),
                    );
                }
                AnyJsFunction::JsFunctionExportDefaultDeclaration(declaration) => {
                    let function_token = declaration.function_token().ok()?;
                    mutation.replace_node(
                        declaration.clone(),
                        declaration
                            .clone()
                            .with_async_token(Some(make_async_token(&function_token)))
                            .with_function_token(function_token.with_leading_trivia_pieces([])),
                    );
                }
                AnyJsFunction::JsFunctionExpression(expression) => {
                    let function_token = expression.function_token().ok()?;
                    mutation.replace_node(
                        expression.clone(),
                        expression
                            .clone()
                            .with_async_token(Some(make_async_token(&function_token)))
                            .with_function_token(function_token.with_leading_trivia_pieces([])),
                    );
                }
            },
            // The `async` keyword goes after decorators and modifiers such as
            // `static`, directly before the method name.
            AnyAsyncCandidateFunction::JsMethodClassMember(method) => {
                let name = method.name().ok()?;
                let anchor = name.syntax().first_token()?;
                mutation.replace_node(
                    method.clone(),
                    method
                        .clone()
                        .with_async_token(Some(make_async_token(&anchor)))
                        .with_name(name.with_leading_trivia_pieces([])?),
                );
            }
            AnyAsyncCandidateFunction::JsMethodObjectMember(method) => {
                let name = method.name().ok()?;
                let anchor = name.syntax().first_token()?;
                mutation.replace_node(
                    method.clone(),
                    method
                        .clone()
                        .with_async_token(Some(make_async_token(&anchor)))
                        .with_name(name.with_leading_trivia_pieces([])?),
                );
            }
        }

        Some(JsRuleAction::new(
            ctx.metadata().action_category(ctx.category(), ctx.group()),
            ctx.metadata().applicability(),
            markup! { "Add the "<Emphasis>"async"</Emphasis>" keyword." }.to_owned(),
            mutation,
        ))
    }
}

/// Returns whether the class of `method` has another member with the same
/// name, such as a static method next to an instance method, or overload
/// signatures.
///
/// Members are looked up by name, so the return type found for `method` might
/// belong to one of these other members.
fn has_other_member_named(method: &JsMethodClassMember, name: &ClassMemberName) -> bool {
    method.syntax().parent().and_then(JsClassMemberList::cast).is_some_and(|members| {
        members.iter().any(|member| {
            member.syntax() != method.syntax()
                && member
                    .name()
                    .ok()
                    .flatten()
                    .and_then(|other| other.name())
                    .is_some_and(|other| other == *name)
        })
    })
}

fn return_type_annotation(node: &AnyAsyncCandidateFunction) -> Option<TsReturnTypeAnnotation> {
    match node {
        AnyAsyncCandidateFunction::AnyJsFunction(function) => function.return_type_annotation(),
        AnyAsyncCandidateFunction::JsMethodClassMember(method) => method.return_type_annotation(),
        AnyAsyncCandidateFunction::JsMethodObjectMember(method) => method.return_type_annotation(),
    }
}

/// Returns the range of the function's signature, from its start, or from the
/// method name, to the end of its return type annotation, its parameters, or
/// the `=>` of an arrow function.
fn head_range(node: &AnyAsyncCandidateFunction) -> Option<TextRange> {
    let (start, parameters_end) = match node {
        AnyAsyncCandidateFunction::AnyJsFunction(function) => {
            if let AnyJsFunction::JsArrowFunctionExpression(arrow) = function {
                return Some(TextRange::new(
                    arrow.syntax().text_trimmed_range().start(),
                    arrow.fat_arrow_token().ok()?.text_trimmed_range().end(),
                ));
            }
            (
                function.syntax().text_trimmed_range().start(),
                function.parameters().ok()?.syntax().text_trimmed_range().end(),
            )
        }
        AnyAsyncCandidateFunction::JsMethodClassMember(method) => (
            method.name().ok()?.syntax().text_trimmed_range().start(),
            method.parameters().ok()?.syntax().text_trimmed_range().end(),
        ),
        AnyAsyncCandidateFunction::JsMethodObjectMember(method) => (
            method.name().ok()?.syntax().text_trimmed_range().start(),
            method.parameters().ok()?.syntax().text_trimmed_range().end(),
        ),
    };
    let end = return_type_annotation(node)
        .map_or(parameters_end, |annotation| {
            annotation.syntax().text_trimmed_range().end()
        });
    Some(TextRange::new(start, end))
}

/// Creates an `async` token that takes over the leading trivia of `anchor`,
/// the token it's inserted before.
fn make_async_token(anchor: &JsSyntaxToken) -> JsSyntaxToken {
    make::token(T![async])
        .with_leading_trivia_pieces(anchor.leading_trivia().pieces())
        .with_trailing_space()
}
