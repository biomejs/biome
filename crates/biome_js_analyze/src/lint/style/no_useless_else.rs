use std::borrow::Cow;

use biome_analyze::{
    FixKind, Rule, RuleDiagnostic, RuleSource, context::RuleContext, declare_lint_rule,
};
use biome_console::markup;
use biome_diagnostics::Severity;
use biome_js_factory::make;
use biome_js_semantic::SemanticModel;
use biome_js_syntax::{
    AnyJsIdentifierReference, AnyJsStatement, JsBlockStatement, JsIfStatement, JsStatementList,
    JsSyntaxKind, unescape_js_identifier,
};
use biome_rowan::{
    AstNode, AstNodeList, BatchMutationExt, SyntaxNodeOptionExt, chain_trivia_pieces,
    trim_leading_trivia_pieces,
};
use biome_rule_options::no_useless_else::NoUselessElseOptions;

use crate::JsRuleAction;
use crate::services::semantic::Semantic;
use crate::utils::early_exit::breaks_early;

declare_lint_rule! {
    /// Disallow `else` block when the `if` block breaks early.
    ///
    /// If an `if` block breaks early using a breaking statement (`return`, `break`, `continue`, or `throw`),
    /// then the `else` block becomes useless.
    /// Its contents can be placed outside of the block.
    ///
    /// If an `if` block breaks early using a breaking statement (`return`, `break`, `continue`, or `throw`),
    /// then the `else` block becomes unnecessary.
    /// This is because the content of the `else` block will never be executed in conjunction with the `if` block,
    /// as the breaking statement ensures the control flow exits the `if` block immediately.
    /// Therefore, the `else` block is redundant, and its content can be placed outside of the block,
    /// reducing the indentation level by one.
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```js,expect_diagnostic
    /// while (x > 0) {
    ///     if (f(x)) {
    ///         break;
    ///     } else {
    ///         x++
    ///     }
    /// }
    /// ```
    ///
    /// ```js,expect_diagnostic
    /// function f(x) {
    ///     if (x < 0) {
    ///         return 0;
    ///     } else {
    ///         return x;
    ///     }
    /// }
    /// ```
    ///
    /// ```js,expect_diagnostic
    /// function f(x) {
    ///     if (x < 0) {
    ///         throw new RangeError();
    ///     } else {
    ///         return x;
    ///     }
    /// }
    /// ```
    ///
    /// ### Valid
    ///
    /// ```js
    /// function f(x) {
    ///     if (x < 0) {
    ///         return 0;
    ///     }
    ///     return x;
    /// }
    /// ```
    ///
    /// ```js
    /// function f(x) {
    ///     if (x < 0) {
    ///         console.info("negative number");
    ///     } else if (x > 0) {
    ///         return x;
    ///     } else {
    ///         console.info("number 0");
    ///     }
    /// }
    /// ```
    pub NoUselessElse {
        version: "1.3.0",
        name: "noUselessElse",
        language: "js",
        sources: &[
            RuleSource::Eslint("no-else-return").inspired(),
            RuleSource::Clippy("redundant_else").inspired(),
        ],
        recommended: false,
        severity: Severity::Information,
        fix_kind: FixKind::Safe,
    }
}

impl Rule for NoUselessElse {
    type Query = Semantic<JsIfStatement>;
    type State = JsIfStatement;
    type Signals = Box<[Self::State]>;
    type Options = NoUselessElseOptions;

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        let mut result = Vec::new();
        let if_stmt = ctx.query();
        // Check an `if` statement only once.
        if if_stmt.syntax().parent().kind() == Some(JsSyntaxKind::JS_ELSE_CLAUSE) {
            return result.into_boxed_slice();
        }
        let mut if_stmt = Cow::Borrowed(if_stmt);
        while let (Ok(if_consequent), Some(else_clause)) =
            (if_stmt.consequent(), if_stmt.else_clause())
        {
            // if the `if` statement doesn't break early, stop there
            if breaks_early(if_consequent).is_none() {
                break;
            }
            // Otherwise, report the `else` clause as useless
            result.push(if_stmt.into_owned());
            // And check the following `if` statement (if any)
            let Some(stmt) = else_clause
                .alternate()
                .ok()
                .and_then(|alternate| JsIfStatement::cast(alternate.into_syntax()))
            else {
                break;
            };
            if_stmt = Cow::Owned(stmt);
        }
        result.into_boxed_slice()
    }

    fn diagnostic(_ctx: &RuleContext<Self>, if_stmt: &Self::State) -> Option<RuleDiagnostic> {
        let else_clause = if_stmt.else_clause()?;
        Some(RuleDiagnostic::new(
            rule_category!(),
            else_clause.range(),
            markup! {
                "This "<Emphasis>"else"</Emphasis>" clause is unnecessary."
            },
        )
        .note(markup! {
            "The previous branches break early, so the code in the "<Emphasis>"else"</Emphasis>" clause only runs when none of them matched. The clause adds a level of nesting without changing behavior."
        }))
    }

    fn action(ctx: &RuleContext<Self>, if_stmt: &Self::State) -> Option<JsRuleAction> {
        let else_clause = if_stmt.else_clause()?;
        if let Some(stmts_list) = if_stmt.parent::<JsStatementList>() {
            let else_alternative = else_clause.alternate().ok()?;
            let if_pos = stmts_list
                .iter()
                .position(|x| x.syntax() == if_stmt.syntax())?;
            let else_token = else_clause.else_token().ok()?;
            let new_if_stmt = AnyJsStatement::from(if_stmt.clone().with_else_clause(None))
                .with_trailing_trivia_pieces(chain_trivia_pieces(
                    else_token.leading_trivia().pieces(),
                    trim_leading_trivia_pieces(else_token.trailing_trivia().pieces()),
                ))?;
            let prev_stmts = stmts_list.iter().take(if_pos).chain([new_if_stmt]);
            let next_stmts = stmts_list.iter().skip(if_pos + 1);
            // We collect the statements because `chain` is not able to produce an `ExactSizeIterator`.
            let new_stmts: Vec<_> =
                if let AnyJsStatement::JsBlockStatement(else_block_stmts) = else_alternative {
                    // Removing the braces moves the declarations of the `else` block
                    // into the scope of the `if` statement.
                    if !can_move_block_declarations(ctx.model(), &else_block_stmts, if_stmt) {
                        return None;
                    }
                    prev_stmts
                        .chain(else_block_stmts.statements().iter())
                        .chain(next_stmts)
                        .collect()
                } else {
                    prev_stmts
                        .chain([else_alternative])
                        .chain(next_stmts)
                        .collect()
                };
            let new_stmts_list = make::js_statement_list(new_stmts);
            let mut mutation = ctx.root().begin();
            mutation.replace_node_discard_trivia(stmts_list, new_stmts_list);
            return Some(JsRuleAction::new(
                ctx.metadata().action_category(ctx.category(), ctx.group()),
                ctx.metadata().applicability(),
                markup! { "Omit the "<Emphasis>"else"</Emphasis>" clause." }.to_owned(),
                mutation,
            ));
        }
        None
    }
}

/// Returns whether the `let`, `const`, `class`, and function declarations of `block` can move
/// into the scope that contains `if_stmt` without changing what any name refers to.
///
/// Moving a declaration is unsafe when that scope already declares the name, which makes the
/// moved declaration a redeclaration error, or when code in that scope refers to an outer
/// variable or a global with the same name, which the moved declaration would shadow.
/// Like ESLint's `no-else-return`, the fix is withheld on these name collisions.
fn can_move_block_declarations(
    model: &SemanticModel,
    block: &JsBlockStatement,
    if_stmt: &JsIfStatement,
) -> bool {
    let block_scope = model.scope(block.syntax());
    // In sloppy mode, a function declared in a block is also hoisted out of the block, with
    // semantics that depend on where the block is. Moving it out of the block changes them.
    let has_hoisted_function = block.statements().iter().any(|statement| {
        let AnyJsStatement::JsFunctionDeclaration(function) = statement else {
            return false;
        };
        function
            .id()
            .ok()
            .and_then(|id| model.as_binding_by_range(id.range()))
            .is_none_or(|binding| binding.scope() != block_scope)
    });
    if has_hoisted_function {
        return false;
    }
    let target_scope = model.scope(if_stmt.syntax());
    let target_range = target_scope.range();
    // Parameters belong to the scope of the function and the `catch` binding to the scope of
    // the `catch` clause, but redeclaring them in the function body or in the `catch` block is
    // still an error. Count the parent scope as part of the target scope in these cases.
    let redeclaration_depth = usize::from(
        target_scope.syntax_kind() == JsSyntaxKind::JS_FUNCTION_BODY
            || target_scope
                .parent()
                .is_some_and(|parent| parent.syntax_kind() == JsSyntaxKind::JS_CATCH_CLAUSE),
    );
    let mut undeclared_names = Vec::new();
    for binding in block_scope.bindings() {
        let Ok(name_token) = binding.tree_near(block.syntax()).name_token() else {
            return false;
        };
        let name = unescape_js_identifier(name_token.text_trimmed()).into_owned();
        let Some((depth, outer_binding)) = target_scope
            .ancestors()
            .enumerate()
            .find_map(|(depth, scope)| Some((depth, scope.get_binding(&name)?)))
        else {
            undeclared_names.push(name);
            continue;
        };
        if depth <= redeclaration_depth
            // A `var` declared in a nested block of the target scope is hoisted through it,
            // so it collides with a `let` or `const` moved into the target scope.
            || target_range.contains_range(outer_binding.range())
            || outer_binding
                .all_references()
                .any(|reference| target_range.contains(reference.range_start()))
        {
            return false;
        }
    }
    if undeclared_names.is_empty() {
        return true;
    }
    // No scope declares these names, so references to them are globals or unresolved.
    !model.all_unresolved_references().any(|reference| {
        target_range.contains_range(reference.range())
            && has_any_name(&reference.tree(), &undeclared_names)
    }) && !model.all_global_references().any(|reference| {
        let node = reference.syntax();
        target_range.contains_range(node.text_trimmed_range())
            && AnyJsIdentifierReference::cast(node)
                .is_some_and(|reference| has_any_name(&reference, &undeclared_names))
    })
}

/// Returns whether `reference` refers to one of `names`, which must be unescaped.
fn has_any_name(reference: &AnyJsIdentifierReference, names: &[String]) -> bool {
    reference.value_token().is_ok_and(|token| {
        let name = unescape_js_identifier(token.text_trimmed());
        names.iter().any(|candidate| *candidate == name)
    })
}
