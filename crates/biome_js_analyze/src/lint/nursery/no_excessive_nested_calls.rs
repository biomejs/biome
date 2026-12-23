use biome_analyze::{Ast, Rule, RuleDiagnostic, RuleSource, context::RuleContext, declare_lint_rule};
use biome_console::markup;
use biome_diagnostics::Severity;
use biome_js_syntax::{
    AnyJsClass, AnyJsFunction, JsCallArguments, JsFormalParameter, JsFunctionBody, JsLanguage,
    JsNewOrCallExpression, JsParameters, JsxElement, JsxFragment, JsxSelfClosingElement,
};
use biome_rowan::{AstNode, SyntaxKindSet};
use biome_rule_options::no_excessive_nested_calls::NoExcessiveNestedCallsOptions;

declare_lint_rule! {
    /// Enforce a maximum depth for calls nested inside the arguments of other calls.
    ///
    /// Deeply nested calls such as `foo(bar(baz(qux())))` can be hard to read. Consider storing
    /// intermediate results in variables with descriptive names.
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```js,expect_diagnostic
    /// foo(bar(baz(qux())));
    /// ```
    ///
    /// ```js,expect_diagnostic
    /// new Foo(new Bar(new Baz(new Qux())));
    /// ```
    ///
    /// ```js,expect_diagnostic
    /// foo({ value: bar(baz(qux())) });
    /// ```
    ///
    /// ### Valid
    ///
    /// ```js
    /// const value = baz(qux());
    /// foo(bar(value));
    ///
    /// query().filter().map().toArray();
    ///
    /// foo(() => bar(baz(qux())));
    /// ```
    ///
    /// ## Options
    ///
    /// ### `max`
    ///
    /// Default: `3`
    ///
    /// The maximum number of calls that can be nested inside each other's arguments.
    /// The value must be at least `1`.
    ///
    /// ```json,options
    /// {
    ///     "options": {
    ///         "max": 2
    ///     }
    /// }
    /// ```
    ///
    /// #### Invalid
    ///
    /// ```js,use_options,expect_diagnostic
    /// foo(bar(baz()));
    /// ```
    ///
    /// #### Valid
    ///
    /// ```js,use_options
    /// foo(bar());
    /// ```
    ///
    pub NoExcessiveNestedCalls {
        version: "2.6.12",
        name: "noExcessiveNestedCalls",
        language: "js",
        sources: &[RuleSource::EslintUnicorn("max-nested-calls").inspired()],
        severity: Severity::Warning,
        recommended: false,
    }
}

impl Rule for NoExcessiveNestedCalls {
    type Query = Ast<JsNewOrCallExpression>;
    type State = ();
    type Signals = Option<Self::State>;
    type Options = NoExcessiveNestedCallsOptions;

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        let call = ctx.query();
        let max = usize::from(ctx.options().max().get());

        let mut ancestors = call
            .syntax()
            .ancestors()
            .skip(1)
            .take_while(|ancestor| !NESTING_BOUNDARY_KINDS.matches(ancestor.kind()))
            .filter(|ancestor| CALL_PART_KINDS.matches(ancestor.kind()));

        // A call that reaches another call before reaching any arguments is part of that call's
        // callee, as `a()` is in `a().b()`. Both are nested equally deep, so only the outer call
        // is reported.
        let first = ancestors.next();
        if first
            .as_ref()
            .is_some_and(|ancestor| JsNewOrCallExpression::can_cast(ancestor.kind()))
        {
            return None;
        }

        // Only the call at exactly `max + 1` levels is reported. Every call nested deeper sits
        // inside the arguments of such a call, so counting stops one level past it.
        let enclosing_calls = first
            .into_iter()
            .chain(ancestors)
            .filter_map(JsCallArguments::cast)
            .filter(is_arguments_of_call)
            .take(max + 1)
            .count();

        (enclosing_calls == max).then_some(())
    }

    fn diagnostic(ctx: &RuleContext<Self>, _state: &Self::State) -> Option<RuleDiagnostic> {
        let max = ctx.options().max();
        Some(
            RuleDiagnostic::new(
                rule_category!(),
                ctx.query().range(),
                markup! {
                    "This call is nested too deeply inside the arguments of other calls."
                },
            )
            .note(markup! {
                "Deeply nested calls are hard to read, because they have to be read from the inside out. The configured maximum is "{max.get()}"."
            })
            .note(markup! {
                "Store the result of this call in a variable with a descriptive name, and pass the variable instead."
            }),
        )
    }
}

/// Returns `true` if `arguments` belong to a call or `new` expression. Arguments of
/// `import()` aren't counted.
fn is_arguments_of_call(arguments: &JsCallArguments) -> bool {
    arguments.parent::<JsNewOrCallExpression>().is_some()
}

/// The calls, and the arguments that decide how deeply a call is nested.
const CALL_PART_KINDS: SyntaxKindSet<JsLanguage> =
    JsNewOrCallExpression::KIND_SET.union(JsCallArguments::KIND_SET);

/// The nodes that start counting nested calls from one again. Their contents run separately from
/// the expression around them, or are visually separated from it in the case of JSX.
///
/// Object methods, getters, and setters are bounded by their parameters and body rather than the
/// whole member, so that calls in a computed key such as `{ [foo()]() {} }` still count.
const NESTING_BOUNDARY_KINDS: SyntaxKindSet<JsLanguage> = AnyJsFunction::KIND_SET
    .union(JsParameters::KIND_SET)
    .union(JsFormalParameter::KIND_SET)
    .union(JsFunctionBody::KIND_SET)
    .union(AnyJsClass::KIND_SET)
    .union(JsxElement::KIND_SET)
    .union(JsxSelfClosingElement::KIND_SET)
    .union(JsxFragment::KIND_SET);
