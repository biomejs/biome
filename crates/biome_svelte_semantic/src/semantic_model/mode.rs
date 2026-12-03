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
    AnyJsIdentifierReference, AnyJsModuleItem, AnyJsRoot, AnyJsStatement, JsAwaitExpression,
    JsExport, JsForOfStatement, JsSyntaxKind, JsSyntaxNode, JsVariableDeclaration,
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
    let mut markers = ModeMarkers::default();
    for (snippet, _, placement) in placed {
        let Some(placement) = placement else {
            continue;
        };
        let is_instance = matches!(
            placement.host,
            SnippetHost::Script(script) if builder.data.scripts[script].kind == ScriptKind::Instance
        );
        collect_mode_markers(snippet, placement.host, is_instance, &mut markers);
    }
    if markers.runes {
        ComponentMode::Runes
    } else if markers.legacy {
        ComponentMode::Legacy
    } else {
        ComponentMode::Undetermined
    }
}

/// Markers of the component mode found in the guest trees.
#[derive(Default)]
struct ModeMarkers {
    runes: bool,
    legacy: bool,
}

/// Reads the markers that decide the component mode from one guest tree.
///
/// Runes cannot be shadowed, because Svelte rejects declarations whose name
/// starts with `$`, so a free reference spelled like a rune is a rune.
fn collect_mode_markers(
    snippet: &SvelteSnippet,
    host: SnippetHost,
    is_instance: bool,
    markers: &mut ModeMarkers,
) {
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
                markers.runes = true;
            } else if LEGACY_PROPS.contains(&name) {
                markers.legacy = true;
            }
        }
    }
    let template_expression = matches!(
        host,
        SnippetHost::Expression | SnippetHost::BindTarget | SnippetHost::Declaration
    );
    if (is_instance || template_expression) && has_top_level_await(snippet.root.syntax()) {
        markers.runes = true;
    }
    if is_instance && let AnyJsRoot::JsModule(module) = snippet.root {
        for item in module.items() {
            match item {
                AnyJsModuleItem::AnyJsStatement(AnyJsStatement::JsLabeledStatement(label))
                    if label
                        .label_token()
                        .is_ok_and(|token| token.text_trimmed() == "$") =>
                {
                    markers.legacy = true;
                }
                AnyJsModuleItem::JsExport(export) if exports_let(&export) => {
                    markers.legacy = true;
                }
                _ => {}
            }
        }
    }
}

fn exports_let(export: &JsExport) -> bool {
    export
        .syntax()
        .descendants()
        .find_map(JsVariableDeclaration::cast)
        .is_some_and(|declaration| {
            !declaration.is_const()
                && declaration
                    .syntax()
                    .ancestors()
                    .skip(1)
                    .take_while(|ancestor| ancestor != export.syntax())
                    .all(|ancestor| !is_function_boundary(ancestor.kind()))
        })
}

/// Returns whether `root` contains an `await` outside every function.
fn has_top_level_await(root: &JsSyntaxNode) -> bool {
    root.descendants().any(|node| {
        let is_await = JsAwaitExpression::can_cast(node.kind())
            || JsForOfStatement::cast_ref(&node)
                .is_some_and(|statement| statement.await_token().is_some());
        is_await
            && node
                .ancestors()
                .skip(1)
                .take_while(|ancestor| ancestor != root)
                .all(|ancestor| !is_function_boundary(ancestor.kind()))
    })
}

fn is_function_boundary(kind: JsSyntaxKind) -> bool {
    matches!(
        kind,
        JsSyntaxKind::JS_FUNCTION_DECLARATION
            | JsSyntaxKind::JS_FUNCTION_EXPORT_DEFAULT_DECLARATION
            | JsSyntaxKind::JS_FUNCTION_EXPRESSION
            | JsSyntaxKind::JS_ARROW_FUNCTION_EXPRESSION
            | JsSyntaxKind::JS_METHOD_CLASS_MEMBER
            | JsSyntaxKind::JS_METHOD_OBJECT_MEMBER
            | JsSyntaxKind::JS_GETTER_CLASS_MEMBER
            | JsSyntaxKind::JS_GETTER_OBJECT_MEMBER
            | JsSyntaxKind::JS_SETTER_CLASS_MEMBER
            | JsSyntaxKind::JS_SETTER_OBJECT_MEMBER
            | JsSyntaxKind::JS_CONSTRUCTOR_CLASS_MEMBER
            | JsSyntaxKind::JS_PROPERTY_CLASS_MEMBER
            | JsSyntaxKind::JS_STATIC_INITIALIZATION_BLOCK_CLASS_MEMBER
    )
}
