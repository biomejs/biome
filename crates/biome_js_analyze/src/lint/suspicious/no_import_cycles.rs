use crate::services::database::ResolvedImports;
use biome_analyze::{
    Rule, RuleDiagnostic, RuleDomain, RuleSource, context::RuleContext, declare_lint_rule,
};
use biome_console::markup;
use biome_diagnostics::Severity;
use biome_js_syntax::AnyJsImportLike;
use biome_module_graph::{
    JsImportPhase, JsModuleInfo, JsModuleScc, ModuleGraphGeneration, ModuleInfo, ModuleInfoKind,
    js_module_sccs,
};
use biome_resolver::ResolvedPath;
use biome_rowan::AstNode;
use biome_rule_options::no_import_cycles::NoImportCyclesOptions;
use camino::Utf8PathBuf;
use rustc_hash::FxHashSet;

declare_lint_rule! {
    /// Prevent import cycles.
    ///
    /// This rule warns when a file imports another file that, either directly
    /// or indirectly, imports the original file again.
    ///
    /// Cycles can lead to symbols that are unexpectedly `undefined` and are
    /// generally considered poor code hygiene.
    ///
    /// If a cycle is detected, it is advised to move code such that imports
    /// only go in a single direction, i.e. they don't point "back" to the
    /// importing file.
    ///
    /// However, files that import themselves are allowed, and the rule won't trigger for these use cases.
    /// This allows for encapsulation of functions/variables into a namespace instead of using a
    /// static class (triggers [noStaticOnlyClass](https://biomejs.dev/linter/rules/no-static-only-class)).
    ///
    /// :::note
    /// This rule is computationally expensive. If you are particularly
    /// pressed for lint time, or don't think you have an issue with dependency
    /// cycles, you may not want this rule enabled.
    /// :::
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```js,expect_diagnostic,file=foobar.js
    /// import { baz } from "./baz.js";
    ///
    /// export function foo() {
    ///     baz();
    /// }
    ///
    /// export function bar() {
    ///     console.log("foobar");
    /// }
    /// ```
    ///
    /// ```js,expect_diagnostic,file=baz.js
    /// import { bar } from "./foobar.js";
    ///
    /// export function baz() {
    ///     bar();
    /// }
    /// ```
    ///
    /// ### Valid
    ///
    /// ```js,file=foo.js
    /// import { baz } from "./baz.js";
    ///
    /// export function foo() {
    ///     baz();
    /// }
    /// ```
    ///
    /// ```js,file=bar.js
    /// export function bar() {
    ///     console.log("foobar");
    /// }
    /// ```
    ///
    /// ```js,file=baz.js
    /// import { bar } from "./bar.js";
    ///
    /// export function baz() {
    ///     bar();
    /// }
    /// ```
    ///
    /// ```js,file=foobaz.js
    /// export function foo() {
    ///     console.log("foobaz");
    /// }
    ///
    /// export * as baz from './foobaz.js';
    ///
    /// import { baz } from './foobaz.js';
    /// ```
    ///
    /// ```ts,file=types.ts
    /// import type { bar } from "./qux.ts";
    ///
    /// export type Foo = {
    ///   bar: typeof bar;
    /// };
    /// ```
    ///
    /// ```ts,file=qux.ts
    /// import type { Foo } from "./types.ts";
    ///
    /// export function bar(foo: Foo) {
    ///     console.log(foo);
    /// }
    /// ```
    ///
    /// ## Options
    ///
    /// The rule provides the options described below.
    ///
    /// ### `ignoreTypes`
    ///
    /// Ignores type-only imports when finding an import cycle. A type-only import (`import type`)
    /// will be removed by the compiler, so it cuts an import cycle at runtime. Note that named type
    /// imports (`import { type Foo }`) aren't considered as type-only because it's not removed by
    /// the compiler if the `verbatimModuleSyntax` option is enabled. Enabled by default.
    ///
    /// ```json,options
    /// {
    ///   "options": {
    ///     "ignoreTypes": false
    ///   }
    /// }
    /// ```
    ///
    /// #### Invalid
    ///
    /// ```ts,file=types.ts
    /// import type { bar } from "./qux.ts";
    ///
    /// export type Foo = {
    ///   bar: typeof bar;
    /// };
    /// ```
    ///
    /// ```ts,use_options,expect_diagnostic,file=qux.ts
    /// import type { Foo } from "./types.ts";
    ///
    /// export function bar(foo: Foo) {
    ///     console.log(foo);
    /// }
    /// ```
    pub NoImportCycles {
        version: "2.0.0",
        name: "noImportCycles",
        language: "js",
        sources: &[
            RuleSource::EslintImport("no-cycle").same(),
        ],
        severity: Severity::Warning,
        recommended: false,
        domains: &[RuleDomain::Project],
    }
}

impl Rule for NoImportCycles {
    type Query = ResolvedImports<AnyJsImportLike>;
    type State = Box<[ResolvedPath]>;
    type Signals = Option<Self::State>;
    type Options = NoImportCyclesOptions;

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        let db = ctx.db();
        let owner = ctx.module_info_for_path(ctx.file_path())?;
        let ModuleInfoKind::Js(module_info) = owner.kind(db) else {
            return None;
        };
        let node = ctx.query();

        let import_path = module_info.get_import_path_by_js_node(node)?;

        let options = ctx.options();
        if options.ignore_types()
            && node.is_static_import()
            && import_path.phase == JsImportPhase::Type
        {
            return None;
        }

        let component = js_module_sccs(db, ModuleGraphGeneration::get(db))
            .cyclic_component(ctx.file_path())?;

        let resolved = import_path.resolve_js(db, owner);
        let resolved_path_path = resolved.path().as_path()?;

        // Components leave out `node_modules`, so this also skips imports of
        // dependencies.
        if !component.contains(resolved_path_path) {
            return None;
        }

        let target_owner = ctx.module_info_for_path(resolved_path_path)?;
        let ModuleInfoKind::Js(imports) = target_owner.kind(db) else {
            return None;
        };

        find_cycle(
            ctx,
            component,
            resolved.path(),
            target_owner,
            imports.clone(),
        )
    }

    fn diagnostic(ctx: &RuleContext<Self>, state: &Self::State) -> Option<RuleDiagnostic> {
        let node = ctx.query();

        let cwd = Utf8PathBuf::from(
            std::env::current_dir()
                .map_or_default(|cwd| cwd.to_string_lossy().to_string()),
        );

        let mut note = markup!("This import resolves to ").to_owned();
        for (i, path) in state.iter().enumerate() {
            if i > 0 {
                note.extend_with(markup!("\n    ... which imports "));
            }

            let Some(path) = path.as_path() else {
                continue;
            };

            match path.strip_prefix(&cwd) {
                Ok(relative_path) => {
                    note.extend_with(markup!(<Info>{relative_path.as_str()}</Info>))
                }
                Err(_) => note.extend_with(markup!(<Info>{path.as_str()}</Info>)),
            }
        }
        note.extend_with(markup!("\n    ... which is the file we're importing from."));

        Some(
            RuleDiagnostic::new(
                rule_category!(),
                node.range(),
                markup!("This import is part of a cycle."),
            )
            .note(note)
            .note(markup! {
                "Modules in a cycle can be loaded in an unexpected order, so values they import may still be uninitialized when they are used. Cycles also make dependencies harder to follow."
            })
            .note(markup! {
                "Break the cycle, for example by moving the shared code into a separate module that the files import instead."
            }),
        )
    }
}

/// Attempts to find a cycle by traversing the imports from `start_path` and
/// finding those that lead back to `ctx.file_path()`.
///
/// Cycles that don't lead back to `ctx.file_path()` are not reported, since
/// they should be reported for the respective files instead.
///
/// `component` is the component of `ctx.file_path()`. `imports` are the
/// imports found in `start_path`.
///
/// If a cycle is found, this returns a vector with all the paths involved in
/// the cycle, starting with `start_path` and ending with `ctx.file_path()`.
fn find_cycle(
    ctx: &RuleContext<NoImportCycles>,
    component: JsModuleScc,
    start_path: &ResolvedPath,
    mut owner: ModuleInfo,
    mut module_info: JsModuleInfo,
) -> Option<Box<[ResolvedPath]>> {
    let db = ctx.db();
    let options = ctx.options();
    let mut seen = FxHashSet::default();
    let mut stack: Vec<(ResolvedPath, ModuleInfo, JsModuleInfo)> = Vec::new();

    'outer: loop {
        for import in module_info.all_import_paths() {
            if options.ignore_types()
                && !import.kind.is_dynamic()
                && import.phase == JsImportPhase::Type
            {
                continue;
            }

            let resolved = import.resolve_js(db, owner);
            let Some(path) = resolved.path().as_path() else {
                continue;
            };

            // A module outside the component has no imports that lead back to
            // `ctx.file_path()`. Components leave out `node_modules`, so this
            // also keeps the search out of dependencies.
            if !component.contains(path) {
                continue;
            }

            if !seen.insert(resolved.path().clone()) {
                continue;
            }

            if path == ctx.file_path() {
                // https://github.com/biomejs/biome/issues/6569
                // prevent flagging on import cycles when they are isolated to a single file
                if stack.is_empty() && start_path.as_path() == Some(path) {
                    continue;
                }

                // Return all the paths from `start_path` to `resolved_path`:
                let paths = Some(start_path.clone())
                    .into_iter()
                    .chain(stack.iter().map(|(path, _, _)| path.clone()))
                    .chain(Some(resolved.path().clone()))
                    .collect::<Vec<_>>()
                    .into_boxed_slice();

                return Some(paths);
            }

            if let Some(next_owner) = ctx.module_info_for_path(path)
                && let ModuleInfoKind::Js(next_module_info) = next_owner.kind(db)
            {
                let next_module_info = next_module_info.clone();
                stack.push((resolved.path().clone(), owner, module_info));
                owner = next_owner;
                module_info = next_module_info;
                continue 'outer;
            }
        }

        match stack.pop() {
            Some((_previous_path, previous_owner, previous_module_info)) => {
                owner = previous_owner;
                module_info = previous_module_info;
            }
            None => break,
        }
    }

    None
}
