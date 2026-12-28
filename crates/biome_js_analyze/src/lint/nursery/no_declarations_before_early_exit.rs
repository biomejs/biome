use biome_analyze::{
    FixKind, Rule, RuleDiagnostic, RuleSource, context::RuleContext, declare_lint_rule,
};
use biome_console::markup;
use biome_js_semantic::SemanticModel;
use biome_js_syntax::{
    AnyJsExpression, AnyJsModuleItem, AnyJsStatement, AnyJsSwitchClause, AnyJsTemplateElement,
    JsAssignmentExpression, JsAwaitExpression, JsBlockStatement, JsBreakStatement,
    JsCallExpression, JsComputedMemberAssignment, JsComputedMemberExpression,
    JsDoWhileStatement, JsExpressionStatement, JsForInStatement,
    JsForOfStatement, JsForStatement, JsFunctionBody, JsFunctionDeclaration,
    JsFunctionExportDefaultDeclaration, JsIdentifierAssignment, JsIfStatement, JsLabel,
    JsLabeledStatement, JsLanguage, JsModule, JsNewExpression, JsPostUpdateExpression,
    JsPreUpdateExpression, JsReferenceIdentifier, JsScript,
    JsStaticInitializationBlockClassMember, JsStaticMemberAssignment, JsStaticMemberExpression,
    JsSuperExpression, JsSwitchStatement,
    JsTemplateExpression, JsThisExpression, JsUnaryExpression, JsUnaryOperator,
    JsVariableDeclarator, JsVariableStatement, JsWhileStatement, JsYieldExpression,
    TsModuleBlock, TsQualifiedName, TsTypeofType, global_identifier,
};
use biome_rowan::{
    AstNode, AstNodeList, AstSeparatedList, BatchMutationExt, SyntaxKindSet, TextRange, TokenText,
    WalkEvent, declare_node_union,
};
use biome_rule_options::no_declarations_before_early_exit::NoDeclarationsBeforeEarlyExitOptions;

use crate::JsRuleAction;
use crate::ast_utils::{FUNCTION_KINDS, may_have_side_effects};
use crate::react::hooks::is_react_hook_call;
use crate::services::semantic::Semantic;

declare_lint_rule! {
    /// Disallow declaring a variable before an early exit when the variable is only used after it.
    ///
    /// If a variable declared before an early exit isn't needed to decide whether to exit,
    /// creating it is wasted work every time the code exits, and one more thing to read before
    /// getting to the check.
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```js,expect_diagnostic
    /// function greet(name) {
    ///     const greeting = "Hello";
    ///     if (!name) {
    ///         return;
    ///     }
    ///     console.log(greeting, name);
    /// }
    /// ```
    ///
    /// ```js,expect_diagnostic
    /// function load(id) {
    ///     const cache = createCache();
    ///     if (id === undefined) {
    ///         throw new Error("Missing id");
    ///     }
    ///     return cache.get(id);
    /// }
    /// ```
    ///
    /// ### Valid
    ///
    /// ```js
    /// function greet(name) {
    ///     if (!name) {
    ///         return;
    ///     }
    ///     const greeting = "Hello";
    ///     console.log(greeting, name);
    /// }
    ///
    /// function check(value) {
    ///     const result = compute(value);
    ///     if (!result) {
    ///         return;
    ///     }
    ///     console.log(result);
    /// }
    /// ```
    ///
    pub NoDeclarationsBeforeEarlyExit {
        version: "2.6.12",
        name: "noDeclarationsBeforeEarlyExit",
        language: "js",
        sources: &[RuleSource::EslintUnicorn("no-declarations-before-early-exit").same()],
        recommended: false,
        // Unsafe because code the rule can't see, such as `eval()`, may read the variable
        // before the early exit.
        fix_kind: FixKind::Unsafe,
    }
}

declare_node_union! {
    /// A node whose statements the rule checks.
    pub AnyJsStatementContainer =
        JsBlockStatement
        | JsFunctionBody
        | JsModule
        | JsScript
        | JsStaticInitializationBlockClassMember
        | TsModuleBlock
}

/// A declared variable that is only used after an early exit.
pub struct EarlyDeclaration {
    statement: JsVariableStatement,
    declarator: JsVariableDeclarator,
    /// The `if` statement that can exit early.
    guard: JsIfStatement,
}

impl Rule for NoDeclarationsBeforeEarlyExit {
    type Query = Semantic<AnyJsStatementContainer>;
    type State = EarlyDeclaration;
    type Signals = Box<[Self::State]>;
    type Options = NoDeclarationsBeforeEarlyExitOptions;

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        let container = ctx.query();
        let model = ctx.model();
        let statements = match container {
            AnyJsStatementContainer::JsBlockStatement(block) => block.statements(),
            AnyJsStatementContainer::JsFunctionBody(body) => body.statements(),
            AnyJsStatementContainer::JsScript(script) => script.statements(),
            AnyJsStatementContainer::JsStaticInitializationBlockClassMember(block) => {
                block.statements()
            }
            AnyJsStatementContainer::JsModule(module) => {
                return find_early_declarations(model, container, module.items().iter());
            }
            AnyJsStatementContainer::TsModuleBlock(block) => {
                return find_early_declarations(model, container, block.items().iter());
            }
        };
        find_early_declarations(
            model,
            container,
            statements.iter().map(AnyJsModuleItem::AnyJsStatement),
        )
    }

    fn diagnostic(_ctx: &RuleContext<Self>, state: &Self::State) -> Option<RuleDiagnostic> {
        let id = state.declarator.id().ok()?;
        let name = id
            .as_any_js_binding()?
            .as_js_identifier_binding()?
            .name_token()
            .ok()?;
        let guard_range = state.guard.if_token().ok()?.text_trimmed_range();
        Some(
            RuleDiagnostic::new(
                rule_category!(),
                id.range(),
                markup! {
                    "The variable "<Emphasis>{name.text_trimmed()}</Emphasis>" is declared before an early exit, but it's only used after it."
                },
            )
            .detail(
                guard_range,
                markup! { "This "<Emphasis>"if"</Emphasis>" statement can exit early." },
            )
            .note(markup! {
                "When the code exits early, the variable is created for nothing. Declare it after the early exit to keep it close to where it's used."
            }),
        )
    }

    fn action(ctx: &RuleContext<Self>, state: &Self::State) -> Option<JsRuleAction> {
        let EarlyDeclaration {
            statement,
            declarator,
            guard,
        } = state;
        let initializer = declarator
            .initializer()
            .map(|initializer| initializer.expression())
            .transpose()
            .ok()?;
        if statement.declaration().ok()?.declarators().len() != 1
            || statement.syntax().next_sibling().as_ref() != Some(guard.syntax())
            // Without a semicolon, the moved declaration could join the statement after it.
            || statement.semicolon_token().is_none()
            || !is_simple_initializer(initializer.as_ref())
            || statement.syntax().has_comments_descendants()
            || guard.syntax().has_comments_direct()
        {
            return None;
        }
        let mut mutation = ctx.root().begin();
        // Each node takes the other's surrounding whitespace, so blank lines stay in place.
        mutation.replace_element(
            statement.syntax().clone().into(),
            guard.syntax().clone().into(),
        );
        mutation.replace_element(
            guard.syntax().clone().into(),
            statement.syntax().clone().into(),
        );
        Some(JsRuleAction::new(
            ctx.metadata().action_category(ctx.category(), ctx.group()),
            ctx.metadata().applicability(),
            markup! { "Move the declaration below the early exit." },
            mutation,
        ))
    }
}

declare_node_union! {
    /// A piece of code that the rule searches.
    pub AnyJsCodeFragment = AnyJsExpression | AnyJsModuleItem
}

/// Pairs each `let` or `const` declaration in `items` with the first early exit after it, and
/// returns the declared variables that are only used after that early exit.
fn find_early_declarations(
    model: &SemanticModel,
    container: &AnyJsStatementContainer,
    items: impl Iterator<Item = AnyJsModuleItem>,
) -> Box<[EarlyDeclaration]> {
    let mut pending = Vec::new();
    let mut signals = Vec::new();
    for item in items {
        let Some(statement) = item.as_any_js_statement() else {
            continue;
        };
        match statement {
            AnyJsStatement::JsVariableStatement(declaration) => {
                if declaration
                    .declaration()
                    .is_ok_and(|declaration| declaration.is_const() || declaration.is_let())
                {
                    pending.push(declaration.clone());
                }
            }
            AnyJsStatement::JsIfStatement(guard) => {
                let consequent_exits = guard
                    .consequent()
                    .is_ok_and(|consequent| always_exits(model, consequent));
                let alternate_exits = guard
                    .else_clause()
                    .and_then(|clause| clause.alternate().ok())
                    .is_some_and(|alternate| always_exits(model, alternate));
                if consequent_exits && alternate_exits {
                    // The statements after this one never run.
                    break;
                }
                if consequent_exits || alternate_exits {
                    for declaration in pending.drain(..) {
                        let Ok(declaration_clause) = declaration.declaration() else {
                            continue;
                        };
                        signals.extend(
                            declaration_clause
                                .declarators()
                                .iter()
                                .filter_map(Result::ok)
                                .filter(|declarator| {
                                    is_only_used_after(
                                        model,
                                        container,
                                        &declaration,
                                        declarator,
                                        guard,
                                    )
                                })
                                .map(|declarator| EarlyDeclaration {
                                    statement: declaration.clone(),
                                    declarator,
                                    guard: guard.clone(),
                                }),
                        );
                    }
                }
            }
            _ => {
                if always_exits(model, statement.clone()) {
                    break;
                }
            }
        }
    }
    signals.into_boxed_slice()
}

/// Returns `true` if `declarator` can be moved below `guard` and its variable is only used
/// after `guard`.
fn is_only_used_after(
    model: &SemanticModel,
    container: &AnyJsStatementContainer,
    declaration: &JsVariableStatement,
    declarator: &JsVariableDeclarator,
    guard: &JsIfStatement,
) -> bool {
    let Some(binding) = declarator
        .id()
        .ok()
        .and_then(|id| id.as_any_js_binding()?.as_js_identifier_binding().cloned())
    else {
        return false;
    };
    let Ok(initializer) = declarator
        .initializer()
        .map(|initializer| initializer.expression())
        .transpose()
    else {
        return false;
    };
    if let Some(initializer) = &initializer {
        // Hooks must run on every render, so they can't be moved below an early exit.
        if calls_react_hook(initializer) || contains_suspension(initializer) {
            return false;
        }
    }
    let is_adjacent = declaration.syntax().next_sibling().as_ref() == Some(guard.syntax());
    // Moving a non-literal value across other statements could change the value it produces.
    if !is_adjacent && !is_simple_initializer(initializer.as_ref()) {
        return false;
    }
    if let Some(initializer) = &initializer {
        // An explicit mutation must still run on the early-exit path, so the
        // declaration can't move below the guard even when the guard reads
        // unrelated variables.
        if has_explicit_side_effect(model, container, initializer) {
            return false;
        }
        if (may_have_side_effects(initializer)
            || guard.test().is_ok_and(|test| may_have_side_effects(&test)))
            && shares_variable(initializer, guard)
        {
            return false;
        }
    }

    let guard_end = guard.syntax().text_trimmed_range().end();
    let mut has_reference = false;
    let mut is_read_by_hoisted_function = false;
    for reference in model.as_binding(&binding).all_references() {
        let node = reference.syntax_near(guard.syntax());
        if JsReferenceIdentifier::cast_ref(&node).is_some_and(|node| is_in_type_query(&node)) {
            continue;
        }
        if reference.range_start() < guard_end {
            return false;
        }
        has_reference = true;
        is_read_by_hoisted_function |= node
            .ancestors()
            .take_while(|ancestor| ancestor != container.syntax())
            .any(|ancestor| HOISTED_FUNCTION_KINDS.matches(ancestor.kind()));
    }
    if !has_reference {
        return false;
    }

    // A function declaration can be called before the early exit. Once the declaration is moved
    // below the early exit, such a call would read the variable before it's declared.
    if !is_read_by_hoisted_function {
        return true;
    }
    let calls_in_declaration = declaration
        .declaration()
        .into_iter()
        .flat_map(|declaration| declaration.declarators())
        .filter_map(Result::ok)
        .filter(|other| other != declarator)
        .filter_map(|other| other.initializer()?.expression().ok())
        .map(AnyJsCodeFragment::from);
    let calls_after_declaration = declaration
        .syntax()
        .siblings(biome_rowan::Direction::Next)
        .skip(1)
        .filter_map(AnyJsModuleItem::cast)
        .take_while(|item| item.syntax() != guard.syntax())
        .chain(AnyJsModuleItem::cast(guard.syntax().clone()))
        .map(AnyJsCodeFragment::from);
    !calls_in_declaration
        .chain(calls_after_declaration)
        .any(|fragment| contains_call(&fragment))
}

/// Returns `true` if control never reaches the end of `statement`, because every path through
/// it leaves with `return`, `throw`, `break`, `continue`, a call to `process.exit()`, or never
/// ends.
///
/// When unsure, returns `false`.
fn always_exits(model: &SemanticModel, statement: AnyJsStatement) -> bool {
    let root = statement.syntax().text_trimmed_range();
    // Evaluates the "all paths exit" tree in post-order: each combining task replaces the
    // results of its last `count` children with a single result.
    let mut tasks = vec![ExitTask::Visit(statement)];
    let mut results = Vec::new();
    while let Some(task) = tasks.pop() {
        match task {
            ExitTask::Visit(statement) => {
                visit_exit_statement(model, statement, root, &mut tasks, &mut results);
            }
            ExitTask::All(count) => {
                let start = results.len().saturating_sub(count);
                let exits = results[start..].iter().all(|exits| *exits);
                results.truncate(start);
                results.push(exits);
            }
            ExitTask::Any(count) => {
                let start = results.len().saturating_sub(count);
                let exits = results[start..].iter().any(|exits| *exits);
                results.truncate(start);
                results.push(exits);
            }
        }
    }
    results.pop().unwrap_or(false)
}

enum ExitTask {
    Visit(AnyJsStatement),
    /// Every one of the last `count` children exits.
    All(usize),
    /// At least one of the last `count` children exits.
    Any(usize),
}

/// Pushes either the result for `statement`, or the tasks that compute it.
fn visit_exit_statement(
    model: &SemanticModel,
    statement: AnyJsStatement,
    root: TextRange,
    tasks: &mut Vec<ExitTask>,
    results: &mut Vec<bool>,
) {
    match statement {
        AnyJsStatement::JsReturnStatement(_) | AnyJsStatement::JsThrowStatement(_) => {
            results.push(true);
        }
        AnyJsStatement::JsBreakStatement(ref jump) => {
            results.push(jumps_out_of(
                &statement,
                jump.label(),
                BREAK_TARGET_KINDS,
                root,
            ));
        }
        AnyJsStatement::JsContinueStatement(ref jump) => {
            results.push(jumps_out_of(&statement, jump.label(), LOOP_KINDS, root));
        }
        AnyJsStatement::JsExpressionStatement(statement) => {
            results.push(is_process_exit(model, &statement));
        }
        AnyJsStatement::JsBlockStatement(block) => {
            // Code after a statement that always exits never runs.
            let statements = block.statements();
            tasks.push(ExitTask::Any(statements.len()));
            tasks.extend(statements.iter().map(ExitTask::Visit));
        }
        AnyJsStatement::JsIfStatement(statement) => {
            let branches = statement.consequent().ok().zip(
                statement
                    .else_clause()
                    .and_then(|clause| clause.alternate().ok()),
            );
            match branches {
                Some((consequent, alternate)) => {
                    tasks.push(ExitTask::All(2));
                    tasks.push(ExitTask::Visit(consequent));
                    tasks.push(ExitTask::Visit(alternate));
                }
                None => results.push(false),
            }
        }
        AnyJsStatement::JsSwitchStatement(statement) => {
            // With a `default` case, every path falls through to the end of the last case,
            // unless it breaks out of the `switch` first.
            let cases = statement.cases();
            let last_case = cases
                .iter()
                .any(|case| matches!(case, AnyJsSwitchClause::JsDefaultClause(_)))
                .then(|| cases.last())
                .flatten();
            match last_case {
                Some(last_case)
                    if !cases
                        .iter()
                        .flat_map(|case| case.consequent())
                        .any(|statement| can_break_out(&statement)) =>
                {
                    let statements = last_case.consequent();
                    tasks.push(ExitTask::Any(statements.len()));
                    tasks.extend(statements.iter().map(ExitTask::Visit));
                }
                _ => results.push(false),
            }
        }
        AnyJsStatement::JsWhileStatement(statement) => {
            results.push(is_endless_loop(
                statement.test().ok(),
                statement.body().ok(),
            ));
        }
        AnyJsStatement::JsDoWhileStatement(statement) => {
            results.push(is_endless_loop(
                statement.test().ok(),
                statement.body().ok(),
            ));
        }
        AnyJsStatement::JsForStatement(statement) => {
            let exits = match statement.test() {
                Some(test) => is_endless_loop(Some(test), statement.body().ok()),
                None => statement.body().is_ok_and(|body| !can_break_out(&body)),
            };
            results.push(exits);
        }
        AnyJsStatement::JsTryStatement(statement) => {
            match statement.body().ok().zip(
                statement
                    .catch_clause()
                    .ok()
                    .and_then(|catch| catch.body().ok()),
            ) {
                Some((body, catch_body)) => {
                    tasks.push(ExitTask::All(2));
                    tasks.push(ExitTask::Visit(body.into()));
                    tasks.push(ExitTask::Visit(catch_body.into()));
                }
                None => results.push(false),
            }
        }
        AnyJsStatement::JsTryFinallyStatement(statement) => {
            let (Ok(body), Some(finally_body)) = (
                statement.body(),
                statement
                    .finally_clause()
                    .ok()
                    .and_then(|finally| finally.body().ok()),
            ) else {
                results.push(false);
                return;
            };
            // Either the `finally` block exits, or the code it runs after does.
            tasks.push(ExitTask::Any(2));
            tasks.push(ExitTask::Visit(finally_body.into()));
            match statement.catch_clause().and_then(|catch| catch.body().ok()) {
                Some(catch_body) => {
                    tasks.push(ExitTask::All(2));
                    tasks.push(ExitTask::Visit(body.into()));
                    tasks.push(ExitTask::Visit(catch_body.into()));
                }
                None => tasks.push(ExitTask::Visit(body.into())),
            }
        }
        _ => results.push(false),
    }
}

/// Returns `true` if the `break` or `continue` statement `jump` moves control to a statement
/// outside of `root`.
fn jumps_out_of(
    jump: &AnyJsStatement,
    label: Option<JsLabel>,
    target_kinds: SyntaxKindSet<JsLanguage>,
    root: TextRange,
) -> bool {
    let mut ancestors = jump.syntax().ancestors().skip(1);
    let target = match label.and_then(|label| label.value_token().ok()) {
        Some(label) => ancestors.find(|ancestor| {
            JsLabeledStatement::cast_ref(ancestor)
                .and_then(|statement| statement.label().ok()?.value_token().ok())
                .is_some_and(|name| name.text_trimmed() == label.text_trimmed())
        }),
        None => ancestors.find(|ancestor| target_kinds.matches(ancestor.kind())),
    };
    target.is_some_and(|target| !root.contains_range(target.text_trimmed_range()))
}

/// Returns `true` if `test` is always truthy and nothing in `body` breaks out of the loop.
fn is_endless_loop(test: Option<AnyJsExpression>, body: Option<AnyJsStatement>) -> bool {
    test.is_some_and(|test| {
        test.omit_parentheses()
            .as_static_value()
            .is_some_and(|value| !value.is_falsy())
    }) && body.is_some_and(|body| !can_break_out(&body))
}

/// Returns `true` if `body` contains a `break` statement without a label that isn't inside a
/// nested loop or `switch` statement.
///
/// A `break` statement with a label can't leave a loop or `switch` statement that the caller
/// reached without going through a labeled statement.
fn can_break_out(body: &AnyJsStatement) -> bool {
    let mut preorder = body.syntax().preorder_of_kinds(BREAK_SEARCH_KINDS);
    while let Some(event) = preorder.next() {
        let WalkEvent::Enter(node) = event else {
            continue;
        };
        if let Some(statement) = JsBreakStatement::cast_ref(&node) {
            if statement.label().is_none() {
                return true;
            }
        } else {
            preorder.skip_subtree();
        }
    }
    false
}

/// Returns `true` if `statement` calls `process.exit()` on the global `process` object.
fn is_process_exit(model: &SemanticModel, statement: &JsExpressionStatement) -> bool {
    let Some(call) = statement.expression().ok().and_then(|expression| {
        expression
            .omit_parentheses()
            .as_js_call_expression()
            .cloned()
    }) else {
        return false;
    };
    if call.is_optional_chain() {
        return false;
    }
    let Some(callee) = call.callee().ok().and_then(|callee| {
        callee
            .omit_parentheses()
            .as_js_static_member_expression()
            .cloned()
    }) else {
        return false;
    };
    callee
        .member()
        .ok()
        .and_then(|member| member.as_js_name()?.value_token().ok())
        .is_some_and(|member| member.text_trimmed() == "exit")
        && callee
            .object()
            .ok()
            .and_then(|object| global_identifier(&object.as_any_global_identifier_expression()?))
            .is_some_and(|(reference, name)| {
                name.text() == "process" && model.binding(&reference).is_none()
            })
}

/// Returns `true` if `initializer` calls a React hook, such as `useMemo()` or `use()`.
fn calls_react_hook(initializer: &AnyJsExpression) -> bool {
    let Some(call) = initializer
        .inner_expression()
        .and_then(|expression| expression.as_js_call_expression().cloned())
    else {
        return false;
    };
    if is_react_hook_call(&call) {
        return true;
    }
    // `use()` doesn't follow the naming convention of other hooks.
    let name = match call
        .callee()
        .ok()
        .and_then(|callee| callee.inner_expression())
    {
        Some(AnyJsExpression::JsIdentifierExpression(identifier)) => identifier
            .name()
            .ok()
            .and_then(|name| name.value_token().ok()),
        Some(AnyJsExpression::JsStaticMemberExpression(member)) => member
            .member()
            .ok()
            .and_then(|member| member.as_js_name()?.value_token().ok()),
        _ => None,
    };
    name.is_some_and(|name| name.text_trimmed() == "use")
}

/// Returns `true` if evaluating `initializer` pauses the current function with `await` or
/// `yield`.
fn contains_suspension(initializer: &AnyJsExpression) -> bool {
    let mut preorder = initializer
        .syntax()
        .preorder_of_kinds(SUSPENSION_SEARCH_KINDS);
    while let Some(event) = preorder.next() {
        let WalkEvent::Enter(node) = event else {
            continue;
        };
        if FUNCTION_KINDS.matches(node.kind()) {
            preorder.skip_subtree();
        } else {
            return true;
        }
    }
    false
}

/// Returns `true` if the initial value is missing, a literal, or a template literal without
/// substitutions.
fn is_simple_initializer(initializer: Option<&AnyJsExpression>) -> bool {
    initializer.is_none_or(|initializer| match initializer.clone().omit_parentheses() {
        AnyJsExpression::AnyJsLiteralExpression(_) => true,
        AnyJsExpression::JsTemplateExpression(template) => {
            template.tag().is_none()
                && template.elements().iter().all(|element| {
                    matches!(element, AnyJsTemplateElement::JsTemplateChunkElement(_))
                })
        }
        _ => false,
    })
}

/// Returns `true` if evaluating `initializer` explicitly mutates state outside
/// the current function, as in `++sequence.current`, `state.current = next()`,
/// `delete cache[key]`, or assigning to a variable declared in an outer scope.
/// Mutating a local variable doesn't count: nothing outside the function can
/// observe it on the early-exit path. Mutations inside a function that
/// `initializer` creates don't count either, because creating a function
/// doesn't run it.
fn has_explicit_side_effect(
    model: &SemanticModel,
    container: &AnyJsStatementContainer,
    initializer: &AnyJsExpression,
) -> bool {
    // A binding declared inside the enclosing function (including its
    // parameters) is local; anything else is observable from outside.
    let local_range = container
        .syntax()
        .ancestors()
        .find(|ancestor| FUNCTION_KINDS.matches(ancestor.kind()))
        .map_or_else(
            || container.syntax().text_trimmed_range(),
            |function| function.text_trimmed_range(),
        );
    let mut preorder = initializer
        .syntax()
        .preorder_of_kinds(EXPLICIT_SIDE_EFFECT_SEARCH_KINDS);
    while let Some(event) = preorder.next() {
        let WalkEvent::Enter(node) = event else {
            continue;
        };
        if FUNCTION_KINDS.matches(node.kind()) {
            preorder.skip_subtree();
            continue;
        }
        if let Some(unary) = JsUnaryExpression::cast_ref(&node) {
            // `delete cache[key]` mutates the object; `delete name` does not
            // remove a variable binding.
            if unary.operator() == Ok(JsUnaryOperator::Delete)
                && unary.argument().is_ok_and(|argument| {
                    let argument = argument.omit_parentheses();
                    JsStaticMemberExpression::can_cast(argument.syntax().kind())
                        || JsComputedMemberExpression::can_cast(argument.syntax().kind())
                })
            {
                return true;
            }
            continue;
        }
        // Assignment and update expressions: inspect what they mutate.
        let target = if let Some(assignment) = JsAssignmentExpression::cast_ref(&node) {
            assignment.left().ok().map(|left| left.syntax().clone())
        } else if let Some(update) = JsPreUpdateExpression::cast_ref(&node) {
            update.operand().ok().map(|operand| operand.syntax().clone())
        } else if let Some(update) = JsPostUpdateExpression::cast_ref(&node) {
            update.operand().ok().map(|operand| operand.syntax().clone())
        } else {
            None
        };
        let Some(target) = target else {
            continue;
        };
        for descendant in target.descendants() {
            if JsStaticMemberAssignment::can_cast(descendant.kind())
                || JsComputedMemberAssignment::can_cast(descendant.kind())
            {
                return true;
            }
            if let Some(identifier) = JsIdentifierAssignment::cast_ref(&descendant) {
                let is_local = model
                    .binding(&identifier)
                    .is_some_and(|binding| {
                        local_range.contains_range(binding.syntax().text_trimmed_range())
                    });
                if !is_local {
                    return true;
                }
            }
        }
    }
    false
}

/// Returns `true` if `initializer` and `guard` use a variable with the same name.
fn shares_variable(initializer: &AnyJsExpression, guard: &JsIfStatement) -> bool {
    let names: Vec<_> = variable_names(&initializer.clone().into()).collect();
    !names.is_empty()
        && variable_names(&AnyJsModuleItem::AnyJsStatement(guard.clone().into()).into())
            .any(|name| names.contains(&name))
}

/// Returns the names of the variables that `fragment` reads or assigns. `this` and `super`
/// count as variables.
fn variable_names(fragment: &AnyJsCodeFragment) -> impl Iterator<Item = TokenText> {
    fragment
        .syntax()
        .preorder_of_kinds(VARIABLE_NAME_KINDS)
        .filter_map(|event| {
            let WalkEvent::Enter(node) = event else {
                return None;
            };
            let token = if let Some(reference) = JsReferenceIdentifier::cast_ref(&node) {
                reference.value_token()
            } else if let Some(assignment) = JsIdentifierAssignment::cast_ref(&node) {
                assignment.name_token()
            } else if let Some(this) = JsThisExpression::cast_ref(&node) {
                this.this_token()
            } else {
                JsSuperExpression::cast(node)?.super_token()
            };
            token.ok().map(|token| token.token_text_trimmed())
        })
}

/// Returns `true` if `reference` is only used as a type, as in `let value: typeof result`.
fn is_in_type_query(reference: &JsReferenceIdentifier) -> bool {
    reference
        .syntax()
        .ancestors()
        .skip(1)
        .find(|ancestor| !TsQualifiedName::can_cast(ancestor.kind()))
        .is_some_and(|ancestor| TsTypeofType::can_cast(ancestor.kind()))
}

/// Returns `true` if `fragment` contains something that calls a function.
fn contains_call(fragment: &AnyJsCodeFragment) -> bool {
    fragment
        .syntax()
        .preorder_of_kinds(CALL_KINDS)
        .any(|event| match event {
            WalkEvent::Enter(node) => {
                JsTemplateExpression::cast(node).is_none_or(|template| template.tag().is_some())
            }
            WalkEvent::Leave(_) => false,
        })
}

const LOOP_KINDS: SyntaxKindSet<JsLanguage> = JsDoWhileStatement::KIND_SET
    .union(JsForInStatement::KIND_SET)
    .union(JsForOfStatement::KIND_SET)
    .union(JsForStatement::KIND_SET)
    .union(JsWhileStatement::KIND_SET);

/// The statements that a `break` statement without a label applies to.
const BREAK_TARGET_KINDS: SyntaxKindSet<JsLanguage> = LOOP_KINDS.union(JsSwitchStatement::KIND_SET);

/// The `break` statements, and the statements that own the `break` statements inside them.
const BREAK_SEARCH_KINDS: SyntaxKindSet<JsLanguage> =
    BREAK_TARGET_KINDS.union(JsBreakStatement::KIND_SET);

/// The pauses of the current function, and the [`FUNCTION_KINDS`] whose pauses belong to
/// another function.
const SUSPENSION_SEARCH_KINDS: SyntaxKindSet<JsLanguage> = JsAwaitExpression::KIND_SET
    .union(JsYieldExpression::KIND_SET)
    .union(FUNCTION_KINDS);

/// Function declarations, which can be called before the statement that declares them.
const HOISTED_FUNCTION_KINDS: SyntaxKindSet<JsLanguage> =
    JsFunctionDeclaration::KIND_SET.union(JsFunctionExportDefaultDeclaration::KIND_SET);

const VARIABLE_NAME_KINDS: SyntaxKindSet<JsLanguage> = JsReferenceIdentifier::KIND_SET
    .union(JsIdentifierAssignment::KIND_SET)
    .union(JsThisExpression::KIND_SET)
    .union(JsSuperExpression::KIND_SET);

const EXPLICIT_SIDE_EFFECT_SEARCH_KINDS: SyntaxKindSet<JsLanguage> =
    JsAssignmentExpression::KIND_SET
        .union(JsPreUpdateExpression::KIND_SET)
        .union(JsPostUpdateExpression::KIND_SET)
        .union(JsUnaryExpression::KIND_SET)
        .union(FUNCTION_KINDS);

const CALL_KINDS: SyntaxKindSet<JsLanguage> = JsCallExpression::KIND_SET
    .union(JsNewExpression::KIND_SET)
    .union(JsTemplateExpression::KIND_SET);
