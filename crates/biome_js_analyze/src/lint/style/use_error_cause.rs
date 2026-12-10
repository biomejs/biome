use biome_analyze::{
    FixKind, Rule, RuleDiagnostic, RuleSource, context::RuleContext, declare_lint_rule,
};
use biome_console::markup;
use biome_js_factory::make;
use biome_js_semantic::SemanticModel;
use biome_js_syntax::{
    AnyJsBindingPattern, AnyJsCallArgument, AnyJsExpression, AnyJsObjectMember, JsCatchClause,
    JsIdentifierBinding, JsReferenceIdentifier, JsSyntaxKind, JsThrowStatement, T,
    global_identifier, unescape_js_identifier,
};
use biome_rowan::{AstNode, AstSeparatedList, BatchMutationExt, TextRange, WalkEvent};
use biome_rule_options::use_error_cause::UseErrorCauseOptions;
use rustc_hash::FxHashSet;

use crate::JsRuleAction;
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
        fix_kind: FixKind::Unsafe,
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
                            arg.as_any_js_expression().and_then(|expr| {
                                expr.clone()
                                    .omit_parentheses()
                                    .as_js_object_expression()
                                    .cloned()
                            })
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

    fn action(ctx: &RuleContext<Self>, state: &Self::State) -> Option<JsRuleAction> {
        if !matches!(state, State::WithoutCause(_) | State::NoErrorBinding(_)) {
            return None;
        }
        let throw_statement = ctx.query();
        let catch = throw_statement
            .syntax()
            .ancestors()
            .find_map(JsCatchClause::cast)?;
        let model = ctx.model();
        let (name, add_binding) = if let Some(declaration) = catch.declaration() {
            let AnyJsBindingPattern::AnyJsBinding(binding) = declaration.binding().ok()? else {
                return None;
            };
            let binding = binding.as_js_identifier_binding()?;
            let name = binding.name_token().ok()?;
            let resolved = model
                .scope(throw_statement.syntax())
                .ancestors()
                .find_map(|scope| scope.get_binding(name.text_trimmed()))?;
            if resolved != model.as_binding(binding) {
                return None;
            }
            (name.text_trimmed().to_owned(), false)
        } else {
            if catch
                .syntax()
                .preorder_of_kinds(JsThrowStatement::KIND_SET)
                .filter(|event| matches!(event, WalkEvent::Enter(_)))
                .take(2)
                .count()
                != 1
            {
                return None;
            }
            let identifiers: FxHashSet<_> = catch
                .body()
                .ok()?
                .syntax()
                .borrowed_tokens()
                .filter(|token| token.kind() == JsSyntaxKind::IDENT)
                .filter_map(|token| {
                    let range = token.text_trimmed_range() - token.text_range().start();
                    let name = unescape_js_identifier(
                        &token.text()[usize::from(range.start())..usize::from(range.end())],
                    );
                    name.starts_with("err").then(|| name.into_owned())
                })
                .collect();
            let mut index = 0;
            let name = loop {
                let name = if index == 0 {
                    "err".to_owned()
                } else {
                    format!("err{index}")
                };
                if !identifiers.contains(&name) {
                    break name;
                }
                index += 1;
            };
            (name, true)
        };

        let argument = throw_statement.argument().ok()?;
        let new_expr = argument.as_js_new_expression()?;
        let arguments = new_expr.arguments();
        let args = arguments.as_ref().map_or_else(
            || make::js_call_argument_list([], []),
            |arguments| arguments.args(),
        );
        if args.syntax().has_comments_descendants() {
            return None;
        }
        let builtin_position = builtin_error_options_position(new_expr.callee().ok()?, model);
        let args_vec = args.iter().collect::<Result<Vec<_>, _>>().ok()?;
        if args_vec
            .iter()
            .any(|arg| arg.as_any_js_expression().is_none())
        {
            return None;
        }
        let cause = make::js_property_object_member(
            make::js_literal_member_name(make::ident("cause")).into(),
            make::token(T![:]).with_trailing_space(),
            make::js_identifier_expression(make::js_reference_identifier(make::ident(&name)))
                .into(),
        );
        let object_positions: Vec<_> = args_vec
            .iter()
            .enumerate()
            .filter_map(|(i, arg)| {
                arg.as_any_js_expression()?
                    .as_js_object_expression()
                    .map(|obj| (i, obj.clone()))
            })
            .collect();
        let options_object = if let Some(position) = builtin_position {
            if args_vec.len() + 1 < position || args_vec.len() > position + 1 {
                return None;
            }
            if args_vec.len() == position + 1 {
                Some(
                    args_vec[position]
                        .as_any_js_expression()?
                        .as_js_object_expression()?
                        .clone(),
                )
            } else {
                None
            }
        } else {
            if object_positions.len() > 1 {
                return None;
            }
            object_positions.first().map(|(_, obj)| obj.clone())
        };
        let mut mutation = if add_binding {
            catch.clone().begin()
        } else {
            ctx.root().begin()
        };
        if let Some(object) = options_object {
            let members = object.members();
            if members.iter().flatten().any(|member| match member {
                AnyJsObjectMember::JsPropertyObjectMember(prop) => prop
                    .name()
                    .ok()
                    .and_then(|name| name.name())
                    .is_none_or(|name| name == "cause"),
                AnyJsObjectMember::JsShorthandPropertyObjectMember(prop) => prop
                    .name()
                    .ok()
                    .and_then(|name| name.value_token().ok())
                    .is_none_or(|name| name.text_trimmed() == "cause"),
                _ => true,
            }) {
                return None;
            }
            let mut nodes = members.iter().collect::<Result<Vec<_>, _>>().ok()?;
            let mut separators = members
                .elements()
                .filter_map(|item| item.trailing_separator().ok().flatten().cloned())
                .collect::<Vec<_>>();
            if !nodes.is_empty() && separators.len() < nodes.len() {
                let last = nodes.pop()?.trim_trailing_trivia()?;
                nodes.push(last);
                separators.push(make::token(T![,]).with_trailing_space());
            }
            nodes.push(cause.into());
            mutation.replace_node(members, make::js_object_member_list(nodes, separators));
        } else {
            let object = make::js_object_expression(
                make::token(T!['{']).with_trailing_space(),
                make::js_object_member_list([cause.into()], []),
                make::token(T!['}']).with_leading_space(),
            );
            let mut nodes = args_vec;
            let mut separators = args
                .elements()
                .filter_map(|item| item.trailing_separator().ok().flatten().cloned())
                .collect::<Vec<_>>();
            if builtin_position.is_some_and(|position| nodes.len() < position) {
                if !nodes.is_empty() && separators.len() < nodes.len() {
                    let last = nodes.pop()?.trim_trailing_trivia()?;
                    nodes.push(last);
                    separators.push(make::token(T![,]).with_trailing_space());
                }
                let zero = biome_js_syntax::AnyJsLiteralExpression::JsNumberLiteralExpression(
                    make::js_number_literal_expression(make::js_number_literal(0)),
                );
                let undefined = make::js_unary_expression(
                    make::token(T![void]).with_trailing_space(),
                    AnyJsExpression::AnyJsLiteralExpression(zero),
                );
                nodes.push(AnyJsCallArgument::AnyJsExpression(undefined.into()));
            }
            if !nodes.is_empty() && separators.len() < nodes.len() {
                let last = nodes.pop()?.trim_trailing_trivia()?;
                nodes.push(last);
                separators.push(make::token(T![,]).with_trailing_space());
            }
            nodes.push(AnyJsCallArgument::AnyJsExpression(object.into()));
            let new_args = make::js_call_argument_list(nodes, separators);
            if arguments.is_some() {
                mutation.replace_node(args, new_args);
            } else {
                let arguments =
                    make::js_call_arguments(make::token(T!['(']), new_args, make::token(T![')']));
                mutation.replace_node(
                    new_expr.clone(),
                    new_expr.clone().with_arguments(Some(arguments)),
                );
            }
        }
        let mutation = if add_binding {
            let declaration = make::js_catch_declaration(
                make::token(T!['(']),
                AnyJsBindingPattern::AnyJsBinding(
                    make::js_identifier_binding(make::ident(&name)).into(),
                ),
                make::token(T![')']).with_trailing_space(),
            )
            .build();
            let catch_token_range = catch.catch_token().ok()?.text_trimmed_range();
            let updated = mutation
                .commit()
                .covering_element(catch_token_range)
                .into_token()?
                .parent()?
                .ancestors()
                .find_map(JsCatchClause::cast)?
                .with_declaration(Some(declaration));
            let mut outer = ctx.root().begin();
            outer.replace_node(catch, updated);
            outer
        } else {
            mutation
        };
        Some(JsRuleAction::new(
            ctx.metadata().action_category(ctx.category(), ctx.group()),
            ctx.metadata().applicability(),
            markup! { "Pass the caught error as the cause." }.to_owned(),
            mutation,
        ))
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
fn builtin_error_options_position(callee: AnyJsExpression, model: &SemanticModel) -> Option<usize> {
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
