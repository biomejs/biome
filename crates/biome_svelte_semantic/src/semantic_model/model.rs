//! The tables of the Svelte semantic model and the handles that read them.
//!
//! Stored and analyzer-facing ranges use host-document coordinates. Snippet
//! offsets retain the guest origin needed by integrations that operate on an
//! embedded syntax tree.

use biome_languages::JsFileSource;
use biome_rowan::{Text, TextRange, TextSize, TokenText};
use biome_semantic::{Id, Table};
use enumflags2::{BitFlags, bitflags};
use rustc_hash::{FxHashMap, FxHashSet};
use std::sync::Arc;

type ModelTable<Kind, Row> = Table<SvelteSemanticModel, Kind, Row>;

/// Identifies a top-level `<script>` element.
pub type ScriptId = Id<SvelteSemanticModel, Script>;
/// Identifies an embedded JavaScript or TypeScript snippet.
pub type SnippetId = Id<SvelteSemanticModel, Snippet>;
/// Identifies a scope.
pub type ScopeId = Id<SvelteSemanticModel, Scope>;
/// Identifies a declaration.
pub type SymbolId = Id<SvelteSemanticModel, Symbol>;
/// Identifies a use of a name.
pub type ReferenceId = Id<SvelteSemanticModel, Reference>;

/// How the Svelte compiler treats a component.
///
/// The mode follows the markers the compiler reads in
/// `packages/svelte/src/compiler/phases/2-analyze/index.js` of `svelte@5.59.1`.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ComponentMode {
    /// `<svelte:options runes>`, a reference to a rune, or a top-level `await`.
    Runes,
    /// `<svelte:options runes={false}>`, a top-level `$:` statement,
    /// `export let`, `$$props`, or `$$restProps`, and no runes marker.
    Legacy,
    /// Neither kind of marker. Project configuration that the model cannot
    /// read decides the mode.
    #[default]
    Undetermined,
}

/// A group of names resolved under the same rules.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Namespace {
    /// Runtime values, including component tags.
    Value,
    /// TypeScript type positions.
    Type,
    /// TypeScript namespace qualifiers.
    Namespace,
}

impl Namespace {
    pub(crate) const COUNT: usize = 3;
    pub(crate) const ALL: [Self; Self::COUNT] = [Self::Value, Self::Type, Self::Namespace];

    pub(crate) fn index(self) -> usize {
        self as usize
    }
}

/// A reason declarations in a namespace may be incomplete.
#[bitflags]
#[repr(u8)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OpenReason {
    /// A parse error prevents complete declaration collection.
    ParseError = 1 << 0,
    /// The component is in legacy mode, where `$:` statements declare names
    /// implicitly and `export let` declares props.
    LegacyMode = 1 << 1,
    /// Declarations come from syntax that the host keeps as unparsed text,
    /// such as a destructuring pattern after `{:then}`.
    Unparsed = 1 << 2,
}

/// The reasons declarations in a namespace may be incomplete.
pub type OpenReasons = BitFlags<OpenReason>;

/// The kind of a top-level `<script>` element.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ScriptKind {
    /// The instance script, which runs once per component instance.
    Instance,
    /// `<script module>` or `<script context="module">`, which runs once when
    /// the component's module is evaluated.
    Module,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct ScriptData {
    pub(crate) kind: ScriptKind,
    pub(crate) range: TextRange,
    pub(crate) scope: ScopeId,
    pub(crate) snippet: Option<SnippetId>,
}

/// Where an embedded snippet sits in the host document.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SnippetHost {
    /// The content of the given script.
    Script(ScriptId),
    /// The `generics` attribute of the given script.
    Generics(ScriptId),
    /// An expression in the template.
    Expression,
    /// The value of a `bind:` directive, whose root name the binding reads
    /// and writes.
    BindTarget,
    /// The binding clause of an each block.
    EachBinding,
    /// The name and parameters of a `{#snippet}` block.
    SnippetSignature,
    /// A `{@const}` tag or a `{let}` or `{const}` declaration tag.
    Declaration,
    /// The model could not place the snippet in the component.
    Unknown,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct SnippetData {
    pub(crate) range: TextRange,
    pub(crate) offset: TextSize,
    pub(crate) source: JsFileSource,
    pub(crate) host: SnippetHost,
    pub(crate) scope: Option<ScopeId>,
}

/// What a scope belongs to.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ScopeKind {
    /// The module script, together with the top-level snippets of the
    /// template, which the module script can also reach.
    Module,
    /// The instance script.
    Instance,
    /// The top level of the template.
    Template,
    /// The children of an element.
    Element,
    /// A branch of an `{#if}`, `{#await}`, or `{#key}` block, or the
    /// `{:else}` branch of an each block.
    Branch,
    /// The body of an each block, where its context and index are visible.
    Each,
    /// The body of a `{#snippet}` block, where its parameters are visible.
    Snippet,
    /// A template expression that failed to parse, isolated from its
    /// siblings.
    Expression,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct ScopeData {
    pub(crate) kind: ScopeKind,
    pub(crate) parent: Option<ScopeId>,
    pub(crate) symbols: Vec<SymbolId>,
    /// The symbols of `symbols` grouped by semantic name, in the same order.
    pub(crate) by_name: FxHashMap<Box<str>, Vec<SymbolId>>,
    pub(crate) open: [OpenReasons; Namespace::COUNT],
}

/// What kind of declaration a symbol is.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SymbolKind {
    /// A declaration introduced by an import.
    Import,
    /// A declaration in a script.
    Local,
    /// A type parameter of a script's `generics` attribute.
    Generic,
    /// The name of a `{#snippet}` block.
    Snippet,
    /// A parameter of a `{#snippet}` block.
    SnippetParameter,
    /// A name in the context of an each block.
    EachContext,
    /// The index of an each block.
    EachIndex,
    /// The value of a resolved promise, after `then`.
    AwaitValue,
    /// The error of a rejected promise, after `catch`.
    AwaitError,
    /// A name declared by `{@const}` or by a `{let}` or `{const}` tag.
    Tag,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct SymbolData {
    pub(crate) name: TokenText,
    pub(crate) semantic_name: Text,
    pub(crate) range: TextRange,
    pub(crate) declaration: TextRange,
    pub(crate) snippet: Option<SnippetId>,
    pub(crate) scope: ScopeId,
    pub(crate) kind: SymbolKind,
    pub(crate) declares_value: bool,
    pub(crate) declares_type: bool,
    pub(crate) declares_namespace: bool,
}

impl SymbolData {
    pub(crate) fn declares_in(&self, namespace: Namespace) -> bool {
        match namespace {
            Namespace::Value => self.declares_value,
            Namespace::Type => self.declares_type,
            Namespace::Namespace => self.declares_namespace,
        }
    }
}

/// Where a reference is written.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RefSite {
    /// A JavaScript or TypeScript identifier.
    Identifier,
    /// A component tag name, such as `Button` in `<Button>` or `ui` in
    /// `<ui.Button>`.
    TagName,
    /// The name of a directive, such as `fade` in `transition:fade`, or the
    /// implicit value of a directive without one, such as `value` in
    /// `bind:value`.
    Directive,
    /// A name in a pattern that the host keeps as text, such as a default
    /// value in `{:then { data = fallback }}`.
    Pattern,
    /// A use that Svelte makes without a source reference.
    Implicit,
}

/// What a reference is reached through.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RefBase {
    /// The reference uses a name directly.
    Bare,
    /// The reference is a `$name` store subscription of the binding `name`.
    Store,
}

/// What a reference does with a value.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Access {
    /// Reads a value.
    Read,
    /// Assigns a value.
    Write,
    /// Reads and assigns a value, as in `x += 1`, `x++`, or `bind:value={x}`.
    Mutate,
    /// Calls a value.
    Call,
    /// Uses a name in a type position.
    Type,
}

/// What a reference resolves to.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Resolution {
    /// The reference resolves to a declaration in this model.
    Symbol(SymbolId),
    /// The reference resolves to a global name or to a name that Svelte
    /// provides, such as a rune.
    Global,
    /// No matching declaration or global is available.
    Unresolved,
    /// Open declarations prevent a definitive resolution.
    Unknowable,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct ReferenceData {
    pub(crate) range: TextRange,
    pub(crate) name: TokenText,
    pub(crate) snippet: Option<SnippetId>,
    pub(crate) site: RefSite,
    pub(crate) namespace: Namespace,
    pub(crate) scope: Option<ScopeId>,
    pub(crate) base: RefBase,
    pub(crate) access: Access,
    pub(crate) resolution: Resolution,
}

#[derive(Debug, Default, Eq, PartialEq)]
pub(crate) struct SemanticModelData {
    pub(crate) mode: ComponentMode,
    pub(crate) scripts: ModelTable<Script, ScriptData>,
    pub(crate) snippets: ModelTable<Snippet, SnippetData>,
    pub(crate) scopes: ModelTable<Scope, ScopeData>,
    pub(crate) symbols: ModelTable<Symbol, SymbolData>,
    pub(crate) references: ModelTable<Reference, ReferenceData>,
    pub(crate) uses: ModelTable<Symbol, Vec<ReferenceId>>,
    /// The snippet whose tree starts at each host-document offset.
    pub(crate) snippet_by_offset: FxHashMap<TextSize, SnippetId>,
    /// The symbol whose name occupies each host-document range.
    pub(crate) symbol_by_range: FxHashMap<TextRange, SymbolId>,
    /// The names, and the store names of `$name` subscriptions, that have an
    /// unknowable reference.
    pub(crate) unknowable_names: FxHashSet<Box<str>>,
}

/// The semantic model of one Svelte component.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SvelteSemanticModel {
    pub(crate) data: Arc<SemanticModelData>,
}

impl Default for SvelteSemanticModel {
    fn default() -> Self {
        Self::new(SemanticModelData::default())
    }
}

macro_rules! define_handle {
    ($(#[$meta:meta])* $name:ident, $id:ident, $table:ident, $row:ident) => {
        $(#[$meta])*
        #[derive(Clone)]
        pub struct $name {
            pub(crate) data: Arc<SemanticModelData>,
            pub(crate) id: $id,
        }

        impl $name {
            /// Returns the identifier of this value within its semantic model.
            pub fn id(&self) -> $id {
                self.id
            }

            fn row(&self) -> &$row {
                &self.data.$table[self.id]
            }
        }

        impl PartialEq for $name {
            fn eq(&self, other: &Self) -> bool {
                self.id == other.id && Arc::ptr_eq(&self.data, &other.data)
            }
        }

        impl Eq for $name {}

        impl std::fmt::Debug for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.debug_tuple(stringify!($name))
                    .field(&self.id.index())
                    .finish()
            }
        }
    };
}

define_handle!(
    /// A top-level `<script>` element.
    Script,
    ScriptId,
    scripts,
    ScriptData
);
define_handle!(
    /// An embedded JavaScript or TypeScript snippet.
    Snippet,
    SnippetId,
    snippets,
    SnippetData
);
define_handle!(
    /// A scope.
    Scope,
    ScopeId,
    scopes,
    ScopeData
);
define_handle!(
    /// A declaration.
    Symbol,
    SymbolId,
    symbols,
    SymbolData
);
define_handle!(
    /// A use of a name.
    Reference,
    ReferenceId,
    references,
    ReferenceData
);

impl SvelteSemanticModel {
    pub(crate) fn new(data: SemanticModelData) -> Self {
        Self {
            data: Arc::new(data),
        }
    }

    /// Returns how the Svelte compiler treats the component.
    pub fn mode(&self) -> ComponentMode {
        self.data.mode
    }

    /// Returns the top-level scripts in source order.
    pub fn scripts(&self) -> impl Iterator<Item = Script> + '_ {
        self.data.scripts.ids().map(|id| Script {
            data: self.data.clone(),
            id,
        })
    }

    /// Returns the embedded JavaScript and TypeScript snippets in source order.
    pub fn snippets(&self) -> impl Iterator<Item = Snippet> + '_ {
        self.data.snippets.ids().map(|id| Snippet {
            data: self.data.clone(),
            id,
        })
    }

    /// Returns the snippet whose guest-coordinate origin is `offset` in the host document.
    pub fn snippet_at_offset(&self, offset: TextSize) -> Option<Snippet> {
        let id = *self.data.snippet_by_offset.get(&offset)?;
        Some(Snippet {
            data: self.data.clone(),
            id,
        })
    }

    /// Returns all scopes in the model.
    pub fn scopes(&self) -> impl Iterator<Item = Scope> + '_ {
        self.data.scopes.ids().map(|id| Scope {
            data: self.data.clone(),
            id,
        })
    }

    /// Returns all name references in source order.
    pub fn references(&self) -> impl Iterator<Item = Reference> + '_ {
        self.data.references.ids().map(|id| Reference {
            data: self.data.clone(),
            id,
        })
    }

    /// Returns the reference whose name occupies exactly `range`.
    pub fn reference_at(&self, range: TextRange) -> Option<Reference> {
        let index = self
            .data
            .references
            .binary_search_by(|reference| {
                reference
                    .range
                    .start()
                    .cmp(&range.start())
                    .then_with(|| reference.range.end().cmp(&range.end()))
            })
            .ok()?;
        Some(Reference {
            data: self.data.clone(),
            id: self.data.references.id(index),
        })
    }

    /// Returns the declaration whose name occupies exactly `range`.
    pub fn symbol_at(&self, range: TextRange) -> Option<Symbol> {
        let id = *self.data.symbol_by_range.get(&range)?;
        Some(Symbol {
            data: self.data.clone(),
            id,
        })
    }

    /// Returns the declaration with the given id.
    ///
    /// # Panics
    ///
    /// Panics if `id` was not obtained from this model.
    pub fn symbol(&self, id: SymbolId) -> Symbol {
        Symbol {
            data: self.data.clone(),
            id,
        }
    }

    /// Returns whether a reference spelled `name`, or a store subscription
    /// `$name`, has an unknowable resolution.
    ///
    /// Such a reference may refer to any declaration of that name, so the
    /// model cannot enumerate the uses of one.
    pub fn has_unknowable_reference_to(&self, name: &str) -> bool {
        self.data.unknowable_names.contains(name)
    }
}

impl Script {
    /// Returns whether this is the instance or the module script.
    pub fn kind(&self) -> ScriptKind {
        self.row().kind
    }

    /// Returns the range of the `<script>` element in host-document coordinates.
    pub fn host_range(&self) -> TextRange {
        self.row().range
    }

    /// Returns the scope of the script's top-level declarations.
    pub fn scope(&self) -> Scope {
        Scope {
            data: self.data.clone(),
            id: self.row().scope,
        }
    }

    /// Returns the snippet holding the script content, if any.
    pub fn snippet(&self) -> Option<Snippet> {
        self.row().snippet.map(|id| Snippet {
            data: self.data.clone(),
            id,
        })
    }
}

impl Snippet {
    /// Returns the snippet content range in host-document coordinates.
    pub fn host_range(&self) -> TextRange {
        self.row().range
    }

    pub(crate) fn content_offset(&self) -> TextSize {
        self.row().offset
    }

    /// Returns the language and embedding mode used to parse the snippet.
    pub fn source(&self) -> JsFileSource {
        self.row().source
    }

    /// Returns where the snippet appears in the component.
    pub fn host(&self) -> SnippetHost {
        self.row().host
    }

    /// Returns the scope the snippet resolves free names against.
    pub fn scope(&self) -> Option<Scope> {
        self.row().scope.map(|id| Scope {
            data: self.data.clone(),
            id,
        })
    }
}

impl Scope {
    /// Returns what this scope belongs to.
    pub fn kind(&self) -> ScopeKind {
        self.row().kind
    }

    /// Returns the enclosing scope, if any.
    pub fn parent(&self) -> Option<Self> {
        self.row().parent.map(|id| Self {
            data: self.data.clone(),
            id,
        })
    }

    /// Returns declarations introduced directly in this scope.
    pub fn symbols(&self) -> impl Iterator<Item = Symbol> + '_ {
        self.row().symbols.iter().map(|id| Symbol {
            data: self.data.clone(),
            id: *id,
        })
    }

    /// Returns this scope followed by each enclosing scope.
    pub fn ancestors(&self) -> impl Iterator<Item = Self> {
        std::iter::successors(Some(self.clone()), Self::parent)
    }

    /// Finds the nearest declaration with the decoded semantic name in the
    /// namespace.
    pub fn lookup(&self, namespace: Namespace, name: &str) -> Option<Symbol> {
        self.ancestors().find_map(|scope| {
            let id = scope
                .row()
                .by_name
                .get(name)?
                .iter()
                .copied()
                .find(|id| self.data.symbols[*id].declares_in(namespace))?;
            Some(Symbol {
                data: self.data.clone(),
                id,
            })
        })
    }

    /// Returns why declarations in the namespace may be incomplete.
    pub fn open_reasons(&self, namespace: Namespace) -> OpenReasons {
        self.row().open[namespace.index()]
    }

    /// Returns whether this scope or an ancestor has an incomplete declaration set.
    pub fn is_open(&self, namespace: Namespace) -> bool {
        self.ancestors()
            .any(|scope| !scope.open_reasons(namespace).is_empty())
    }
}

impl Symbol {
    /// Returns the source spelling of the declared name.
    pub fn name(&self) -> &str {
        self.row().name.text()
    }

    /// Returns the name after JavaScript identifier escape decoding.
    pub fn semantic_name(&self) -> &str {
        self.row().semantic_name.text()
    }

    /// Returns the name range in host-document coordinates.
    pub fn host_range(&self) -> TextRange {
        self.row().range
    }

    /// Returns the full declaration range in host-document coordinates.
    pub fn host_declaration_range(&self) -> TextRange {
        self.row().declaration
    }

    /// Returns the embedded snippet containing the declaration, if any.
    pub fn snippet(&self) -> Option<Snippet> {
        self.row().snippet.map(|id| Snippet {
            data: self.data.clone(),
            id,
        })
    }

    /// Returns the scope that introduces the declaration.
    pub fn scope(&self) -> Scope {
        Scope {
            data: self.data.clone(),
            id: self.row().scope,
        }
    }

    /// Returns the kind of declaration.
    pub fn kind(&self) -> SymbolKind {
        self.row().kind
    }

    /// Returns whether the declaration introduces a runtime value.
    pub fn declares_value(&self) -> bool {
        self.row().declares_value
    }

    /// Returns whether the declaration introduces a TypeScript type.
    pub fn declares_type(&self) -> bool {
        self.row().declares_type
    }

    /// Returns whether the declaration introduces a TypeScript namespace.
    pub fn declares_namespace(&self) -> bool {
        self.row().declares_namespace
    }

    /// Returns whether the declaration introduces a type but no runtime value.
    pub fn is_type_only(&self) -> bool {
        self.row().declares_type && !self.row().declares_value
    }

    /// Returns references that resolve to this declaration, in source order.
    pub fn uses(&self) -> impl Iterator<Item = Reference> + '_ {
        self.data.uses[self.id].iter().map(|id| Reference {
            data: self.data.clone(),
            id: *id,
        })
    }
}

impl Reference {
    /// Returns the referenced name as written.
    pub fn name(&self) -> &str {
        self.row().name.text()
    }

    /// Returns the reference range in host-document coordinates.
    pub fn host_range(&self) -> TextRange {
        self.row().range
    }

    /// Returns the embedded snippet containing the reference, if any.
    pub fn snippet(&self) -> Option<Snippet> {
        self.row().snippet.map(|id| Snippet {
            data: self.data.clone(),
            id,
        })
    }

    /// Returns the source construct containing the reference.
    pub fn site(&self) -> RefSite {
        self.row().site
    }

    /// Returns whether this reference comes from outside `snippet`: from
    /// another snippet, from the markup, or from Svelte itself.
    pub fn is_outside(&self, snippet: &Snippet) -> bool {
        self.site() == RefSite::Implicit || self.snippet().as_ref() != Some(snippet)
    }

    /// Returns the namespace used to resolve the reference.
    pub fn namespace(&self) -> Namespace {
        self.row().namespace
    }

    /// Returns the Svelte scope used to resolve the reference.
    ///
    /// References resolved entirely by the guest JavaScript model have no
    /// Svelte scope.
    pub fn scope(&self) -> Option<Scope> {
        self.row().scope.map(|id| Scope {
            data: self.data.clone(),
            id,
        })
    }

    /// Returns how the referenced name is reached.
    pub fn base(&self) -> RefBase {
        self.row().base
    }

    /// Returns how the reference uses its value.
    pub fn access(&self) -> Access {
        self.row().access
    }

    /// Returns the result of resolving the reference.
    pub fn resolution(&self) -> Resolution {
        self.row().resolution
    }
}
