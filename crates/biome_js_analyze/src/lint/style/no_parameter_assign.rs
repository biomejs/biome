use crate::services::semantic::Semantic;
use biome_analyze::{Rule, RuleDiagnostic, RuleSource, context::RuleContext, declare_lint_rule};
use biome_console::markup;
use biome_deserialize::TextRange;
use biome_diagnostics::Severity;
use biome_js_semantic::{Reference, ReferencesExtensions};
use biome_js_syntax::{
    AnyJsExpression, AnyJsMemberExpression, JsIdentifierBinding,
    assign_ext::AnyJsMemberAssignment, binding_ext::AnyJsBindingDeclaration,
};
use biome_rowan::AstNode;
use biome_rule_options::no_parameter_assign::{NoParameterAssignOptions, PropertyAssignmentMode};

declare_lint_rule! {
    /// Disallow reassigning `function` parameters.
    ///
    /// Assignment to `function` parameters can be misleading and confusing,
    /// as modifying parameters will also mutate the `arguments` object.
    /// It is often unintended and indicative of a programmer error.
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```js,expect_diagnostic
    /// function f(param) {
    ///     param = 13;
    /// }
    /// ```
    ///
    /// ```js,expect_diagnostic
    /// function f(param) {
    ///     param++;
    /// }
    /// ```
    ///
    /// ```js,expect_diagnostic
    /// function f(param) {
    ///     for (param of arr) {}
    /// }
    /// ```
    ///
    /// ```ts,expect_diagnostic
    /// class C {
    ///     constructor(readonly prop: number) {
    ///         prop++;
    ///     }
    /// }
    /// ```
    ///
    /// ### Valid
    ///
    /// ```js
    /// function f(param) {
    ///     let local = param;
    /// }
    /// ```
    ///
    /// ## Options
    ///
    /// ### propertyAssignment
    ///
    /// The `noParameterAssign` rule can be configured using the `propertyAssignment` option, which determines whether property assignments on function parameters are allowed or denied. By default, `propertyAssignment` is set to `allow`.
    ///
    /// ```json
    /// {
    ///     "options": {
    ///         "propertyAssignment": "allow"
    ///     }
    /// }
    /// ```
    ///
    /// - **allow**: Allows property assignments on function parameters. This is the default behavior.
    ///   - Example:
    ///
    /// ```json,options
    /// {
    ///     "options": {
    ///         "propertyAssignment": "allow"
    ///     }
    /// }
    /// ```
    ///
    /// ```js,use_options
    /// function update(obj) {
    ///     obj.key = "value"; // No diagnostic
    /// }
    /// ```
    ///
    /// - **deny**: Disallows property assignments on function parameters, enforcing stricter immutability.
    ///   - Example:
    ///
    /// ```json,options
    /// {
    ///     "options": {
    ///         "propertyAssignment": "deny"
    ///     }
    /// }
    /// ```
    ///
    /// ```js,use_options,expect_diagnostic
    /// function update(obj) {
    ///     obj.key = "value"; // Diagnostic: Assignment to a property of function parameter is not allowed.
    /// }
    /// ```
    pub NoParameterAssign {
        version: "1.0.0",
        name: "noParameterAssign",
        language: "js",
        sources: &[RuleSource::Eslint("no-param-reassign").same()],
        recommended: false,
        severity: Severity::Warning,
    }
}

impl Rule for NoParameterAssign {
    type Query = Semantic<JsIdentifierBinding>;
    type State = ProblemType;
    type Signals = Vec<Self::State>;
    type Options = NoParameterAssignOptions;

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        let binding = ctx.query();
        let mut signals = Vec::new();
        let model = ctx.model();

        if let Some(mut declaration) = binding.declaration() {
            // Rest bindings collect a fresh array or object, but values destructured
            // from it can still refer to objects passed by the caller.
            let is_rest_copy = matches!(
                declaration,
                AnyJsBindingDeclaration::JsRestParameter(_)
                    | AnyJsBindingDeclaration::JsArrayBindingPatternRestElement(_)
                    | AnyJsBindingDeclaration::JsObjectBindingPatternRest(_)
            );
            while let Some(parent) = declaration.parent_binding_pattern_declaration() {
                declaration = parent;
            }

            let options = ctx.options();
            if options.property_assignment == Some(PropertyAssignmentMode::Deny)
                && matches!(
                    declaration,
                    AnyJsBindingDeclaration::JsFormalParameter(_)
                        | AnyJsBindingDeclaration::JsRestParameter(_)
                )
            {
                signals.extend(binding.all_reads(model).filter_map(|reference| {
                    property_assignment_range(&reference, is_rest_copy)
                        .map(ProblemType::PropertyAssignment)
                }));
            }

            if matches!(
                declaration,
                AnyJsBindingDeclaration::JsFormalParameter(_)
                    | AnyJsBindingDeclaration::JsRestParameter(_)
                    | AnyJsBindingDeclaration::JsArrowFunctionExpression(_)
                    | AnyJsBindingDeclaration::TsPropertyParameter(_)
            ) {
                let param_reassignments: Vec<_> = binding
                    .all_writes(model)
                    .map(|expression| {
                        ProblemType::ParameterAssignment(expression.syntax().text_trimmed_range())
                    })
                    .collect();

                signals.extend(param_reassignments);
            }
        }

        signals
    }

    fn diagnostic(ctx: &RuleContext<Self>, state: &Self::State) -> Option<RuleDiagnostic> {
        match state {
            ProblemType::ParameterAssignment(text_range) => Some(
                RuleDiagnostic::new(
                    rule_category!(),
                    text_range,
                    markup! {
                        "Assigning a "<Emphasis>"function parameter"</Emphasis>" is confusing."
                    },
                )
                    .detail(
                        ctx.query().syntax().text_trimmed_range(),
                        markup! {
                        "The "<Emphasis>"parameter"</Emphasis>" is declared here:"
                    },
                    )
                    .note(markup! {
                    "Developers usually expect function parameters to be readonly. To align with this expectation, use a local variable instead."
                }),
            ),

            ProblemType::PropertyAssignment(text_range) => {
                Some(
                    RuleDiagnostic::new(
                        rule_category!(),
                        text_range,
                        markup! {
                        "Assigning to a "<Emphasis>"property of a function parameter"</Emphasis>" is confusing."
                    })
                        .note(markup! {"Function callers usually don't expect the parameters they pass in to be modified. To avoid mutation, create a new instance and return it to the caller."}),
                )
            }
        }
    }
}

fn property_assignment_range(reference: &Reference, mut is_rest_copy: bool) -> Option<TextRange> {
    let mut object = AnyJsExpression::cast(reference.syntax().parent()?)?.outer_expression()?;
    while let Some(member) = object.parent::<AnyJsMemberExpression>() {
        if member.object().ok()? != object {
            return None;
        }
        object = AnyJsExpression::from(member).outer_expression()?;
        is_rest_copy = false;
    }

    let assignment = object.parent::<AnyJsMemberAssignment>()?;
    if is_rest_copy || assignment.object().ok()? != object {
        return None;
    }
    Some(object.syntax().text_trimmed_range())
}

#[derive(Debug)]
pub enum ProblemType {
    ParameterAssignment(TextRange),
    PropertyAssignment(TextRange),
}
