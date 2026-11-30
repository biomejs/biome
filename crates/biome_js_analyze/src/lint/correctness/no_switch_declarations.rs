use biome_analyze::context::RuleContext;
use biome_analyze::{FixKind, Rule, RuleDiagnostic, RuleSource, declare_lint_rule};
use biome_console::markup;
use biome_diagnostics::{Applicability, Severity};
use biome_js_factory::make;
use biome_js_semantic::SemanticModel;
use biome_js_syntax::{
    AnyJsArrayBindingPatternElement, AnyJsBindingPattern, AnyJsDeclaration,
    AnyJsObjectBindingPatternMember, AnyJsStatement, AnyJsSwitchClause, JsIdentifierBinding,
    JsVariableDeclaration, JsVariableStatement, T, TsIdentifierBinding,
};
use biome_rowan::{AstNode, BatchMutationExt, TextRange};
use biome_rule_options::no_switch_declarations::NoSwitchDeclarationsOptions;

use crate::JsRuleAction;
use crate::services::semantic::Semantic;

declare_lint_rule! {
    /// Disallow declarations directly inside `switch` clauses.
    ///
    /// A `let`, `const`, function, or class declared in one clause is visible throughout the
    /// entire `switch`, but it is initialized only when the clause containing it runs. Another
    /// clause can therefore access the declaration before initialization and cause a runtime error.
    ///
    /// Wrap each clause in a block to limit the declaration to that clause.
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```js,expect_diagnostic
    /// switch (foo) {
    ///     case 0:
    ///         const x = 1;
    ///         break;
    ///     case 2:
    ///         x; // `x` can be used while it is not initialized
    ///         break;
    /// }
    /// ```
    ///
    /// ```js,expect_diagnostic
    /// switch (foo) {
    ///     case 0:
    ///         function f() {}
    ///         break;
    ///     case 2:
    ///         f(); // `f` can be called here
    ///         break;
    /// }
    /// ```
    ///
    /// ```js,expect_diagnostic
    /// switch (foo) {
    ///     case 0:
    ///         class A {}
    ///         break;
    ///     default:
    ///         new A(); // `A` can be instantiated here
    ///         break;
    /// }
    /// ```
    ///
    /// ### Valid
    ///
    /// ```js
    /// switch (foo) {
    ///     case 0: {
    ///         const x = 1;
    ///         break;
    ///     }
    ///     case 1:
    ///         // `x` is not visible here
    ///         break;
    /// }
    /// ```
    ///
    pub NoSwitchDeclarations {
        version: "1.0.0",
        name: "noSwitchDeclarations",
        language: "js",
        sources: &[RuleSource::Eslint("no-case-declarations").same()],
        recommended: true,
        severity: Severity::Error,
        fix_kind: FixKind::Safe,
    }
}

impl Rule for NoSwitchDeclarations {
    type Query = Semantic<AnyJsSwitchClause>;
    type State = TextRange;
    type Signals = Box<[Self::State]>;
    type Options = NoSwitchDeclarationsOptions;

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        let switch_clause = ctx.query();
        switch_clause
            .consequent()
            .syntax()
            .children()
            .filter_map(|node| {
                if JsVariableStatement::can_cast(node.kind()) {
                    let declaration = JsVariableStatement::cast(node)?.declaration().ok()?;
                    // `var` is function-scoped and hoisted with `undefined`, so other clauses
                    // cannot hit a temporal dead zone.
                    (!declaration.is_var()).then(|| declaration.range())
                } else if AnyJsDeclaration::can_cast(node.kind()) {
                    Some(node.text_trimmed_range())
                } else {
                    None
                }
            })
            .collect::<Vec<_>>()
            .into_boxed_slice()
    }

    fn diagnostic(ctx: &RuleContext<Self>, decl_range: &Self::State) -> Option<RuleDiagnostic> {
        let switch_clause = ctx.query();
        Some(RuleDiagnostic::new(
            rule_category!(),
            decl_range,
            markup! {
                "Other switch clauses can erroneously access this "<Emphasis>"declaration"</Emphasis>".\nWrap the declaration in a block to restrict its access to the switch clause."
            },
        ).detail(switch_clause.range(), markup! {
            "The declaration is defined in this "<Emphasis>"switch clause"</Emphasis>":"
        }))
    }

    fn action(ctx: &RuleContext<Self>, _: &Self::State) -> Option<JsRuleAction> {
        let switch_clause = ctx.query();
        let clause_token = switch_clause.clause_token().ok()?;
        let colon_token = switch_clause.colon_token().ok()?;
        let consequent = switch_clause.consequent();
        let new_colon_token = colon_token.with_trailing_trivia([]);
        let new_consequent = make::js_statement_list(Some(AnyJsStatement::JsBlockStatement(
            make::js_block_statement(
                make::token(T!['{'])
                    .with_leading_space()
                    .with_trailing_trivia_pieces(colon_token.trailing_trivia().pieces()),
                consequent.clone(),
                make::token(T!['}'])
                    .with_leading_trivia_pieces(clause_token.indentation_trivia_pieces()),
            ),
        )));
        let mut mutation = ctx.root().begin();
        mutation.replace_token_discard_trivia(colon_token, new_colon_token);
        mutation.replace_node_discard_trivia(consequent, new_consequent);
        let applicability = if clause_has_external_binding_reference(switch_clause, ctx.model()) {
            Applicability::MaybeIncorrect
        } else {
            ctx.metadata().applicability()
        };
        Some(JsRuleAction::new(
            ctx.metadata().action_category(ctx.category(), ctx.group()),
            applicability,
            markup! { "Wrap the "<Emphasis>"declaration"</Emphasis>" in a block." }.to_owned(),
            mutation,
        ))
    }
}

fn clause_has_external_binding_reference(
    switch_clause: &AnyJsSwitchClause,
    model: &SemanticModel,
) -> bool {
    let clause_range = switch_clause.range();
    switch_clause.consequent().syntax().children().any(|node| {
        if let Some(var_stmt) = JsVariableStatement::cast_ref(&node) {
            var_stmt.declaration().ok().is_some_and(|decl| {
                !decl.is_var()
                    && variable_declaration_referenced_outside(&decl, clause_range, model)
            })
        } else if let Some(decl) = AnyJsDeclaration::cast(node) {
            declaration_referenced_outside(&decl, clause_range, model)
        } else {
            false
        }
    })
}

fn js_binding_referenced_outside(
    id: &JsIdentifierBinding,
    clause_range: TextRange,
    model: &SemanticModel,
) -> bool {
    model
        .as_binding(id)
        .all_references()
        .any(|reference| !clause_range.contains_range(reference.syntax().text_trimmed_range()))
}

fn ts_binding_referenced_outside(
    id: &TsIdentifierBinding,
    clause_range: TextRange,
    model: &SemanticModel,
) -> bool {
    model
        .as_binding(id)
        .all_references()
        .any(|reference| !clause_range.contains_range(reference.syntax().text_trimmed_range()))
}

fn pattern_referenced_outside(
    pattern: &AnyJsBindingPattern,
    clause_range: TextRange,
    model: &SemanticModel,
) -> bool {
    match pattern {
        AnyJsBindingPattern::AnyJsBinding(binding) => binding
            .as_js_identifier_binding()
            .is_some_and(|id| js_binding_referenced_outside(id, clause_range, model)),
        AnyJsBindingPattern::JsArrayBindingPattern(array) => array
            .elements()
            .into_iter()
            .flatten()
            .any(|element| match element {
                AnyJsArrayBindingPatternElement::JsArrayBindingPatternElement(el) => el
                    .pattern()
                    .ok()
                    .is_some_and(|p| pattern_referenced_outside(&p, clause_range, model)),
                AnyJsArrayBindingPatternElement::JsArrayBindingPatternRestElement(rest) => rest
                    .pattern()
                    .ok()
                    .is_some_and(|p| pattern_referenced_outside(&p, clause_range, model)),
                AnyJsArrayBindingPatternElement::JsArrayHole(_) => false,
            }),
        AnyJsBindingPattern::JsObjectBindingPattern(object) => object
            .properties()
            .into_iter()
            .flatten()
            .any(|prop| match prop {
                AnyJsObjectBindingPatternMember::JsObjectBindingPatternProperty(p) => p
                    .pattern()
                    .ok()
                    .is_some_and(|p| pattern_referenced_outside(&p, clause_range, model)),
                AnyJsObjectBindingPatternMember::JsObjectBindingPatternShorthandProperty(p) => p
                    .identifier()
                    .ok()
                    .and_then(|b| b.as_js_identifier_binding().cloned())
                    .is_some_and(|id| js_binding_referenced_outside(&id, clause_range, model)),
                AnyJsObjectBindingPatternMember::JsObjectBindingPatternRest(rest) => rest
                    .binding()
                    .ok()
                    .and_then(|b| b.as_js_identifier_binding().cloned())
                    .is_some_and(|id| js_binding_referenced_outside(&id, clause_range, model)),
                AnyJsObjectBindingPatternMember::JsBogusBinding(_)
                | AnyJsObjectBindingPatternMember::JsMetavariable(_) => false,
            }),
    }
}

fn variable_declaration_referenced_outside(
    decl: &JsVariableDeclaration,
    clause_range: TextRange,
    model: &SemanticModel,
) -> bool {
    decl.declarators().into_iter().flatten().any(|declarator| {
        declarator
            .id()
            .ok()
            .is_some_and(|pattern| pattern_referenced_outside(&pattern, clause_range, model))
    })
}

fn declaration_referenced_outside(
    decl: &AnyJsDeclaration,
    clause_range: TextRange,
    model: &SemanticModel,
) -> bool {
    match decl {
        AnyJsDeclaration::JsFunctionDeclaration(func) => func
            .id()
            .ok()
            .and_then(|b| b.as_js_identifier_binding().cloned())
            .is_some_and(|id| js_binding_referenced_outside(&id, clause_range, model)),
        AnyJsDeclaration::JsClassDeclaration(class) => class
            .id()
            .ok()
            .and_then(|b| b.as_js_identifier_binding().cloned())
            .is_some_and(|id| js_binding_referenced_outside(&id, clause_range, model)),
        AnyJsDeclaration::TsEnumDeclaration(en) => en
            .id()
            .ok()
            .and_then(|b| b.as_js_identifier_binding().cloned())
            .is_some_and(|id| js_binding_referenced_outside(&id, clause_range, model)),
        AnyJsDeclaration::TsInterfaceDeclaration(iface) => iface
            .id()
            .ok()
            .and_then(|b| b.as_ts_identifier_binding().cloned())
            .is_some_and(|id| ts_binding_referenced_outside(&id, clause_range, model)),
        AnyJsDeclaration::TsTypeAliasDeclaration(alias) => alias
            .binding_identifier()
            .ok()
            .and_then(|b| b.as_ts_identifier_binding().cloned())
            .is_some_and(|id| ts_binding_referenced_outside(&id, clause_range, model)),
        AnyJsDeclaration::JsVariableDeclaration(var_decl) => {
            !var_decl.is_var()
                && variable_declaration_referenced_outside(var_decl, clause_range, model)
        }
        _ => false,
    }
}
