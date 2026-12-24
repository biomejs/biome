use biome_analyze::{Ast, Prerequisite, Prerequisites, RuleSource};
use biome_analyze::{Rule, RuleDiagnostic, context::RuleContext, declare_lint_rule};
use biome_console::markup;
use biome_diagnostics::Severity;
use biome_js_syntax::{
    AnyJsArrayElement, AnyJsAssignment, AnyJsAssignmentPattern, AnyJsBinding, AnyJsBindingPattern,
    AnyJsCallArgument, AnyJsDeclarationClause, AnyJsExportClause, AnyJsExportNamedSpecifier,
    AnyJsExpression, AnyJsObjectMemberName, AnyJsTemplateElement, ClassMemberName, JsLanguage,
    JsMethodObjectMember,
};
use biome_js_syntax::{
    AnyJsClassMember, AnyJsObjectMember, JsAssignmentExpression, JsCallExpression,
    JsComputedMemberName, JsExport,
};
use biome_rowan::{AstNode, AstSeparatedList, TextRange, declare_node_union};
use biome_rule_options::no_then_property::NoThenPropertyOptions;

declare_lint_rule! {
    /// Disallow `then` property.
    ///
    /// When combining objects with a `then` method (thenable objects) with await expressions or dynamic imports, caution is necessary.
    /// These syntaxes interpret the object's then method as intended for the resolution or rejection of a promise, which can lead to unexpected behavior or errors.
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```js,expect_diagnostic
    /// export {then};
    /// ```
    ///
    /// ```js,expect_diagnostic
    /// const foo = {
    ///     then() {}
    /// };
    /// ```
    ///
    /// ```js,expect_diagnostic
    /// const foo = {
    ///     get then() {}
    /// };
    /// ```
    ///
    /// ```js,expect_diagnostic
    /// const foo = {
    ///    get then() {}
    /// };
    /// ```
    ///
    /// ```js,expect_diagnostic
    /// foo.then = function () {}
    /// ```
    ///
    /// ```js,expect_diagnostic
    /// class Foo {
    ///     then() {}
    /// }
    /// ```
    ///
    /// ```js,expect_diagnostic
    /// class Foo {
    ///     static then() {}
    /// }
    /// ```
    ///
    /// ### Valid
    ///
    /// ```js
    /// export {then as success};
    /// ```
    ///
    /// ```js
    /// const foo = {
    ///     success() {}
    /// };
    /// ```
    ///
    /// ```js
    /// class Foo {
    ///     success() {}
    /// }
    /// ```
    ///
    /// ```js
    /// const foo = bar.then;
    /// ```
    ///
    pub NoThenProperty {
        version: "1.5.0",
        name: "noThenProperty",
        language: "js",
        sources: &[RuleSource::EslintUnicorn("no-thenable").same()],
        recommended: true,
        severity: Severity::Error,
    }
}

declare_node_union! {
    pub AnyNoThenPropertyQuery =
        AnyJsObjectMember |
        JsComputedMemberName |
        AnyJsClassMember |
        JsAssignmentExpression |
        JsCallExpression  |
        JsExport
}

pub enum NoThenPropertyMessage {
    Object,
    Export,
    Class,
}

pub struct RuleState {
    range: TextRange,
    message: NoThenPropertyMessage,
}

impl Rule for NoThenProperty {
    type Query = Ast<AnyNoThenPropertyQuery>;
    type State = RuleState;
    type Signals = Option<Self::State>;
    type Options = NoThenPropertyOptions;

    const PREREQUISITES: Prerequisites<JsLanguage> =
        Prerequisites::AnyOf(&[Prerequisite::Word("then")]);

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        let binding = ctx.query();
        match binding {
            AnyNoThenPropertyQuery::AnyJsObjectMember(node) => process_js_object_member(node),
            AnyNoThenPropertyQuery::AnyJsClassMember(node) => process_js_class_member(node),
            AnyNoThenPropertyQuery::JsComputedMemberName(node) => {
                process_js_computed_member_name(node)
            }
            AnyNoThenPropertyQuery::JsAssignmentExpression(node) => {
                process_js_assignment_expr(node)
            }
            AnyNoThenPropertyQuery::JsCallExpression(node) => process_js_call_expr(node),
            AnyNoThenPropertyQuery::JsExport(node) => process_js_export_named_clause(node),
        }
    }

    fn diagnostic(_: &RuleContext<Self>, state: &Self::State) -> Option<RuleDiagnostic> {
        Some(
            RuleDiagnostic::new(rule_category!(), state.range, match state.message {
                NoThenPropertyMessage::Object => {
                    markup! { "This object defines a "<Emphasis>"then"</Emphasis>" property." }
                }
                NoThenPropertyMessage::Export => {
                    markup! { "This export exposes the name "<Emphasis>"then"</Emphasis>"." }
                }
                NoThenPropertyMessage::Class => {
                    markup! { "This class defines a "<Emphasis>"then"</Emphasis>" member." }
                }
            })
                .note(markup! {
                    "Values with a "<Emphasis>"then"</Emphasis>" property can be treated like promises by "<Emphasis>"await"</Emphasis>" and dynamic imports, which can cause unexpected behavior."
                })
                .note(match state.message {
                    NoThenPropertyMessage::Object => markup! {
                        "Rename this property to something other than "<Emphasis>"then"</Emphasis>" unless you intentionally need a thenable object."
                    },
                    NoThenPropertyMessage::Export => markup! {
                        "Export this value under a different name, or rename the declaration so it does not expose "<Emphasis>"then"</Emphasis>"."
                    },
                    NoThenPropertyMessage::Class => markup! {
                        "Rename this member to something other than "<Emphasis>"then"</Emphasis>" unless you intentionally need a thenable class."
                    },
                }),
        )
    }
}

fn process_js_object_member(node: &AnyJsObjectMember) -> Option<RuleState> {
    match node {
        AnyJsObjectMember::JsGetterObjectMember(node) => {
            if node.name().ok()?.name()? == "then" {
                return Some(RuleState {
                    range: node.name().ok()?.range(),
                    message: NoThenPropertyMessage::Object,
                });
            }
        }
        AnyJsObjectMember::JsPropertyObjectMember(node) => {
            if node.name().ok()?.name()? == "then" {
                return Some(RuleState {
                    range: node.name().ok()?.range(),
                    message: NoThenPropertyMessage::Object,
                });
            }
        }
        AnyJsObjectMember::JsMethodObjectMember(node) => {
            return process_js_method_object_member(node);
        }
        _ => return None,
    };
    None
}

fn process_js_method_object_member(node: &JsMethodObjectMember) -> Option<RuleState> {
    let member_name = node.name().ok()?;
    match member_name {
        AnyJsObjectMemberName::JsComputedMemberName(expr) => match expr.expression().ok()? {
            AnyJsExpression::AnyJsLiteralExpression(lit) => {
                if lit.value_token().ok()?.text_trimmed() == "then" {
                    return Some(RuleState {
                        range: node.name().ok()?.range(),
                        message: NoThenPropertyMessage::Object,
                    });
                }
            }
            AnyJsExpression::JsTemplateExpression(lit) => {
                for l in lit.elements() {
                    if let AnyJsTemplateElement::JsTemplateChunkElement(chunk) = l
                        && chunk.template_chunk_token().ok()?.text_trimmed() == "then"
                    {
                        return Some(RuleState {
                            range: node.name().ok()?.range(),
                            message: NoThenPropertyMessage::Object,
                        });
                    }
                }
            }
            _ => return None,
        },
        AnyJsObjectMemberName::JsLiteralMemberName(literal) => {
            if literal.name().ok()? == "then" {
                return Some(RuleState {
                    range: node.name().ok()?.range(),
                    message: NoThenPropertyMessage::Object,
                });
            }
        }
        _ => return None,
    }
    None
}

fn process_js_class_member(node: &AnyJsClassMember) -> Option<RuleState> {
    let any_class_member_name = node.name().ok()??;
    if let Some(ClassMemberName::Public(name)) = any_class_member_name.name()
        && name == "then"
    {
        return Some(RuleState {
            range: any_class_member_name.range(),
            message: NoThenPropertyMessage::Class,
        });
    }
    None
}

fn process_js_computed_member_name(node: &JsComputedMemberName) -> Option<RuleState> {
    match node.expression().ok()? {
        AnyJsExpression::AnyJsLiteralExpression(expr) => {
            if expr.value_token().ok()?.text_trimmed() == "\"then\"" {
                return Some(RuleState {
                    range: expr.range(),
                    message: NoThenPropertyMessage::Object,
                });
            }
        }
        AnyJsExpression::JsTemplateExpression(lit) => {
            for l in lit.elements() {
                if let AnyJsTemplateElement::JsTemplateChunkElement(chunk) = l
                    && chunk.template_chunk_token().ok()?.text_trimmed() == "then"
                {
                    return Some(RuleState {
                        range: chunk.range(),
                        message: NoThenPropertyMessage::Object,
                    });
                }
            }
        }
        _ => return None,
    }
    None
}

fn process_js_assignment_expr(node: &JsAssignmentExpression) -> Option<RuleState> {
    match node.left().ok()? {
        AnyJsAssignmentPattern::AnyJsAssignment(assignment) => match assignment {
            AnyJsAssignment::JsComputedMemberAssignment(c) => {
                if is_then_property_expression(&c.member().ok()?) {
                    return Some(RuleState {
                        range: node.left().ok()?.range(),
                        message: NoThenPropertyMessage::Object,
                    });
                }
            }
            AnyJsAssignment::JsStaticMemberAssignment(m) => {
                if m.member().ok()?.as_js_name()?.value_token().ok()?.text_trimmed() == "then" {
                    return Some(RuleState {
                        range: node.left().ok()?.range(),
                        message: NoThenPropertyMessage::Object,
                    });
                }
            }
            _ => return None,
        },
        _ => return None,
    }
    None
}

fn process_js_call_expr(node: &JsCallExpression) -> Option<RuleState> {
    if node.is_optional_chain() {
        return None;
    }
    match node.callee().ok()? {
        AnyJsExpression::JsStaticMemberExpression(m) => {
            if m.is_optional_chain() {
                return None;
            }

            let callee = m
                .object()
                .ok()?
                .as_js_identifier_expression()?
                .name()
                .ok()?
                .value_token()
                .ok()?;
            let member = m.member().ok()?.as_js_name()?.value_token().ok()?;

            let args = node.arguments().ok()?.args();
            let first = args.iter().next()?.ok()?;

            // Handle `Object.fromEntries()`
            // ex)
            //   Object.fromEntries([["then", 1]])
            //   Object.fromEntries([['foo', 'foo'], ['then', 32],['bar', 'bar']]);
            if callee.text_trimmed() == "Object" && member.text_trimmed() == "fromEntries"
            {
                if args.len() != 1 {
                    return None;
                }
                if let AnyJsCallArgument::AnyJsExpression(expr) = &first {
                    if let AnyJsExpression::JsArrayExpression(array) = expr {
                        for arr in array.elements().iter() {
                            if let AnyJsArrayElement::AnyJsExpression(
                                AnyJsExpression::JsArrayExpression(arg),
                            ) = arr.ok()?
                            {
                                let key = arg.elements().first()?.ok()?;
                                if let AnyJsArrayElement::AnyJsExpression(key) = key
                                    && is_then_property_expression(&key)
                                {
                                    return Some(RuleState {
                                        range: key.range(),
                                        message: NoThenPropertyMessage::Object,
                                    });
                                }
                            }
                        }
                    } else {
                        return None;
                    }
                }
            }

            // Handle `Object.defineProperty({}, "then", {})`
            if (callee.text_trimmed() == "Object" || callee.text_trimmed() == "Reflect")
                && member.text_trimmed() == "defineProperty"
            {
                if args.len() < 3 {
                    return None;
                }
                if matches!(first, AnyJsCallArgument::JsSpread(_)) {
                    return None;
                }
                let second = args.iter().nth(1)?.ok()?;
                if let AnyJsCallArgument::AnyJsExpression(second) = second
                    && is_then_property_expression(&second)
                {
                    return Some(RuleState {
                        range: second.range(),
                        message: NoThenPropertyMessage::Object,
                    });
                }
            }
        }
        _ => return None,
    }
    None
}

fn process_js_export_named_clause(node: &JsExport) -> Option<RuleState> {
    match node.export_clause().ok()? {
        AnyJsExportClause::JsExportNamedClause(node) => {
            let specifiers = node.specifiers();
            for specifier in specifiers.iter() {
                match specifier.ok()? {
                    AnyJsExportNamedSpecifier::JsExportNamedShorthandSpecifier(name) => {
                        if name.name().ok()?.name().ok()? == "then" {
                            return Some(RuleState {
                                range: name.name().ok()?.range(),
                                message: NoThenPropertyMessage::Export,
                            });
                        }
                    }
                    AnyJsExportNamedSpecifier::JsExportNamedSpecifier(name) => {
                        if name
                            .exported_name()
                            .ok()?
                            .as_js_literal_export_name()?
                            .value()
                            .ok()?
                            .text_trimmed()
                            == "then"
                        {
                            return Some(RuleState {
                                range: name.exported_name().ok()?.range(),
                                message: NoThenPropertyMessage::Export,
                            });
                        }
                    }
                }
            }
        }
        AnyJsExportClause::AnyJsDeclarationClause(
            AnyJsDeclarationClause::JsVariableDeclarationClause(node),
        ) => {
            let decls = node.declaration().ok()?;
            for d in decls.declarators().iter() {
                let id = d.ok()?.id().ok()?;
                if let AnyJsBindingPattern::AnyJsBinding(AnyJsBinding::JsIdentifierBinding(id)) = id
                    && id.name_token().ok()?.text_trimmed() == "then"
                {
                    return Some(RuleState {
                        range: id.range(),
                        message: NoThenPropertyMessage::Export,
                    });
                }
            }
        }
        _ => return None,
    }
    None
}

fn is_then_property_expression(expression: &AnyJsExpression) -> bool {
    match expression {
        AnyJsExpression::AnyJsLiteralExpression(
            biome_js_syntax::AnyJsLiteralExpression::JsStringLiteralExpression(expression),
        ) => expression
            .value_token()
            .is_ok_and(|token| token.text_trimmed() == "\"then\""),
        AnyJsExpression::JsTemplateExpression(expression) => {
            let mut elements = expression.elements().into_iter();
            matches!(
                elements.next(),
                Some(AnyJsTemplateElement::JsTemplateChunkElement(chunk))
                    if chunk.template_chunk_token().is_ok_and(|token| token.text_trimmed() == "then")
            ) && elements.next().is_none()
        }
        _ => false,
    }
}
