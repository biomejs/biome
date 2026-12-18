use biome_analyze::{Rule, RuleDiagnostic, RuleSource, context::RuleContext, declare_lint_rule};
use biome_console::markup;
use biome_diagnostics::Severity;
use biome_js_syntax::{
    AnyJsArrowFunctionParameters, AnyJsBinding, AnyJsBindingPattern, AnyJsExpression,
    AnyJsFormalParameter, AnyJsParameter, JsIdentifierBinding, JsNewExpression, JsParameters,
};
use biome_rowan::{AstNode, AstSeparatedList};
use biome_rule_options::use_promise_param_names::UsePromiseParamNamesOptions;

use crate::services::semantic::Semantic;

declare_lint_rule! {
    /// Enforce standard names for the parameters of the function passed to `new Promise()`.
    ///
    /// When you create a Promise with `new Promise()`, you pass it a function called the _executor_.
    /// The executor receives two functions as parameters: the first one completes the Promise with a value,
    /// and the second one fails it with an error.
    ///
    /// Naming these parameters `resolve` and `reject`, in this order, makes it clear what each one does.
    /// Other names, or the same names in the wrong order, make it easy to call the wrong function by mistake.
    ///
    /// A leading underscore is allowed, such as `_resolve`, to mark a parameter that isn't used.
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```js,expect_diagnostic
    /// new Promise((reject) => {});
    /// ```
    ///
    /// ```js,expect_diagnostic
    /// new Promise(function (resolve, fail) {});
    /// ```
    ///
    /// ```js,expect_diagnostic
    /// new Promise((_, reject) => {});
    /// ```
    ///
    /// ### Valid
    ///
    /// ```js
    /// new Promise((resolve) => {});
    /// new Promise((resolve, reject) => {});
    /// new Promise(function (_resolve, _reject) {});
    /// ```
    ///
    /// ## Options
    ///
    /// ### `resolveNames`
    ///
    /// Type: `string[]`
    ///
    /// Default: `["resolve"]`
    ///
    /// The names allowed for the first parameter.
    /// Each name is also allowed with a leading underscore.
    /// An empty list allows any name.
    ///
    /// ```json,options
    /// {
    ///     "options": {
    ///         "resolveNames": ["resolve", "ok"]
    ///     }
    /// }
    /// ```
    ///
    /// #### Invalid
    ///
    /// ```js,expect_diagnostic,use_options
    /// new Promise((done) => {});
    /// ```
    ///
    /// #### Valid
    ///
    /// ```js,use_options
    /// new Promise((ok) => {});
    /// new Promise((resolve) => {});
    /// ```
    ///
    /// ### `rejectNames`
    ///
    /// Type: `string[]`
    ///
    /// Default: `["reject"]`
    ///
    /// The names allowed for the second parameter.
    /// Each name is also allowed with a leading underscore.
    /// An empty list allows any name.
    ///
    /// ```json,options
    /// {
    ///     "options": {
    ///         "rejectNames": ["fail"]
    ///     }
    /// }
    /// ```
    ///
    /// #### Invalid
    ///
    /// ```js,expect_diagnostic,use_options
    /// new Promise((resolve, reject) => {});
    /// ```
    ///
    /// #### Valid
    ///
    /// ```js,use_options
    /// new Promise((resolve, fail) => {});
    /// ```
    ///
    /// ## See Also
    ///
    /// - To disallow returning values from the executor, see [`noPromiseExecutorReturn`](https://biomejs.dev/linter/rules/no-promise-executor-return/).
    ///
    pub UsePromiseParamNames {
        version: "2.6.11",
        name: "usePromiseParamNames",
        language: "js",
        sources: &[RuleSource::EslintPromise("param-names").same()],
        recommended: true,
        severity: Severity::Warning,
    }
}

/// The position of a parameter of the function passed to `new Promise()`.
#[derive(Clone, Copy)]
pub enum ExecutorParam {
    /// The first parameter, which completes the Promise with a value.
    Resolve,
    /// The second parameter, which fails the Promise with an error.
    Reject,
}

impl ExecutorParam {
    const fn position(self) -> &'static str {
        match self {
            Self::Resolve => "first",
            Self::Reject => "second",
        }
    }

    const fn purpose(self) -> &'static str {
        match self {
            Self::Resolve => "completes the Promise with a value",
            Self::Reject => "fails the Promise with an error",
        }
    }
}

impl Rule for UsePromiseParamNames {
    type Query = Semantic<JsNewExpression>;
    /// A parameter of the executor with a name that isn't allowed, and its position.
    type State = (JsIdentifierBinding, ExecutorParam);
    type Signals = Box<[Self::State]>;
    type Options = UsePromiseParamNamesOptions;

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        let Some((resolve, reject)) = find_executor_params(ctx) else {
            return Box::default();
        };
        let options = ctx.options();
        let resolve = resolve.filter(|binding| !is_allowed(binding, options.resolve_names()));
        let reject = reject.filter(|binding| !is_allowed(binding, options.reject_names()));
        resolve
            .map(|binding| (binding, ExecutorParam::Resolve))
            .into_iter()
            .chain(reject.map(|binding| (binding, ExecutorParam::Reject)))
            .collect()
    }

    fn diagnostic(ctx: &RuleContext<Self>, state: &Self::State) -> Option<RuleDiagnostic> {
        let (binding, param) = state;
        let name = binding.name_token().ok()?;
        let options = ctx.options();
        let diagnostic = RuleDiagnostic::new(
            rule_category!(),
            binding.range(),
            markup! {
                "The "{param.position()}" parameter of the function passed to "<Emphasis>"new Promise()"</Emphasis>" is named "<Emphasis>{name.text_trimmed()}</Emphasis>"."
            },
        )
        .note(markup! {
            "This parameter "{param.purpose()}". A standard name makes it clear which function does what, and helps avoid calling the wrong one."
        });
        Some(match param {
            ExecutorParam::Resolve => diagnostic.note(markup! {
                "Rename this parameter to "{AllowedNames(options.resolve_names())}"."
            }),
            ExecutorParam::Reject => diagnostic.note(markup! {
                "Rename this parameter to "{AllowedNames(options.reject_names())}"."
            }),
        })
    }
}

/// Returns the identifiers of the first two parameters of the executor if the
/// query is `new Promise(executor)` and `Promise` refers to the global.
/// Parameters that aren't plain identifiers, such as rest parameters and
/// destructuring patterns, are returned as `None`.
fn find_executor_params(
    ctx: &RuleContext<UsePromiseParamNames>,
) -> Option<(Option<JsIdentifierBinding>, Option<JsIdentifierBinding>)> {
    let new_expression = ctx.query();
    let callee = new_expression.callee().ok()?.omit_parentheses();
    let reference = callee.as_js_identifier_expression()?.name().ok()?;
    if reference.value_token().ok()?.text_trimmed() != "Promise"
        || ctx.model().binding(&reference).is_some()
    {
        return None;
    }
    let first_argument = new_expression.arguments()?.args().iter().next()?.ok()?;
    let parameters = match first_argument.as_any_js_expression()?.clone().omit_parentheses() {
        AnyJsExpression::JsFunctionExpression(function) => function.parameters().ok()?,
        AnyJsExpression::JsArrowFunctionExpression(arrow) => match arrow.parameters().ok()? {
            AnyJsArrowFunctionParameters::AnyJsBinding(AnyJsBinding::JsIdentifierBinding(
                binding,
            )) => return Some((Some(binding), None)),
            AnyJsArrowFunctionParameters::AnyJsBinding(_) => return None,
            AnyJsArrowFunctionParameters::JsParameters(parameters) => parameters,
        },
        _ => return None,
    };
    let mut identifiers = executor_param_identifiers(&parameters);
    Some((identifiers.next().flatten(), identifiers.next().flatten()))
}

/// Yields, for each runtime parameter in order, its identifier if the parameter
/// is a plain identifier. A TypeScript `this` parameter isn't passed at runtime,
/// so it's skipped.
fn executor_param_identifiers(
    parameters: &JsParameters,
) -> impl Iterator<Item = Option<JsIdentifierBinding>> {
    parameters
        .items()
        .iter()
        .filter_map(Result::ok)
        .filter(|parameter| !matches!(parameter, AnyJsParameter::TsThisParameter(_)))
        .map(|parameter| match parameter {
            AnyJsParameter::AnyJsFormalParameter(AnyJsFormalParameter::JsFormalParameter(
                parameter,
            )) => match parameter.binding().ok()? {
                AnyJsBindingPattern::AnyJsBinding(AnyJsBinding::JsIdentifierBinding(binding)) => {
                    Some(binding)
                }
                _ => None,
            },
            _ => None,
        })
}

/// Returns `true` if the name of `binding`, either as written or with one
/// leading underscore removed, is in `allowed_names`, or if `allowed_names` is
/// empty.
fn is_allowed<'a>(
    binding: &JsIdentifierBinding,
    mut allowed_names: impl Iterator<Item = &'a str> + Clone,
) -> bool {
    if allowed_names.clone().next().is_none() {
        return true;
    }
    let Ok(token) = binding.name_token() else {
        return true;
    };
    let name = token.text_trimmed();
    let unprefixed = name.strip_prefix('_');
    allowed_names.any(|allowed| allowed == name || unprefixed == Some(allowed))
}

/// Writes a list of names as `a`, `a or b`, or `one of: a, b, c`.
struct AllowedNames<I>(I);

impl<'a, I: Iterator<Item = &'a str> + Clone> biome_console::fmt::Display for AllowedNames<I> {
    fn fmt(&self, fmt: &mut biome_console::fmt::Formatter<'_>) -> std::io::Result<()> {
        let count = self.0.clone().count();
        if count > 2 {
            fmt.write_str("one of: ")?;
        }
        for (index, name) in self.0.clone().enumerate() {
            if index > 0 {
                fmt.write_str(if count == 2 { " or " } else { ", " })?;
            }
            fmt.write_markup(markup! { <Emphasis>{name}</Emphasis> })?;
        }
        Ok(())
    }
}
