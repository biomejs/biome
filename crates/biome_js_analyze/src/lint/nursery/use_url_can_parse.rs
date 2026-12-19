use crate::{JsRuleAction, ast_utils::may_have_side_effects, services::semantic::Semantic};
use biome_analyze::{
    FixKind, Rule, RuleDiagnostic, RuleSource, context::RuleContext, declare_lint_rule,
};
use biome_console::markup;
use biome_diagnostics::Severity;
use biome_js_factory::make;
use biome_js_semantic::SemanticModel;
use biome_js_syntax::{
    AnyJsAssignment, AnyJsAssignmentPattern, AnyJsExpression, AnyJsMemberExpression,
    AnyJsNamedImportSpecifier, AnyJsStatement, JsArrayExpression, JsAssignmentOperator,
    JsBinaryExpression, JsBinaryOperator, JsClassExpression, JsIdentifierAssignment,
    JsIdentifierExpression, JsInExpression, JsInstanceofExpression, JsLanguage, JsNewExpression,
    JsObjectExpression, JsReferenceIdentifier, JsSpread, JsTemplateExpression, JsTryStatement,
    JsUnaryExpression, JsUnaryOperator, JsVariableDeclarator, T,
    declaration_ext::is_in_ambient_context, global_identifier,
};
use biome_rowan::{
    AstNode, AstNodeList, AstSeparatedList, BatchMutationExt, SyntaxKindSet, WalkEvent,
};
use biome_rule_options::use_url_can_parse::UseUrlCanParseOptions;
use rustc_hash::FxHashSet;

declare_lint_rule! {
    /// Prefer `URL.canParse()` when a `try`/`catch` block only checks whether a URL is valid.
    ///
    /// `new URL()` creates an object on success and throws an error for an invalid URL.
    /// `URL.canParse()` returns a boolean without creating the object or throwing a parse error.
    ///
    /// The rule checks blocks that return opposite booleans or assign them to the same variable.
    /// It skips blocks with extra statements, a `finally` clause, or arguments such as function calls
    /// that could throw before parsing starts.
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```js,expect_diagnostic
    /// function isValid(value) {
    ///     try {
    ///         new URL(value);
    ///         return true;
    ///     } catch {
    ///         return false;
    ///     }
    /// }
    /// ```
    ///
    /// ```js,expect_diagnostic
    /// let invalid;
    /// try {
    ///     new URL(path, base);
    ///     invalid = false;
    /// } catch {
    ///     invalid = true;
    /// }
    /// ```
    ///
    /// ### Valid
    ///
    /// ```js
    /// function isValid(value) {
    ///     return URL.canParse(value);
    /// }
    ///
    /// let invalid = !URL.canParse(path, base);
    /// ```
    ///
    pub UseUrlCanParse {
        version: "next",
        name: "useUrlCanParse",
        language: "js",
        sources: &[RuleSource::EslintUnicorn("prefer-url-can-parse").same()],
        recommended: false,
        severity: Severity::Information,
        fix_kind: FixKind::Unsafe,
    }
}

pub struct Validation {
    constructor: JsNewExpression,
    callee: JsIdentifierExpression,
    target: Option<JsIdentifierAssignment>,
    negate: bool,
}

impl Rule for UseUrlCanParse {
    type Query = Semantic<JsTryStatement>;
    type State = Validation;
    type Signals = Option<Self::State>;
    type Options = UseUrlCanParseOptions;

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        let statement = ctx.query();
        let body = statement.body().ok()?.statements();
        let catch = statement.catch_clause().ok()?;
        let handler = catch.body().ok()?.statements();
        if body.len() != 2 || handler.len() != 1 {
            return None;
        }
        if let Some(declaration) = catch.declaration() {
            declaration
                .binding()
                .ok()?
                .as_any_js_binding()?
                .as_js_identifier_binding()?;
        }

        let expression = body
            .first()?
            .as_js_expression_statement()?
            .expression()
            .ok()?
            .omit_type_wrappers()?;
        let AnyJsExpression::JsNewExpression(constructor) = expression else {
            return None;
        };
        let arguments = constructor.arguments()?.args();
        if !(1..=2).contains(&arguments.len()) || constructor.type_arguments().is_some() {
            return None;
        }

        let (target, success) = boolean_result(body.last()?)?;
        let (other, failure) = boolean_result(handler.first()?)?;
        let model = ctx.model();
        if success == failure || !same_target(target.as_ref(), other.as_ref(), model) {
            return None;
        }
        let AnyJsExpression::JsIdentifierExpression(callee) =
            constructor.callee().ok()?.omit_type_wrappers()?
        else {
            return None;
        };
        if !is_url_constructor(&callee.name().ok()?, model) {
            return None;
        }
        for argument in arguments {
            if unsafe_argument(argument.ok()?.as_any_js_expression()?, model) {
                return None;
            }
        }
        Some(Validation {
            constructor,
            callee,
            target,
            negate: !success,
        })
    }

    fn diagnostic(_: &RuleContext<Self>, state: &Self::State) -> Option<RuleDiagnostic> {
        Some(
            RuleDiagnostic::new(
                rule_category!(),
                state.constructor.range(),
                markup! { "This "<Emphasis>"try"</Emphasis>"/"<Emphasis>"catch"</Emphasis>" block creates a URL only to check whether it is valid." },
            )
            .note(markup! {
                "Use "<Emphasis>"URL.canParse()"</Emphasis>" to get a boolean without creating a URL object or catching a parse error."
            }),
        )
    }

    fn action(ctx: &RuleContext<Self>, state: &Self::State) -> Option<JsRuleAction> {
        let statement = ctx.query();
        let syntax = statement.syntax();
        if syntax.has_skipped_descendants()
            || (syntax.has_comments_descendants() && syntax.has_inner_comments())
        {
            return None;
        }
        let method = make::js_static_member_expression(
            state.callee.clone().trim_trivia()?.into(),
            make::token(T![.]),
            make::js_name(make::ident("canParse")).into(),
        );
        let call =
            make::js_call_expression(method.into(), state.constructor.arguments()?.trim_trivia()?)
                .build();
        let result = if state.negate {
            make::js_unary_expression(make::token(T![!]), call.into()).into()
        } else {
            call.into()
        };
        let replacement = if let Some(target) = &state.target {
            let assignment = make::js_assignment_expression(
                AnyJsAssignmentPattern::AnyJsAssignment(AnyJsAssignment::from(
                    target.clone().trim_trivia()?,
                )),
                make::token_decorated_with_space(T![=]),
                result,
            );
            AnyJsStatement::from(
                make::js_expression_statement(assignment.into())
                    .with_semicolon_token(make::token(T![;]))
                    .build(),
            )
        } else {
            AnyJsStatement::from(
                make::js_return_statement(make::token_with_trailing_space(T![return]))
                    .with_argument(result)
                    .with_semicolon_token(make::token(T![;]))
                    .build(),
            )
        };
        let mut mutation = ctx.root().begin();
        mutation.replace_node(AnyJsStatement::from(statement.clone()), replacement);
        Some(JsRuleAction::new(
            ctx.metadata().action_category(ctx.category(), ctx.group()),
            ctx.metadata().applicability(),
            markup! { "Replace the block with a call to "<Emphasis>"URL.canParse()"</Emphasis>"." },
            mutation,
        ))
    }
}

fn boolean_result(statement: AnyJsStatement) -> Option<(Option<JsIdentifierAssignment>, bool)> {
    let (target, value) = match statement {
        AnyJsStatement::JsReturnStatement(ret) => (None, ret.argument()?),
        AnyJsStatement::JsExpressionStatement(expr) => {
            let expression = expr.expression().ok()?.omit_parentheses();
            let assignment = expression.as_js_assignment_expression()?;
            if assignment.operator().ok()? != JsAssignmentOperator::Assign {
                return None;
            }
            let target = JsIdentifierAssignment::cast(assignment.left().ok()?.into_syntax())?;
            (Some(target), assignment.right().ok()?)
        }
        _ => return None,
    };
    let token = value
        .omit_parentheses()
        .as_any_js_literal_expression()?
        .as_js_boolean_literal_expression()?
        .value_token()
        .ok()?;
    Some((target, token.kind() == T![true]))
}

fn same_target(
    left: Option<&JsIdentifierAssignment>,
    right: Option<&JsIdentifierAssignment>,
    model: &SemanticModel,
) -> bool {
    match (left, right) {
        (None, None) => true,
        (Some(left), Some(right)) => {
            left.name_token().is_ok_and(|name| {
                right
                    .name_token()
                    .is_ok_and(|other| name.text_trimmed() == other.text_trimmed())
            }) && model.binding(left) == model.binding(right)
        }
        _ => false,
    }
}

fn is_global(reference: &JsReferenceIdentifier, model: &SemanticModel) -> bool {
    model.binding(reference).is_none_or(|binding| {
        let tree = binding.tree_near(reference.syntax());
        tree.is_type_only()
            || tree
                .parent::<JsVariableDeclarator>()
                .is_some_and(|declarator| is_in_ambient_context(declarator.syntax()))
    })
}

fn is_url_constructor(reference: &JsReferenceIdentifier, model: &SemanticModel) -> bool {
    if reference.has_name("URL") && is_global(reference, model) {
        return true;
    }
    let Some(specifier) = model.binding(reference).and_then(|binding| {
        binding
            .tree_near(reference.syntax())
            .parent::<AnyJsNamedImportSpecifier>()
    }) else {
        return false;
    };
    !specifier.imports_only_types()
        && specifier
            .imported_name()
            .is_some_and(|name| name.text_trimmed() == "URL")
        && specifier
            .import_clause()
            .and_then(|clause| clause.source().ok()?.inner_string_text().ok())
            .is_some_and(|source| matches!(source.text(), "url" | "node:url"))
}

const ARGUMENT_KINDS: SyntaxKindSet<JsLanguage> = JsArrayExpression::KIND_SET
    .union(JsObjectExpression::KIND_SET)
    .union(JsClassExpression::KIND_SET)
    .union(AnyJsMemberExpression::KIND_SET)
    .union(JsSpread::KIND_SET)
    .union(JsTemplateExpression::KIND_SET)
    .union(JsInExpression::KIND_SET)
    .union(JsInstanceofExpression::KIND_SET)
    .union(JsBinaryExpression::KIND_SET)
    .union(JsUnaryExpression::KIND_SET);

fn unsafe_argument(argument: &AnyJsExpression, model: &SemanticModel) -> bool {
    if may_have_side_effects(argument) || unsafe_const_value(argument, model) {
        return true;
    }
    for event in argument.syntax().preorder_of_kinds(ARGUMENT_KINDS) {
        let WalkEvent::Enter(node) = event else {
            continue;
        };
        let unsafe_value = match AnyJsExpression::cast(node) {
            Some(AnyJsExpression::JsArrayExpression(array)) => {
                array.elements().iter().flatten().any(|element| {
                    element
                        .as_any_js_expression()
                        .is_some_and(|value| unsafe_const_value(value, model))
                })
            }
            Some(AnyJsExpression::JsTemplateExpression(template)) => !template.is_constant(),
            Some(AnyJsExpression::JsBinaryExpression(binary)) => {
                !(matches!(
                    binary.operator(),
                    Ok(JsBinaryOperator::StrictEquality | JsBinaryOperator::StrictInequality)
                ) || (binary.left().is_ok_and(is_non_bigint_literal)
                    && binary.right().is_ok_and(is_non_bigint_literal)))
            }
            Some(AnyJsExpression::JsUnaryExpression(unary)) => {
                !matches!(
                    unary.operator(),
                    Ok(JsUnaryOperator::Void | JsUnaryOperator::Typeof)
                ) && !unary.argument().is_ok_and(is_non_bigint_literal)
            }
            Some(AnyJsExpression::JsComputedMemberExpression(member)) => {
                !member
                    .member()
                    .is_ok_and(|key| key.omit_parentheses().is_literal_expression())
                    || is_symbol(member.object().ok(), model)
            }
            Some(AnyJsExpression::JsStaticMemberExpression(member)) => {
                is_symbol(member.object().ok(), model)
            }
            _ => true,
        };
        if unsafe_value {
            return true;
        }
    }
    false
}

// Unary plus and mixed numeric operations can throw even on BigInt literals.
fn is_non_bigint_literal(expression: AnyJsExpression) -> bool {
    expression
        .omit_parentheses()
        .as_any_js_literal_expression()
        .is_some_and(|literal| literal.as_js_bigint_literal_expression().is_none())
}

// URL.canParse still throws if converting a value to a string fails. Follow only
// the value being converted, since a property access doesn't convert its receiver.
fn unsafe_const_value(expression: &AnyJsExpression, model: &SemanticModel) -> bool {
    let mut visited = FxHashSet::default();
    let mut value = expression.inner_expression();
    while let Some(reference) = value
        .as_ref()
        .and_then(AnyJsExpression::as_js_reference_identifier)
        && let Some(binding) = model.binding(&reference)
        && let Some(declarator) = binding
            .tree_near(reference.syntax())
            .parent::<JsVariableDeclarator>()
        && declarator
            .declaration()
            .is_some_and(|declaration| declaration.is_const())
    {
        if !visited.insert(binding.range()) {
            return true;
        }
        value = declarator
            .initializer()
            .and_then(|init| init.expression().ok()?.inner_expression());
        match &value {
            None
            | Some(
                AnyJsExpression::JsArrayExpression(_)
                | AnyJsExpression::JsObjectExpression(_)
                | AnyJsExpression::JsClassExpression(_),
            ) => return true,
            Some(AnyJsExpression::JsCallExpression(call)) => {
                let Some(callee) = call
                    .callee()
                    .ok()
                    .and_then(|callee| callee.inner_expression())
                else {
                    return true;
                };
                return is_symbol(Some(callee.clone()), model)
                    || AnyJsMemberExpression::cast(callee.into_syntax())
                        .is_some_and(|member| is_symbol(member.object().ok(), model));
            }
            Some(AnyJsExpression::JsStaticMemberExpression(member)) => {
                return is_symbol(member.object().ok(), model);
            }
            Some(AnyJsExpression::JsComputedMemberExpression(member)) => {
                return is_symbol(member.object().ok(), model);
            }
            _ => {}
        }
    }
    false
}

fn is_symbol(expression: Option<AnyJsExpression>, model: &SemanticModel) -> bool {
    expression
        .and_then(|expr| {
            expr.inner_expression()?
                .as_any_global_identifier_expression()
        })
        .and_then(|identifier| global_identifier(&identifier))
        .is_some_and(|(reference, name)| name.text() == "Symbol" && is_global(&reference, model))
}
