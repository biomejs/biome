//! The JavaScript pass: declares the names of each guest tree in the scope the
//! template pass chose for it, and resolves the names each guest tree leaves
//! free.

use super::builder::{ModelBuilder, NewSymbol};
use super::mode::LEGACY_PROPS;
use super::model::*;
use super::snippets::SvelteSnippet;
use biome_js_semantic::{Binding, JsDeclarationKind, SVELTE_RUNES};
use biome_js_syntax::{
    AnyJsExpression, AnyJsIdentifierReference, AnyJsRoot, AnyJsStatement, JsAssignmentOperator,
    JsImport, JsSvelteEachIndex, JsSvelteSnippetRoot, JsSyntaxKind, JsSyntaxNode,
    JsVariableDeclaration, TsIdentifierBinding, TsImportEqualsDeclaration, unescape_js_identifier,
};
use biome_rowan::{AstNode, Text, TextRange, TokenText, WalkEvent};
use rustc_hash::FxHashSet;

/// Names that Svelte provides in legacy mode without marking it.
const LEGACY_GLOBALS: [&str; 1] = ["$$slots"];

/// Where the declarations of a guest tree go, and what kind they are.
#[derive(Clone, Copy)]
pub(crate) struct Placement {
    pub(crate) host: SnippetHost,
    pub(crate) scope: ScopeId,
    pub(crate) name_scope: Option<ScopeId>,
}

/// Declares the top-level names of a guest tree.
///
/// Returns the declared `let` and `var` bindings of an instance script that
/// are exported, which receive props from the parent outside runes mode.
pub(crate) fn declare_bindings(
    builder: &mut ModelBuilder,
    snippet: &SvelteSnippet,
    snippet_id: SnippetId,
    placement: Placement,
) -> Vec<SymbolId> {
    let mut exported_lets = Vec::new();
    if snippet.root.syntax().text_trimmed_range().is_empty() {
        return exported_lets;
    }
    let root = snippet.root.syntax();
    let root_scope = snippet.js.scope(root);
    let scopes = std::iter::once(root_scope.clone()).chain(
        root_scope
            .children()
            .filter(|child| child.syntax() == *root),
    );
    let is_instance_script = matches!(
        placement.host,
        SnippetHost::Script(script) if builder.data.scripts[script].kind == ScriptKind::Instance
    );
    let mut seen = FxHashSet::default();
    for js_scope in scopes {
        for binding in js_scope.bindings() {
            let syntax = binding.syntax();
            let Some(name_token) = syntax.first_token() else {
                continue;
            };
            let local_range = name_token.text_trimmed_range();
            if !seen.insert(local_range) {
                continue;
            }
            let (scope, kind) = binding_placement(snippet.root, &binding, placement);
            let name = name_token.token_text_trimmed();
            let range = local_range + snippet.range_offset();
            let declaration = syntax
                .ancestors()
                .find(|ancestor| {
                    AnyJsStatement::can_cast(ancestor.kind()) || JsImport::can_cast(ancestor.kind())
                })
                .map_or(range, |node| {
                    node.text_trimmed_range() + snippet.range_offset()
                });
            // Template declarations are runtime values. The guest model cannot
            // classify the binding positions of the Svelte roots that hold them.
            let capabilities = if matches!(
                placement.host,
                SnippetHost::Script(_) | SnippetHost::Generics(_)
            ) {
                binding_capabilities(&binding)
            } else {
                BindingCapabilities {
                    value: true,
                    ty: false,
                    namespace: false,
                }
            };
            let symbol = builder.add_symbol(NewSymbol {
                semantic_name: identifier_semantic_name(name.clone()),
                name,
                range,
                declaration,
                snippet: Some(snippet_id),
                scope,
                kind,
                declares_value: capabilities.value,
                declares_type: capabilities.ty,
                declares_namespace: capabilities.namespace,
            });
            collect_bound_references(builder, snippet, snippet_id, symbol, &binding);
            if is_instance_script
                && placement.scope == scope
                && binding.is_exported()
                && is_reassignable_variable(&syntax)
            {
                exported_lets.push(symbol);
            }
        }
    }
    exported_lets
}

fn binding_placement(
    root: &AnyJsRoot,
    binding: &Binding,
    placement: Placement,
) -> (ScopeId, SymbolKind) {
    let syntax = binding.syntax();
    match placement.host {
        SnippetHost::Script(_) => (
            placement.scope,
            if binding.is_imported() {
                SymbolKind::Import
            } else {
                SymbolKind::Local
            },
        ),
        SnippetHost::Generics(_) => (placement.scope, SymbolKind::Generic),
        SnippetHost::EachBinding => {
            let is_index = syntax
                .ancestors()
                .any(|ancestor| JsSvelteEachIndex::can_cast(ancestor.kind()));
            (
                placement.scope,
                if is_index {
                    SymbolKind::EachIndex
                } else {
                    SymbolKind::EachContext
                },
            )
        }
        SnippetHost::AwaitValue => (placement.scope, SymbolKind::AwaitValue),
        SnippetHost::AwaitError => (placement.scope, SymbolKind::AwaitError),
        SnippetHost::SnippetSignature => {
            let is_name = JsSvelteSnippetRoot::cast_ref(root.syntax())
                .and_then(|root| root.name().ok())
                .is_some_and(|name| {
                    name.syntax().text_trimmed_range() == syntax.text_trimmed_range()
                });
            if is_name {
                (
                    placement.name_scope.unwrap_or(placement.scope),
                    SymbolKind::Snippet,
                )
            } else {
                (placement.scope, SymbolKind::SnippetParameter)
            }
        }
        SnippetHost::Declaration
        | SnippetHost::Expression
        | SnippetHost::BindTarget
        | SnippetHost::Unknown => (placement.scope, SymbolKind::Tag),
    }
}

fn is_reassignable_variable(syntax: &JsSyntaxNode) -> bool {
    syntax
        .ancestors()
        .find_map(JsVariableDeclaration::cast)
        .is_some_and(|declaration| !declaration.is_const())
}

fn collect_bound_references(
    builder: &mut ModelBuilder,
    snippet: &SvelteSnippet,
    snippet_id: SnippetId,
    symbol: SymbolId,
    binding: &Binding,
) {
    for reference in binding.all_references() {
        let Some(reference_node) = AnyJsIdentifierReference::cast(reference.syntax()) else {
            continue;
        };
        let Ok(token) = reference_node.value_token() else {
            continue;
        };
        let namespace = reference_namespace(&reference_node);
        let symbol_data = &builder.data.symbols[symbol];
        let name = token.token_text_trimmed();
        // The guest model resolves `$store` to `store` when it is a store
        // subscription.
        let base = if name.text().starts_with('$') && !symbol_data.name.text().starts_with('$') {
            RefBase::Store
        } else {
            RefBase::Bare
        };
        let access = if base == RefBase::Store {
            Access::Read
        } else {
            access_of(&reference_node, reference.is_write(), false)
        };
        let resolves = symbol_data.declares_in(namespace)
            || (access == Access::Type
                && namespace == Namespace::Value
                && symbol_data.kind == SymbolKind::Import
                && symbol_data.declares_type);
        if !resolves {
            continue;
        }
        builder.add_reference(ReferenceData {
            range: token.text_trimmed_range() + snippet.range_offset(),
            name,
            snippet: Some(snippet_id),
            site: RefSite::Identifier,
            namespace,
            scope: None,
            base,
            access,
            resolution: Resolution::Symbol(symbol),
        });
    }
}

/// Resolves the names that a guest tree leaves free.
pub(crate) fn collect_free_references(
    builder: &mut ModelBuilder,
    snippet: &SvelteSnippet,
    snippet_id: SnippetId,
    host: SnippetHost,
    scope: ScopeId,
    globals: &[Box<str>],
) {
    for event in snippet
        .root
        .syntax()
        .preorder_of_kinds(AnyJsIdentifierReference::KIND_SET)
    {
        let (reference, token) = if let WalkEvent::Enter(node) = event
            && let Some(reference) = AnyJsIdentifierReference::cast_ref(&node)
            && let Ok(token) = reference.value_token()
        {
            (reference, token)
        } else {
            continue;
        };
        let name = token.token_text_trimmed();
        let namespace = reference_namespace(&reference);
        let is_bind_target =
            host == SnippetHost::BindTarget && is_root_identifier(snippet.root, &reference);
        let access = access_of(&reference, false, is_bind_target);
        let (resolution, base) = if let Some(binding) = snippet.js.binding(&reference) {
            let capabilities = binding_capabilities(&binding);
            let resolves = capabilities.declares_in(namespace)
                || (access == Access::Type
                    && namespace == Namespace::Value
                    && binding.is_imported()
                    && capabilities.ty);
            if resolves {
                continue;
            }
            if namespace == Namespace::Value {
                (Resolution::Unresolved, RefBase::Bare)
            } else {
                (Resolution::Unknowable, RefBase::Bare)
            }
        } else {
            let is_global = |name: &str| {
                snippet.js.is_global_reference(&reference)
                    || globals.iter().any(|global| global.as_ref() == name)
            };
            resolve_free_name(builder, scope, namespace, name.text(), access, is_global)
        };
        let access = if base == RefBase::Store {
            Access::Read
        } else {
            access
        };
        builder.add_reference(ReferenceData {
            range: token.text_trimmed_range() + snippet.range_offset(),
            name,
            snippet: Some(snippet_id),
            site: RefSite::Identifier,
            namespace,
            scope: Some(scope),
            base,
            access,
            resolution,
        });
    }
}

/// Resolves a name that no guest tree declares, from `scope` outwards.
///
/// Runes and the legacy `$$` names are Svelte globals. A `$name` that is
/// not a rune is a store subscription of `name`.
pub(crate) fn resolve_free_name(
    builder: &ModelBuilder,
    scope: ScopeId,
    namespace: Namespace,
    name: &str,
    access: Access,
    is_global: impl Fn(&str) -> bool,
) -> (Resolution, RefBase) {
    let name = unescape_js_identifier(name);
    let name = name.as_ref();
    match lookup(builder, scope, namespace, name, access) {
        Lookup::Symbol(symbol) => return (Resolution::Symbol(symbol), RefBase::Bare),
        Lookup::Unknowable => return (Resolution::Unknowable, RefBase::Bare),
        Lookup::Missing => {}
    }
    if namespace != Namespace::Value {
        return (Resolution::Unknowable, RefBase::Bare);
    }
    if SVELTE_RUNES.contains(&name)
        || LEGACY_PROPS.contains(&name)
        || LEGACY_GLOBALS.contains(&name)
    {
        return (Resolution::Global, RefBase::Bare);
    }
    // Svelte rejects store subscriptions inside `<script module>`.
    if let Some(store) = name.strip_prefix('$')
        && !store.is_empty()
        && !store.starts_with('$')
        && builder.data.scopes[scope].kind != ScopeKind::Module
    {
        return match lookup(builder, scope, Namespace::Value, store, Access::Read) {
            Lookup::Symbol(symbol) => (Resolution::Symbol(symbol), RefBase::Store),
            Lookup::Unknowable => (Resolution::Unknowable, RefBase::Store),
            Lookup::Missing => (Resolution::Unresolved, RefBase::Store),
        };
    }
    if is_global(name) {
        (Resolution::Global, RefBase::Bare)
    } else {
        (Resolution::Unresolved, RefBase::Bare)
    }
}

/// Returns whether `reference` is the whole expression of a template
/// snippet, as `value` is in `bind:value={value}`.
fn is_root_identifier(root: &AnyJsRoot, reference: &AnyJsIdentifierReference) -> bool {
    let Some(expression) = root_expression(root) else {
        return false;
    };
    let Some(AnyJsExpression::JsIdentifierExpression(identifier)) =
        expression.omit_parentheses().omit_type_wrappers()
    else {
        return false;
    };
    identifier
        .name()
        .is_ok_and(|name| name.syntax() == reference.syntax())
}

fn root_expression(root: &AnyJsRoot) -> Option<AnyJsExpression> {
    match root {
        AnyJsRoot::JsExpressionTemplateRoot(root) => root.expression(),
        AnyJsRoot::JsExpressionSnippet(root) => root.expression().ok(),
        _ => None,
    }
}

pub(crate) enum Lookup {
    Symbol(SymbolId),
    Missing,
    Unknowable,
}

pub(crate) fn lookup(
    builder: &ModelBuilder,
    mut scope: ScopeId,
    namespace: Namespace,
    name: &str,
    access: Access,
) -> Lookup {
    loop {
        let data = &builder.data.scopes[scope];
        let named = data.by_name.get(name).map_or(&[][..], Vec::as_slice);
        if let Some(symbol) = named.iter().copied().find(|id| {
            let symbol = &builder.data.symbols[*id];
            symbol.declares_in(namespace)
                || (access == Access::Type
                    && namespace == Namespace::Value
                    && symbol.kind == SymbolKind::Import
                    && symbol.declares_type)
        }) {
            return Lookup::Symbol(symbol);
        }
        if !data.open[namespace.index()].is_empty() {
            return Lookup::Unknowable;
        }
        let Some(parent) = data.parent else {
            return Lookup::Missing;
        };
        scope = parent;
    }
}

#[derive(Clone, Copy)]
struct BindingCapabilities {
    value: bool,
    ty: bool,
    namespace: bool,
}

impl BindingCapabilities {
    fn declares_in(self, namespace: Namespace) -> bool {
        match namespace {
            Namespace::Value => self.value,
            Namespace::Type => self.ty,
            Namespace::Namespace => self.namespace,
        }
    }
}

fn binding_capabilities(binding: &Binding) -> BindingCapabilities {
    let declaration_kind = binding.declaration_kind();
    let type_only = is_type_only_binding(binding);
    BindingCapabilities {
        value: !type_only
            && (declaration_kind.declares_value() || declaration_kind == JsDeclarationKind::Module),
        ty: type_only || declaration_kind.declares_type(),
        namespace: declaration_kind.declares_namespace()
            || matches!(
                declaration_kind,
                JsDeclarationKind::Enum
                    | JsDeclarationKind::Import
                    | JsDeclarationKind::ImportType
                    | JsDeclarationKind::Module
                    | JsDeclarationKind::Unknown
            ),
    }
}

fn identifier_semantic_name(name: TokenText) -> Text {
    match unescape_js_identifier(name.text()) {
        std::borrow::Cow::Borrowed(_) => name.into(),
        std::borrow::Cow::Owned(decoded) => decoded.into(),
    }
}

fn reference_namespace(reference: &AnyJsIdentifierReference) -> Namespace {
    let outer = reference
        .syntax()
        .ancestors()
        .skip(1)
        .find(|node| node.kind() != JsSyntaxKind::TS_QUALIFIED_NAME);
    if outer.is_some_and(|node| node.kind() == JsSyntaxKind::TS_TYPEOF_TYPE) {
        return Namespace::Value;
    }
    if reference
        .syntax()
        .parent()
        .is_some_and(|parent| parent.kind() == JsSyntaxKind::TS_QUALIFIED_NAME)
    {
        return Namespace::Namespace;
    }
    if reference.is_only_type() {
        Namespace::Type
    } else {
        Namespace::Value
    }
}

fn access_of(reference: &AnyJsIdentifierReference, is_write: bool, is_bind_target: bool) -> Access {
    if reference.is_only_type() {
        Access::Type
    } else if is_bind_target {
        Access::Mutate
    } else if is_write
        || matches!(
            reference,
            AnyJsIdentifierReference::JsIdentifierAssignment(_)
        )
    {
        if is_compound_assignment(reference) {
            Access::Mutate
        } else {
            Access::Write
        }
    } else {
        Access::Read
    }
}

/// Returns whether the assignment target `reference` is read and written,
/// as in `x += 1` or `x++`, rather than only written, as in `x = 1`.
fn is_compound_assignment(reference: &AnyJsIdentifierReference) -> bool {
    let parent = reference.syntax().ancestors().skip(1).find(|node| {
        !matches!(
            node.kind(),
            JsSyntaxKind::JS_PARENTHESIZED_ASSIGNMENT
                | JsSyntaxKind::TS_AS_ASSIGNMENT
                | JsSyntaxKind::TS_SATISFIES_ASSIGNMENT
                | JsSyntaxKind::TS_NON_NULL_ASSERTION_ASSIGNMENT
                | JsSyntaxKind::TS_TYPE_ASSERTION_ASSIGNMENT
        )
    });
    match parent.and_then(AnyJsExpression::cast) {
        Some(AnyJsExpression::JsAssignmentExpression(assignment)) => assignment
            .operator()
            .is_ok_and(|operator| operator != JsAssignmentOperator::Assign),
        Some(
            AnyJsExpression::JsPreUpdateExpression(_) | AnyJsExpression::JsPostUpdateExpression(_),
        ) => true,
        _ => false,
    }
}

fn is_type_only_binding(binding: &Binding) -> bool {
    let syntax = binding.syntax();
    if TsIdentifierBinding::can_cast(syntax.kind()) {
        return syntax.parent().is_some_and(|parent| {
            matches!(
                parent.kind(),
                JsSyntaxKind::TS_TYPE_ALIAS_DECLARATION | JsSyntaxKind::TS_INTERFACE_DECLARATION
            )
        });
    }
    syntax.ancestors().skip(1).any(|ancestor| {
        if TsImportEqualsDeclaration::cast_ref(&ancestor)
            .is_some_and(|declaration| declaration.type_token().is_some())
        {
            return true;
        }
        match ancestor.kind() {
            JsSyntaxKind::JS_NAMED_IMPORT_SPECIFIER
            | JsSyntaxKind::JS_SHORTHAND_NAMED_IMPORT_SPECIFIER
            | JsSyntaxKind::JS_IMPORT_DEFAULT_CLAUSE
            | JsSyntaxKind::JS_IMPORT_NAMED_CLAUSE
            | JsSyntaxKind::JS_IMPORT_NAMESPACE_CLAUSE => ancestor
                .children_with_tokens()
                .filter_map(|element| element.into_token())
                .any(|token| token.kind() == JsSyntaxKind::TYPE_KW),
            _ => false,
        }
    })
}

/// Adds the external write that a parent component makes to an exported
/// `let` through a prop, outside runes mode.
pub(crate) fn add_prop_write(builder: &mut ModelBuilder, symbol: SymbolId) {
    let data = &builder.data.symbols[symbol];
    let reference = ReferenceData {
        range: TextRange::empty(data.range.start()),
        name: data.name.clone(),
        snippet: data.snippet,
        site: RefSite::Implicit,
        namespace: Namespace::Value,
        scope: Some(data.scope),
        base: RefBase::Bare,
        access: Access::Write,
        resolution: Resolution::Symbol(symbol),
    };
    builder.add_reference(reference);
}
