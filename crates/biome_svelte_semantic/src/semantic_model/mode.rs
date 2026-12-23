//! Component mode classification: whether a component uses runes, the legacy
//! syntax, or neither in a way Biome can tell.
//!
//! The `runes` option of `<svelte:options>` decides the mode. Without it, a
//! runes marker selects runes mode and otherwise a legacy marker selects
//! legacy mode, which is how Svelte infers the mode from the component.

use super::builder::ModelBuilder;
use super::javascript::Placement;
use super::model::*;
use super::snippets::SvelteSnippet;
use biome_js_semantic::SVELTE_RUNES;
use biome_js_syntax::{
    AnyJsDeclarationClause, AnyJsExportClause, AnyJsFunctionBoundary, AnyJsIdentifierReference,
    AnyJsModuleItem, AnyJsRoot, AnyJsStatement, JsAwaitExpression, JsComputedMemberName, JsExport,
    JsForOfStatement, JsSyntaxNode,
};
use biome_rowan::{AstNode, WalkEvent};

/// Names that Svelte provides in legacy mode and that mark a component as
/// legacy when referenced.
pub(crate) const LEGACY_PROPS: [&str; 2] = ["$$props", "$$restProps"];

/// Classifies the component from its `runes` option and the markers of its
/// placed guest trees.
pub(crate) fn component_mode(
    builder: &ModelBuilder,
    runes_option: Option<bool>,
    placed: &[(&SvelteSnippet, SnippetId, Option<Placement>)],
) -> ComponentMode {
    match runes_option {
        Some(true) => return ComponentMode::Runes,
        Some(false) => return ComponentMode::Legacy,
        None => {}
    }
    let mut mode = ComponentMode::Undetermined;
    for (snippet, _, placement) in placed {
        let Some(placement) = placement else {
            continue;
        };
        let is_instance = matches!(
            placement.host,
            SnippetHost::Script(script) if builder.data.scripts[script].kind == ScriptKind::Instance
        );
        match snippet_mode(snippet, placement.host, is_instance) {
            // A runes marker anywhere puts the component in runes mode, so the
            // remaining guest trees cannot change the result.
            ComponentMode::Runes => return ComponentMode::Runes,
            ComponentMode::Legacy => mode = ComponentMode::Legacy,
            ComponentMode::Undetermined => {}
        }
    }
    mode
}

/// Returns the mode that the markers of one guest tree select: runes mode if
/// the tree has a runes marker, otherwise legacy mode if it has a legacy
/// marker.
///
/// Runes cannot be shadowed, because Svelte rejects declarations whose name
/// starts with `$`, so a free reference spelled like a rune is a rune.
fn snippet_mode(snippet: &SvelteSnippet, host: SnippetHost, is_instance: bool) -> ComponentMode {
    let mut mode = ComponentMode::Undetermined;
    for event in snippet
        .root
        .syntax()
        .preorder_of_kinds(AnyJsIdentifierReference::KIND_SET)
    {
        if let WalkEvent::Enter(node) = event
            && let Some(reference) = AnyJsIdentifierReference::cast(node)
            && let Ok(token) = reference.value_token()
            && snippet.js.binding(&reference).is_none()
        {
            let name = token.text_trimmed();
            if SVELTE_RUNES.contains(&name) {
                return ComponentMode::Runes;
            } else if LEGACY_PROPS.contains(&name) {
                mode = ComponentMode::Legacy;
            }
        }
    }
    let template_expression = matches!(
        host,
        SnippetHost::Expression | SnippetHost::BindTarget | SnippetHost::Declaration
    );
    if (is_instance || template_expression) && has_top_level_await(snippet.root.syntax()) {
        return ComponentMode::Runes;
    }
    if is_instance && let AnyJsRoot::JsModule(module) = snippet.root {
        for item in module.items() {
            match item {
                AnyJsModuleItem::AnyJsStatement(AnyJsStatement::JsLabeledStatement(label))
                    if label
                        .label_token()
                        .is_ok_and(|token| token.text_trimmed() == "$") =>
                {
                    return ComponentMode::Legacy;
                }
                AnyJsModuleItem::JsExport(export) if exports_let(&export) => {
                    return ComponentMode::Legacy;
                }
                _ => {}
            }
        }
    }
    mode
}

/// Returns whether `export` declares mutable variables, as `export let a` does.
fn exports_let(export: &JsExport) -> bool {
    matches!(
        export.export_clause(),
        Ok(AnyJsExportClause::AnyJsDeclarationClause(
            AnyJsDeclarationClause::JsVariableDeclarationClause(clause)
        )) if clause.declaration().is_ok_and(|declaration| !declaration.is_const())
    )
}

/// Returns whether `root` contains an `await` outside every function.
fn has_top_level_await(root: &JsSyntaxNode) -> bool {
    let mut events = root.preorder_of_kinds(
        JsAwaitExpression::KIND_SET
            .union(JsForOfStatement::KIND_SET)
            .union(AnyJsFunctionBoundary::KIND_SET),
    );
    while let Some(event) = events.next() {
        let WalkEvent::Enter(node) = event else {
            continue;
        };
        if JsAwaitExpression::can_cast(node.kind())
            || JsForOfStatement::cast_ref(&node)
                .is_some_and(|statement| statement.await_token().is_some())
        {
            return true;
        }
        if AnyJsFunctionBoundary::can_cast(node.kind()) {
            events.skip_subtree();
            // A computed name, as in `{ [await key]() {} }`, runs where the
            // method is defined.
            if node
                .children()
                .find(|child| JsComputedMemberName::can_cast(child.kind()))
                .is_some_and(|name| has_top_level_await(&name))
            {
                return true;
            }
        }
    }
    false
}
