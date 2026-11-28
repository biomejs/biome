use biome_analyze::{
    Ast, FixKind, Rule, RuleDiagnostic, RuleSource, context::RuleContext, declare_lint_rule,
};
use biome_console::markup;
use biome_diagnostics::{Applicability, Severity};
use biome_js_syntax::{
    AnyJsExpression, AnyTsReturnType, AnyTsType, JsArrayBindingPatternElement, JsFormalParameter,
    JsObjectBindingPatternShorthandProperty, JsReturnStatement, JsVariableStatement,
    JsYieldArgument,
};
use biome_rowan::{AstNode, BatchMutationExt, TextRange, TokenText, declare_node_union};
use biome_rule_options::no_useless_undefined::NoUselessUndefinedOptions;

use crate::{JsRuleAction, services::control_flow::AnyJsControlFlowRoot};

declare_lint_rule! {
    /// Disallow the use of useless `undefined`.
    ///
    /// `undefined` is the default value for new variables, parameters, return statements, etc., so specifying it doesn't make any difference.
    ///
    /// `return undefined` is allowed when the enclosing function has a return type annotation other than `undefined` or `void`.
    ///
    /// The fix for a parameter default such as `function foo(bar = undefined) {}` is unsafe:
    /// removing a default can change the function's `length`,
    /// and in sloppy mode it can change how `arguments` tracks the parameters.
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```js,expect_diagnostic
    /// let foo = undefined;
    /// ```
    ///
    /// ```js,expect_diagnostic
    /// const {foo = undefined} = bar;
    /// ```
    ///
    /// ```js,expect_diagnostic
    /// function foo() {
    ///    return undefined;
    /// }
    /// ```
    ///
    /// ```js,expect_diagnostic
    /// function* foo() {
    ///   yield undefined;
    /// }
    /// ```
    ///
    /// ```js,expect_diagnostic
    /// function foo(bar = undefined) {}
    /// ```
    ///
    /// ```js,expect_diagnostic
    /// function foo({bar = undefined}) {}
    /// ```
    ///
    /// ### Valid
    ///
    /// ```js
    /// let foo;
    /// const {foo} = bar;
    /// function foo() {
    ///   return;
    /// }
    /// function* foo() {
    ///   yield;
    /// }
    /// function foo(bar) {}
    /// function foo({bar}) {}
    /// foo();
    /// ```
    ///
    /// ```ts
    /// function foo(): string | undefined {
    ///   return undefined;
    /// }
    /// ```
    ///
    pub NoUselessUndefined {
        version: "2.0.0",
        name: "noUselessUndefined",
        language: "js",
        fix_kind: FixKind::Safe,
        sources: &[RuleSource::EslintUnicorn("no-useless-undefined").same()],
        recommended: false,
        severity: Severity::Information,
    }
}

declare_node_union! {
    /// Note: `JsArrowFunctionExpression` is intentionally excluded.
    /// Flagging `() => undefined` would suggest `() => {}`, which conflicts
    /// with `noEmptyBlockStatements`. See: https://github.com/biomejs/biome/issues/6577
    pub AnyUndefinedNode = JsVariableStatement
        | JsObjectBindingPatternShorthandProperty
        | JsYieldArgument
        | JsReturnStatement
        | JsArrayBindingPatternElement
        | JsFormalParameter
}

pub struct RuleState {
    binding_text: Option<TokenText>,
    diagnostic_range: TextRange,
}

impl Rule for NoUselessUndefined {
    type Query = Ast<AnyUndefinedNode>;
    type State = RuleState;
    type Signals = Box<[Self::State]>;
    type Options = NoUselessUndefinedOptions;

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        let node = ctx.query();
        let mut signals = vec![];

        match node {
            // let foo = undefined;
            AnyUndefinedNode::JsVariableStatement(statement) => {
                let Ok(node) = statement.declaration() else {
                    return signals.into_boxed_slice();
                };
                let let_or_var = node.is_let() || node.is_var();
                if !let_or_var {
                    return signals.into_boxed_slice();
                }

                for declarator in node.declarators() {
                    let Ok(decl) = declarator else { continue };
                    let Some(initializer) = decl.initializer() else {
                        continue;
                    };
                    let expr = initializer.expression().ok();
                    if let Some(undefined_range) = find_undefined_range(expr.as_ref()) {
                        let Ok(binding_text) = decl.id() else {
                            continue;
                        };
                        if let Some(binding) = binding_text.as_any_js_binding()
                            && let Some(ident_binding) = binding.as_js_identifier_binding()
                        {
                            let binding_text = ident_binding
                                .name_token()
                                .map(|t| t.token_text_trimmed())
                                .ok();
                            signals.push(RuleState {
                                binding_text,
                                diagnostic_range: undefined_range,
                            });
                        }
                    }
                }
            }
            // { a: undefined }
            AnyUndefinedNode::JsObjectBindingPatternShorthandProperty(
                js_object_binding_pattern_shorthand_property,
            ) => {
                if let Some(init) = js_object_binding_pattern_shorthand_property.init() {
                    let expr = init.expression().ok();
                    if let Some(range) = find_undefined_range(expr.as_ref()) {
                        signals.push(RuleState {
                            binding_text: None,
                            diagnostic_range: range,
                        });
                    }
                }
            }
            // function foo([bar = undefined]) {}
            AnyUndefinedNode::JsArrayBindingPatternElement(js_array_binding_pattern_element) => {
                if let Some(init) = js_array_binding_pattern_element.init() {
                    let expr = init.expression().ok();
                    if let Some(range) = find_undefined_range(expr.as_ref()) {
                        signals.push(RuleState {
                            binding_text: None,
                            diagnostic_range: range,
                        });
                    }
                }
            }
            // yield undefined
            AnyUndefinedNode::JsYieldArgument(yield_argument) => {
                if yield_argument.star_token().is_some() {
                    return signals.into_boxed_slice();
                }
                let expr = yield_argument.expression().ok();
                if let Some(range) = find_undefined_range(expr.as_ref()) {
                    signals.push(RuleState {
                        binding_text: None,
                        diagnostic_range: range,
                    });
                }
            }
            // return undefined
            AnyUndefinedNode::JsReturnStatement(js_return_statement) => {
                let expr = js_return_statement.argument();
                if let Some(range) = find_undefined_range(expr.as_ref())
                    && is_useless_return_undefined(js_return_statement)
                {
                    signals.push(RuleState {
                        binding_text: None,
                        diagnostic_range: range,
                    });
                }
            }
            // function foo(bar = undefined) {}
            AnyUndefinedNode::JsFormalParameter(js_formal_parameter) => {
                if let Some(init) = js_formal_parameter.initializer() {
                    let expr = init.expression().ok();
                    if let Some(range) = find_undefined_range(expr.as_ref()) {
                        signals.push(RuleState {
                            binding_text: None,
                            diagnostic_range: range,
                        });
                    }
                }
            }
        };

        signals.into_boxed_slice()
    }

    fn diagnostic(ctx: &RuleContext<Self>, state: &Self::State) -> Option<RuleDiagnostic> {
        let note = if matches!(ctx.query(), AnyUndefinedNode::JsFormalParameter(_)) {
            markup! {
                "Removing a parameter default can change the function's "<Emphasis>"length"</Emphasis>" and, in sloppy mode, how "<Emphasis>"arguments"</Emphasis>" tracks the parameter."
            }
        } else {
            markup! {
                ""<Emphasis>"undefined"</Emphasis>" is the default value for new variables, parameters, return statements, etc… so specifying it doesn't make any difference."
            }
        };
        Some(
            RuleDiagnostic::new(
                rule_category!(),
                state.diagnostic_range,
                markup! {
                    "Don't use unnecessary "<Emphasis>"undefined"</Emphasis>"."
                },
            )
            .note(note),
        )
    }

    fn action(ctx: &RuleContext<Self>, state: &Self::State) -> Option<JsRuleAction> {
        let node = ctx.query();
        let mut mutation = ctx.root().begin();
        let mut applicability = ctx.metadata().applicability();

        match node {
            AnyUndefinedNode::JsVariableStatement(js_variable_statement) => {
                let current_declaration_statement = js_variable_statement.declaration().ok()?;
                let declarators = current_declaration_statement.declarators();

                let current_declaration =
                    declarators
                        .into_iter()
                        .filter_map(Result::ok)
                        .find(|decl| {
                            decl.id().is_ok_and(|id| {
                                id.syntax().text_trimmed()
                                    == state.binding_text.as_deref().unwrap_or("")
                            })
                        })?;

                let current_initializer = current_declaration.initializer()?;
                mutation.remove_node(current_initializer);
            }
            AnyUndefinedNode::JsObjectBindingPatternShorthandProperty(property) => {
                mutation.remove_node(property.init()?);
            }
            AnyUndefinedNode::JsYieldArgument(yield_argument) => {
                mutation.remove_node(yield_argument.expression().ok()?);
            }
            AnyUndefinedNode::JsReturnStatement(return_statement) => {
                mutation.remove_node(return_statement.argument()?);
            }
            AnyUndefinedNode::JsArrayBindingPatternElement(pattern_element) => {
                let init = pattern_element.init()?;
                mutation.remove_node(init)
            }
            AnyUndefinedNode::JsFormalParameter(js_formal_parameter) => {
                let init = js_formal_parameter.initializer()?;
                mutation.remove_node(init);
                // Removing a parameter default changes `fn.length` and sloppy-mode `arguments`.
                applicability = Applicability::MaybeIncorrect;
            }
        };

        Some(JsRuleAction::new(
            ctx.metadata().action_category(ctx.category(), ctx.group()),
            applicability,
            markup! { "Remove the undefined."}.to_owned(),
            mutation,
        ))
    }
}

fn find_undefined_range(expr: Option<&AnyJsExpression>) -> Option<TextRange> {
    let ident = expr?.as_js_reference_identifier()?;
    if ident.is_undefined() {
        Some(ident.range())
    } else {
        None
    }
}

fn enclosing_function_return_type(statement: &JsReturnStatement) -> Option<AnyTsReturnType> {
    let control_flow_root = statement
        .syntax()
        .ancestors()
        .skip(1)
        .find_map(AnyJsControlFlowRoot::cast)?;

    match control_flow_root {
        AnyJsControlFlowRoot::AnyJsFunction(function) => {
            function.return_type_annotation()?.ty().ok()
        }
        AnyJsControlFlowRoot::JsGetterClassMember(function) => Some(AnyTsReturnType::AnyTsType(
            function.return_type()?.ty().ok()?,
        )),
        AnyJsControlFlowRoot::JsGetterObjectMember(function) => Some(AnyTsReturnType::AnyTsType(
            function.return_type()?.ty().ok()?,
        )),
        AnyJsControlFlowRoot::JsMethodClassMember(function) => {
            function.return_type_annotation()?.ty().ok()
        }
        AnyJsControlFlowRoot::JsMethodObjectMember(function) => {
            function.return_type_annotation()?.ty().ok()
        }
        _ => None,
    }
}

fn is_useless_return_undefined(statement: &JsReturnStatement) -> bool {
    enclosing_function_return_type(statement).is_none_or(|return_type| {
        return_type
            .as_any_ts_type()
            .cloned()
            .map(AnyTsType::omit_parentheses)
            .is_some_and(|return_type| {
                matches!(
                    return_type,
                    AnyTsType::TsUndefinedType(_) | AnyTsType::TsVoidType(_)
                )
            })
    })
}
