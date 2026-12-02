use biome_analyze::{Rule, RuleDiagnostic, RuleSource, context::RuleContext, declare_lint_rule};
use biome_console::markup;
use biome_js_semantic::SemanticModel;
use biome_js_syntax::{
    AnyJsBindingPattern, AnyJsExpression, AnyJsObjectMember, JsCatchClause,
    JsIdentifierBinding, JsReferenceIdentifier, JsThrowStatement, global_identifier,
};
use biome_rowan::{AstNode, AstSeparatedList, TextRange};
use biome_rule_options::use_error_cause::UseErrorCauseOptions;

use crate::services::semantic::Semantic;

declare_lint_rule! {
    /// Enforce that `new Error()` is thrown with the original error as `cause`.
    ///
    /// When catching and rethrowing an error, it's recommended to wrap the original error in a new `Error` object to preserve the original error's stack trace and context. The original error should be passed as the `cause` property of the new `Error` object.
    ///
    /// This rule enforces that practice, helping to maintain a clear and traceable error propagation chain, which is crucial for effective debugging.
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```js,expect_diagnostic
    /// try {
    ///   // ...
    /// } catch (err) {
    ///   throw new Error(err.message);
    /// }
    /// ```
    ///
    /// ```js,expect_diagnostic
    /// try {
    ///     doSomething();
    /// } catch {
    ///     throw new Error("Something went wrong");
    /// }
    /// ```
    ///
    /// ```js,expect_diagnostic
    /// try {
    ///   // ...
    /// } catch ({ message }) {
    ///   throw new Error(message);
    /// }
    /// ```
    ///
    /// Cause error is being shadowed by a closer scoped redeclaration.
    /// ```js,expect_diagnostic
    /// try {
    ///     doSomething();
    /// } catch (error) {
    ///     if (whatever) {
    ///         const error = anotherError; // This declaration shadows the caught error.
    ///         throw new Error("Something went wrong", { cause: error });
    ///     }
    /// }
    /// ```
    ///
    /// ### Valid
    ///
    /// ```js
    /// try {
    ///   // ...
    /// } catch (err) {
    ///   throw new Error("Something went wrong", { cause: err });
    /// }
    ///
    /// try {
    ///     throw "Not a rethrow, so it's ignored when nested";
    /// } catch (err) {
    ///     const fn = () => {
    ///         throw new Error("New unrelated error");
    ///     }
    ///     fn();
    /// }
    /// ```
    ///
    /// ## Options
    ///
    /// The following options are available:
    ///
    /// ### `requireCatchParameter`
    ///
    /// If `true`, the rule will report a diagnostic for a `throw` statement inside an empty `catch {}` block, recommending that the error be caught in a parameter.
    ///
    /// Default: `true`
    ///
    /// ```json,options
    /// {
    ///     "options": {
    ///         "requireCatchParameter": false
    ///     }
    /// }
    /// ```
    ///
    /// This option is enabled by default, meaning the following code is considered invalid:
    ///
    /// ```js,expect_diagnostic
    /// try {
    ///     doSomething();
    /// } catch {
    ///     throw new Error("Something went wrong");
    /// }
    /// ```
    ///
    /// To disable this check, you would set the option to `false`:
    ///
    /// ```js,use_options
    /// try {
    ///     doSomething();
    /// } catch {
    ///     throw new Error("Something went wrong");
    /// }
    /// ```
    ///
    pub UseErrorCause {
        version: "2.3.12",
        name: "useErrorCause",
        language: "js",
        recommended: false,
        sources: &[RuleSource::Eslint("preserve-caught-error").same()],
    }
}

#[derive(Debug, Clone, Copy)]
pub enum State {
    WithoutCause(TextRange),
    NoErrorBinding(TextRange),
    ShadowedCause {
        cause_range: TextRange,
        catch_binding_range: TextRange,
    },
    DestructuringBinding(TextRange),
}

impl Rule for UseErrorCause {
    type Query = Semantic<JsThrowStatement>;
    type State = State;
    type Signals = Option<Self::State>;
    type Options = UseErrorCauseOptions;

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        let throw_statement = ctx.query();
        let options = ctx.options();
        let model = ctx.model();

        let catch_clause = throw_statement
            .syntax()
            .ancestors()
            .find_map(JsCatchClause::cast)?;

        let throw_syntax = throw_statement.syntax();
        for ancestor in throw_syntax.ancestors() {
            // Stop traversing once we reach the catch clause itself
            if ancestor == *catch_clause.syntax() {
                break;
            }

            // Check for function-like nodes that introduce a new scope
            if biome_js_syntax::AnyJsFunction::can_cast(ancestor.kind())
                || biome_js_syntax::JsClassDeclaration::can_cast(ancestor.kind())
                || biome_js_syntax::JsClassExpression::can_cast(ancestor.kind())
                || biome_js_syntax::JsMethodObjectMember::can_cast(ancestor.kind())
            {
                // The throw is inside a function/method/class defined within the catch block.
                // This is likely an independent error and should be ignored by this rule.
                return None;
            }
        }

        if let Some(catch_declaration) = catch_clause.declaration() {
            let binding = catch_declaration.binding().ok()?;
            match binding {
                AnyJsBindingPattern::AnyJsBinding(catch_error_binding) => {
                    let identifier_binding = catch_error_binding.as_js_identifier_binding()?;

                    let thrown_expression = throw_statement.argument().ok()?;

                    let Some(new_expression) = thrown_expression.as_js_new_expression() else {
                        // Not a `new` expression, so the rule does not apply. This handles `throw e;` cases.
                        return None;
                    };

                    let Some(arguments) = new_expression.arguments() else {
                        return Some(State::WithoutCause(throw_statement.range()));
                    };
                    let args = arguments.args();

                    let options_position = new_expression
                        .callee()
                        .ok()
                        .and_then(|callee| builtin_error_options_position(callee, model));
                    let mut shadowed_cause = None;
                    for (position, arg) in args.iter().enumerate() {
                        if options_position.is_some_and(|expected| position != expected) {
                            continue;
                        }
                        let Some(obj_expr) = arg.ok().and_then(|arg| {
                            arg.as_any_js_expression()
                                .and_then(|expr| expr.clone().omit_parentheses().as_js_object_expression().cloned())
                        }) else {
                            continue;
                        };

                    for member in obj_expr.members().iter().flatten() {
                        match member {
                            AnyJsObjectMember::JsPropertyObjectMember(prop) => {
                                let is_cause_prop = prop
                                    .name()
                                    .ok()
                                    .and_then(|name_node| name_node.name())
                                    .is_some_and(|name| name == "cause");

                                if is_cause_prop && let Ok(value) = prop.value() {
                                    match is_cause_value_correct_error(
                                        &value,
                                        identifier_binding,
                                        model,
                                    ) {
                                        CauseValueCheckResult::Correct => return None,
                                        CauseValueCheckResult::Shadowed => {
                                            shadowed_cause = Some(State::ShadowedCause {
                                                cause_range: value.range(),
                                                catch_binding_range: identifier_binding.range(),
                                            });
                                        }
                                        CauseValueCheckResult::Incorrect => {
                                            // Continue checking other properties, another `cause` might be present.
                                            // This is unlikely to be valid JS, but we handle it.
                                        }
                                    }
                                }
                            }
                            AnyJsObjectMember::JsShorthandPropertyObjectMember(prop) => {
                                if let Ok(cause_reference) = prop.name()
                                    && cause_reference
                                        .value_token()
                                        .is_ok_and(|token| token.text_trimmed() == "cause")
                                {
                                    match is_cause_reference_correct_error(
                                        &cause_reference,
                                        identifier_binding,
                                        model,
                                    ) {
                                        CauseValueCheckResult::Correct => return None,
                                        CauseValueCheckResult::Shadowed => {
                                            shadowed_cause = Some(State::ShadowedCause {
                                                cause_range: cause_reference.range(),
                                                catch_binding_range: identifier_binding.range(),
                                            });
                                        }
                                        CauseValueCheckResult::Incorrect => {
                                            // Continue checking other properties, another `cause` might be present.
                                        }
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                    }

                    // If no valid cause was found after checking all members, it's a violation.
                    shadowed_cause.or(Some(State::WithoutCause(throw_statement.range())))
                }
                AnyJsBindingPattern::JsArrayBindingPattern(_)
                | AnyJsBindingPattern::JsObjectBindingPattern(_) => {
                    Some(State::DestructuringBinding(binding.range()))
                }
            }
        } else {
            if !options.require_catch_parameter {
                return None;
            }
            // This is the case `catch {}`.
            // Any `throw` inside is a problem.
            Some(State::NoErrorBinding(throw_statement.range()))
        }
    }

    fn diagnostic(_ctx: &RuleContext<Self>, state: &Self::State) -> Option<RuleDiagnostic> {
        match state {
            State::WithoutCause(range) => Some(
                RuleDiagnostic::new(
                    rule_category!(),
                    range,
                    markup! {
                        "The original error is not passed to the new `Error` object."
                    },
                )
                .note(markup! {
                    "Without the original error as its `cause`, the stack trace and context of the first failure are lost. This makes the failure harder to trace."
                })
                .note(markup! {
                    "Pass the original error in the `cause` option, for example `new Error(\"message\", { cause: error })`."
                }),
            ),
            State::ShadowedCause {
                cause_range,
                catch_binding_range,
            } => Some(
                RuleDiagnostic::new(
                    rule_category!(),
                    cause_range,
                    markup! {
                        "The `cause` property is shadowing the original error from the `catch` clause."
                    },
                )
                .detail(
                    catch_binding_range,
                    "The original error is declared here.",
                )
                .note(markup! {
                    "The `cause` refers to a different value than the caught error, so the original error is still lost."
                })
                .note(markup! {
                    "Rename the variable that shadows the caught error, or pass the caught error as the `cause`."
                }),
            ),
            State::NoErrorBinding(range) => Some(
                RuleDiagnostic::new(
                    rule_category!(),
                    range,
                    markup! {
                        "The original error is discarded because the `catch` clause has no parameter."
                    },
                )
                .note(markup! {
                    "Without a parameter, the code cannot access the original error, so its details are lost."
                })
                .note(markup! {
                    "Add a parameter to the `catch` clause and pass it as the `cause` of the new error."
                }),
            ),
            State::DestructuringBinding(range) => Some(
                RuleDiagnostic::new(
                    rule_category!(),
                    range,
                    markup! {
                        "The error is destructured in the `catch` clause."
                    },
                )
                .note(markup! {
                    "Destructuring can lose information from the error object, such as the stack trace. The original error also cannot be passed as the `cause`."
                })
                .note(markup! {
                    "Catch the error in a single variable, read its properties from that variable, and pass the variable as the `cause`."
                }),
            ),
        }
    }
}

enum CauseValueCheckResult {
    Correct,
    Shadowed,
    Incorrect,
}

/// Returns the index of the options argument when `callee` is a global built-in error
/// constructor, such as `Error` or `globalThis.AggregateError`.
fn builtin_error_options_position(
    callee: AnyJsExpression,
    model: &SemanticModel,
) -> Option<usize> {
    let (reference, name) = callee
        .omit_parentheses()
        .as_any_global_identifier_expression()
        .and_then(|expr| global_identifier(&expr))?;
    if model.binding(&reference).is_some() {
        return None;
    }
    match name.text() {
        "Error" | "EvalError" | "RangeError" | "ReferenceError" | "SyntaxError" | "TypeError"
        | "URIError" => Some(1),
        "AggregateError" => Some(2),
        _ => None,
    }
}

fn is_cause_value_correct_error(
    value: &biome_js_syntax::AnyJsExpression,
    catch_error_binding: &JsIdentifierBinding,
    model: &SemanticModel,
) -> CauseValueCheckResult {
    let Some(cause_identifier_expr) = value.as_js_identifier_expression() else {
        return CauseValueCheckResult::Incorrect;
    };
    let Ok(cause_reference) = cause_identifier_expr.name() else {
        return CauseValueCheckResult::Incorrect;
    };

    is_cause_reference_correct_error(&cause_reference, catch_error_binding, model)
}

fn is_cause_reference_correct_error(
    cause_reference: &JsReferenceIdentifier,
    catch_error_binding: &JsIdentifierBinding,
    model: &SemanticModel,
) -> CauseValueCheckResult {
    let cause_name = cause_reference.value_token().ok();
    let catch_name = catch_error_binding.name_token().ok();

    let Some(cause_binding) = model.binding(cause_reference) else {
        if cause_name.as_ref().map(|t| t.text_trimmed())
            == catch_name.as_ref().map(|t| t.text_trimmed())
        {
            // Fall back to textual equality when semantic binding data is unavailable.
            return CauseValueCheckResult::Correct;
        }

        return CauseValueCheckResult::Incorrect;
    };

    let catch_binding = model.as_binding(catch_error_binding);

    let is_enclosing_catch = cause_reference
        .syntax()
        .ancestors()
        .take_while(|ancestor| {
            !biome_js_syntax::AnyJsFunction::can_cast(ancestor.kind())
                && !biome_js_syntax::JsClassDeclaration::can_cast(ancestor.kind())
                && !biome_js_syntax::JsClassExpression::can_cast(ancestor.kind())
                && !biome_js_syntax::JsMethodObjectMember::can_cast(ancestor.kind())
        })
        .filter_map(JsCatchClause::cast)
        .filter_map(|clause| clause.declaration()?.binding().ok())
        .filter_map(|binding| match binding {
            AnyJsBindingPattern::AnyJsBinding(binding) => {
                binding.as_js_identifier_binding().cloned()
            }
            _ => None,
        })
        .any(|binding| model.as_binding(&binding) == cause_binding);

    if cause_binding == catch_binding || is_enclosing_catch {
        CauseValueCheckResult::Correct
    } else {
        if cause_name.as_ref().map(|t| t.text_trimmed())
            == catch_name.as_ref().map(|t| t.text_trimmed())
        {
            CauseValueCheckResult::Shadowed
        } else {
            CauseValueCheckResult::Incorrect
        }
    }
}
