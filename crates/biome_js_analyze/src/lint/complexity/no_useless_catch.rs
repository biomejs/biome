use biome_analyze::{
    FixKind, Rule, RuleDiagnostic, RuleSource, context::RuleContext, declare_lint_rule,
};
use biome_console::markup;
use biome_diagnostics::Severity;
use biome_js_factory::make;
use biome_js_semantic::SemanticModel;
use biome_js_syntax::{
    AnyJsTryStatement, JsBlockStatement, JsCatchClause, JsFunctionBody, JsStatementList, TextRange,
};
use biome_rowan::{AstNode, AstNodeList, BatchMutationExt};
use biome_rule_options::no_useless_catch::NoUselessCatchOptions;

use crate::{JsRuleAction, services::semantic::Semantic};

declare_lint_rule! {
    /// Disallow unnecessary `catch` clauses.
    ///
    /// A `catch` clause that only rethrows the original error is redundant,
    /// and has no effect on the runtime behavior of the program.
    /// These redundant clauses can be a source of confusion and code bloat,
    /// so it’s better to disallow these unnecessary `catch` clauses.
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```js,expect_diagnostic
    /// try {
    ///     doSomething();
    /// } catch(e) {
    ///     throw e;
    /// }
    /// ```
    /// ```js,expect_diagnostic
    /// try {
    ///     doSomething();
    /// } catch(e) {
    ///     throw e;
    /// } finally {
    ///     doCleanUp();
    /// }
    /// ```
    /// ### Valid
    ///
    /// ```js
    /// try {
    ///     doSomething();
    /// } catch(e) {
    ///     doSomethingWhenCatch();
    ///     throw e;
    /// }
    /// ```
    ///
    /// ```js
    /// try {
    ///     doSomething();
    /// } catch(e) {
    ///     handleError(e);
    /// }
    /// ```
    ///
    /// ```js
    /// try {
    ///     doSomething();
    /// } finally {
    ///     doCleanUp();
    /// }
    /// ```
    ///
    pub NoUselessCatch {
        version: "1.0.0",
        name: "noUselessCatch",
        language: "js",
        sources: &[RuleSource::Eslint("no-useless-catch").same()],
        recommended: true,
        severity: Severity::Information,
        fix_kind: FixKind::Unsafe,
    }
}

impl Rule for NoUselessCatch {
    type Query = Semantic<AnyJsTryStatement>;
    type State = TextRange;
    type Signals = Option<Self::State>;
    type Options = NoUselessCatchOptions;

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        let node = ctx.query();
        let catch_clause = node.catch_clause()?;
        let catch_body = catch_clause.body().ok()?;
        let catch_body_statements = catch_body.statements();

        // We need guarantees that body_statements has only one `throw` statement.
        if catch_body_statements.len() > 1 {
            return None;
        }

        let catch_declaration = catch_clause.declaration()?;
        let catch_binding_err = catch_declaration
            .binding()
            .ok()?
            .as_any_js_binding()?
            .as_js_identifier_binding()?
            .name_token()
            .ok()?;
        let catch_err_name = catch_binding_err.text_trimmed();

        let first_statement = catch_body_statements.first()?;
        let js_throw_statement = first_statement.as_js_throw_statement()?;
        let throw_ident = js_throw_statement
            .argument()
            .ok()?
            .as_js_identifier_expression()?
            .to_trimmed_text();

        if throw_ident.text().eq(catch_err_name) {
            Some(js_throw_statement.syntax().text_trimmed_range())
        } else {
            None
        }
    }

    fn diagnostic(_: &RuleContext<Self>, text_range: &Self::State) -> Option<RuleDiagnostic> {
        Some(
            RuleDiagnostic::new(
                rule_category!(),
                text_range,
                markup!("The "<Emphasis>"catch"</Emphasis>" clause that only rethrows the original error is useless."),
            )
            .note(markup!(
                "An unnecessary "<Emphasis>"catch"</Emphasis>" clause can be confusing."
            )),
        )
    }

    fn action(ctx: &RuleContext<Self>, _: &Self::State) -> Option<JsRuleAction> {
        let node = ctx.query();
        let mut mutation = ctx.root().begin();

        let note = if node.finally_clause().is_some() {
            let catch_clause = node.catch_clause()?;
            mutation.remove_node(catch_clause);
            "catch"
        } else {
            let try_body = node.body().ok()?;
            let stmts_list = node.parent::<JsStatementList>()?;
            if has_declaration_conflict(ctx.model(), node, &try_body) {
                return None;
            }
            let try_stmts = try_body.statements();
            let node = node.syntax();
            let try_pos = stmts_list.iter().position(|x| x.syntax() == node)?;
            let prev_stmts = stmts_list.iter().take(try_pos);
            let next_stmts = stmts_list.iter().skip(try_pos + 1);
            let new_stmts = prev_stmts
                .chain(try_stmts)
                .chain(next_stmts)
                .collect::<Vec<_>>();
            let new_stmts_list = make::js_statement_list(new_stmts);
            mutation.replace_node_discard_trivia(stmts_list, new_stmts_list);
            "try/catch"
        };

        Some(JsRuleAction::new(
            ctx.metadata().action_category(ctx.category(), ctx.group()),
            ctx.metadata().applicability(),
            markup!("Remove the "<Emphasis>{note}</Emphasis>" clause.").to_owned(),
            mutation,
        ))
    }
}

/// Returns `true` if moving the statements of `try_body` to the place of `try_statement` would
/// declare a name twice in the same scope, or change which declaration a name refers to.
fn has_declaration_conflict(
    model: &SemanticModel,
    try_statement: &AnyJsTryStatement,
    try_body: &JsBlockStatement,
) -> bool {
    let body_scope = model.scope(try_body.syntax());
    let Some(outer_scope) = body_scope.parent() else {
        return true;
    };
    // Declaring a parameter of a function or of a `catch` clause again in its body is a syntax
    // error, so the scope of the parameters counts as the scope of the body.
    let has_parameters = JsFunctionBody::can_cast(outer_scope.syntax_kind())
        || outer_scope
            .parent()
            .is_some_and(|scope| JsCatchClause::can_cast(scope.syntax_kind()));
    let same_scope_depth = if has_parameters { 2 } else { 1 };

    let outer_range = outer_scope.range();
    let try_range = try_statement.syntax().text_trimmed_range();
    let is_around_try = |offset| outer_range.contains(offset) && !try_range.contains(offset);

    body_scope.bindings().any(|binding| {
        let Ok(name) = binding.tree_near(try_body.syntax()).name_token() else {
            return true;
        };
        let name = name.text_trimmed();
        let outer_binding = outer_scope
            .ancestors()
            .enumerate()
            .find_map(|(depth, scope)| Some((depth, scope.get_binding(name)?)));
        match outer_binding {
            Some((depth, _)) if depth < same_scope_depth => true,
            // The code around the `try` statement would refer to the moved declaration instead. A
            // `var` that is declared around the `try` statement would also clash with it.
            Some((_, binding)) => {
                is_around_try(binding.range().start())
                    || binding
                        .all_references()
                        .any(|reference| is_around_try(reference.range_start()))
            }
            None => model
                .all_unresolved_references()
                .map(|reference| reference.syntax())
                .chain(
                    model
                        .all_global_references()
                        .map(|reference| reference.syntax()),
                )
                .any(|node| {
                    is_around_try(node.text_trimmed_range().start()) && node.text_trimmed() == name
                }),
        }
    })
}
