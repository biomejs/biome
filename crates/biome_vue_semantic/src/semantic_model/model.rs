//! The tables of the Vue semantic model and the handles that read them.
//!
//! The model is a set of flat tables. Rows hold text ranges and token text,
//! never syntax nodes, so a model can be compared, cached and shared between
//! the analyzers of different languages. Rows refer to each other with small
//! integer ids.
//!
//! A row that stands for a syntax node also holds its id: a [`JsNodeId`] for
//! a JavaScript node, an [`HtmlNodeId`] for a node of the host document. The
//! id names a pointer to the node, which only the analyzer of the tree holding
//! the node can resolve. See [`AnalyzedVueModel`](super::nodes::AnalyzedVueModel).
//!
//! Every row belongs to one syntax tree: the host document, or one embedded
//! JavaScript snippet. A handle's `range()` is expressed in the coordinates of
//! the tree the row belongs to, which is what a lint rule analyzing that tree
//! needs for a diagnostic. `host_range()` is expressed in the coordinates of
//! the host document and is comparable across trees.

use super::nodes::{HtmlNodeId, JsNodeId};
use biome_html_syntax::HtmlLanguage;
use biome_js_syntax::JsLanguage;
use biome_rowan::{SyntaxNodePtr, TextRange, TextSize, TokenText};
use biome_semantic::{Id, Table};
use enumflags2::{BitFlags, bitflags};
use std::borrow::Cow;
use std::ops::Range;
use std::sync::Arc;

type ModelTable<Kind, Row> = Table<VueSemanticModel, Kind, Row>;

/// Identifies a top-level block of a single-file component.
pub type BlockId = Id<VueSemanticModel, Block>;
/// Identifies an element of the host document.
pub type ElementId = Id<VueSemanticModel, Element>;
/// Identifies an attribute or directive of an element.
pub type AttrId = Id<VueSemanticModel, Attr>;
/// Identifies a chain of `v-if`, `v-else-if` and `v-else` siblings.
pub type ChainId = Id<VueSemanticModel, Chain>;
/// Identifies an embedded JavaScript snippet.
pub type SnippetId = Id<VueSemanticModel, Snippet>;
/// Identifies a scope.
pub type ScopeId = Id<VueSemanticModel, Scope>;
/// Identifies a declaration.
pub type SymbolId = Id<VueSemanticModel, Symbol>;
/// Identifies a use of a name.
pub type ReferenceId = Id<VueSemanticModel, Reference>;
/// Identifies a component.
pub type ComponentId = Id<VueSemanticModel, Component>;

/// An answer that the source may not allow the model to give.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Tri {
    Yes,
    No,
    /// The source does not say, or says it in a form the model cannot read.
    #[default]
    Unknown,
}

impl From<bool> for Tri {
    fn from(value: bool) -> Self {
        if value { Self::Yes } else { Self::No }
    }
}

/// The groups of names a component declares. A name is looked up in exactly
/// one of them.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Namespace {
    /// Variables: script bindings, template variables, and the state a
    /// component instance exposes (props, data, computed, methods).
    Binding,
    /// Events the component can emit.
    Emit,
    /// Slots the component renders.
    Slot,
    /// Components registered for use as tags.
    Component,
    /// Custom directives registered for use as `v-name`.
    Directive,
    /// Names given to elements with a static `ref="name"`.
    TemplateRef,
    /// Declarations nothing refers to by name: watchers, lifecycle hooks.
    Option,
}

impl Namespace {
    pub(crate) const COUNT: usize = 7;

    pub(crate) fn index(self) -> usize {
        self as usize
    }
}

/// A reason a component's declarations in a namespace may be incomplete.
#[bitflags]
#[repr(u8)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OpenReason {
    /// The declarations contain a spread element.
    Spread = 1 << 0,
    /// The component uses `extends` or `mixins`.
    Extends = 1 << 1,
    /// A type argument refers to a type the model cannot read.
    UnresolvedType = 1 << 2,
    /// An option's value is not written as a literal.
    NonLiteral = 1 << 3,
    /// A `<script src>` block moves declarations to another file.
    ExternalSrc = 1 << 4,
}

/// Why a component's declarations in a namespace may be incomplete.
pub type OpenReasons = BitFlags<OpenReason>;

/// An option of the default export of the plain `<script>` block that the
/// `<script setup>` block of the same file can also declare with a compiler
/// macro.
#[bitflags]
#[repr(u8)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MacroOption {
    /// The `props` option, which `defineProps()` also declares.
    Props = 1 << 0,
    /// The `emits` option, which `defineEmits()` also declares.
    Emits = 1 << 1,
}

/// The options of the default export of the plain `<script>` block that the
/// `<script setup>` block of the same file can also declare with a macro.
pub type MacroOptions = BitFlags<MacroOption>;

/// The kind of a top-level block.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BlockKind {
    Template,
    Script,
    Style,
    /// Any other top-level element, such as `<i18n>`.
    Custom,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct BlockData {
    pub(crate) kind: BlockKind,
    pub(crate) element: ElementId,
    pub(crate) content: TextRange,
    pub(crate) lang: Option<TokenText>,
    pub(crate) setup: bool,
    pub(crate) scoped: bool,
    pub(crate) module: bool,
    pub(crate) has_src: bool,
    pub(crate) is_empty: bool,
    pub(crate) snippet: Option<SnippetId>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct ElementData {
    pub(crate) range: TextRange,
    pub(crate) start_tag: TextRange,
    pub(crate) parent: Option<ElementId>,
    pub(crate) tag: TokenText,
    pub(crate) is_component: bool,
    pub(crate) tag_ref: Option<ReferenceId>,
    pub(crate) attrs: Range<u32>,
    pub(crate) classes: Range<u32>,
    pub(crate) scope: ScopeId,
    pub(crate) chain: Option<(ChainId, u8)>,
    pub(crate) self_closing: bool,
    pub(crate) class_open: bool,
    pub(crate) node: HtmlNodeId,
}

/// The built-in directives, and `Custom` for everything else.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DirectiveKind {
    If,
    ElseIf,
    Else,
    For,
    Show,
    Bind,
    On,
    Model,
    Slot,
    Html,
    Text,
    Memo,
    Once,
    Pre,
    Cloak,
    Is,
    Custom,
}

impl DirectiveKind {
    pub(crate) fn from_name(name: &str) -> Self {
        match name {
            "v-if" => Self::If,
            "v-else-if" => Self::ElseIf,
            "v-else" => Self::Else,
            "v-for" => Self::For,
            "v-show" => Self::Show,
            "v-bind" => Self::Bind,
            "v-on" => Self::On,
            "v-model" => Self::Model,
            "v-slot" => Self::Slot,
            "v-html" => Self::Html,
            "v-text" => Self::Text,
            "v-memo" => Self::Memo,
            "v-once" => Self::Once,
            "v-pre" => Self::Pre,
            "v-cloak" => Self::Cloak,
            "v-is" => Self::Is,
            _ => Self::Custom,
        }
    }
}

/// The argument of a directive: the `href` of `v-bind:href`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum DirectiveArg {
    None,
    Static(TokenText),
    /// A dynamic argument, `:[name]`. The text is the expression between the
    /// brackets, which the model does not parse.
    Dynamic(TokenText),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum AttrName {
    Plain(TokenText),
    Directive {
        kind: DirectiveKind,
        /// The directive name in its long form, such as `v-bind`.
        name: TokenText,
        arg: DirectiveArg,
        modifiers: Box<[TokenText]>,
        shorthand: bool,
        name_ref: Option<ReferenceId>,
    },
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum AttrValueData {
    Absent,
    Static(TokenText),
    Expr(SnippetId),
    /// A directive value the host parser reads itself (`v-for`), or one that
    /// no snippet was found for.
    Unparsed,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct AttrData {
    pub(crate) element: ElementId,
    pub(crate) range: TextRange,
    pub(crate) name: AttrName,
    pub(crate) value: AttrValueData,
    pub(crate) value_range: Option<TextRange>,
    pub(crate) node: HtmlNodeId,
}

/// The role of an element in a conditional chain.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BranchKind {
    If,
    ElseIf,
    Else,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct BranchData {
    pub(crate) element: ElementId,
    pub(crate) kind: BranchKind,
    pub(crate) condition: Option<SnippetId>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct ChainData {
    pub(crate) parent: Option<ElementId>,
    pub(crate) branches: Box<[BranchData]>,
}

/// Whether a class is always applied or depends on a condition.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Certainty {
    Always,
    Conditional,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct ClassEntryData {
    pub(crate) name: Box<str>,
    pub(crate) range: TextRange,
    pub(crate) certainty: Certainty,
    pub(crate) from_expr: bool,
}

/// Where an embedded JavaScript snippet sits in the host document.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SnippetHost {
    /// The content of a `<script>` block.
    Script(BlockId),
    /// A `{{ }}` interpolation, child of the given element.
    Interpolation(Option<ElementId>),
    /// The value of a directive.
    DirectiveValue(AttrId),
    /// The iterable of a `v-for`.
    VForIterable(AttrId),
    /// The default value of a variable of a `v-for`, such as `fallback` in
    /// `{ item = fallback } in items`.
    VForDefault(AttrId),
    /// A `v-bind()` inside a `<style>` block.
    StyleVBind(BlockId),
    /// A snippet the model could not place.
    Unknown,
}

/// The shape of the outermost expression of a snippet.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum RootShape {
    Identifier,
    MemberChain,
    Call,
    /// A string literal, or a template literal without substitutions. The
    /// text is written as in the source, between the quotes, with its escapes
    /// kept: `'it\'s'` holds `it\'s`. See [`Snippet::string_value`] for the
    /// value with the escapes resolved.
    String(Box<str>),
    Bool(bool),
    Null,
    Number,
    Object,
    Array,
    Function {
        params: u8,
    },
    /// More than one statement, or a statement that is not an expression.
    Statements,
    /// An assignment, such as `target = value` or `target += $event`.
    /// `target` is the fingerprint of the assigned expression. `from_event`
    /// is `true` when the assignment stores the event payload unchanged:
    /// `target = $event`, or `param => target = param`.
    Assignment {
        target: u64,
        from_event: bool,
    },
    /// `!operand`, where the operand is not itself a `!` expression.
    /// `operator` is the range of `!` in the host document.
    Not {
        operator: TextRange,
    },
    /// `!!operand`, which converts the operand to a boolean.
    DoubleNot,
    /// `a != b` or `a !== b`. `operator` is the range of `!=` or `!==` in the
    /// host document.
    NotEqual {
        operator: TextRange,
    },
    Binary,
    Logical,
    Conditional,
    /// The parameters of a slot, as in `v-slot="{ item }"`.
    SlotParams,
    /// A script block.
    Module,
    Other,
    /// The snippet is empty or failed to parse.
    Invalid,
}

/// Whether the outermost expression of a snippet can be assigned to, as the
/// value of `v-model` must be.
///
/// Parentheses and TypeScript wrappers such as `name as string` and `name!`
/// are looked through.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Assignability {
    /// A variable or a property: `name`, `user.name`, `list[0]`.
    Assignable,
    /// A property read through `?.`: `user?.name`, `user?.address.city`.
    OptionalChain,
    /// A property of a value that may be `null` or `undefined`:
    /// `(user?.address).city`, `(null).name`.
    MaybeNullObject,
    /// Anything else, such as a call, an operator or a literal. Also a
    /// snippet that is empty, failed to parse, or holds statements.
    NotAssignable,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct SnippetData {
    /// The content range in the host document.
    pub(crate) range: TextRange,
    /// The host offset of position zero of the snippet's tree.
    pub(crate) offset: TextSize,
    pub(crate) host: SnippetHost,
    pub(crate) root: RootShape,
    pub(crate) assignability: Assignability,
    pub(crate) fingerprint: u64,
    pub(crate) operands: Range<u32>,
    pub(crate) has_comments: bool,
    /// Where the bare names of a template expression are looked up. `None`
    /// for a script block.
    pub(crate) name_scope: Option<NameScope>,
}

/// Where the bare names of a template expression are looked up.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct NameScope {
    /// The innermost scope the expression sees.
    pub(crate) scope: ScopeId,
    /// The scope whose slot parameters the expression cannot see: the scope
    /// of the element whose directive the expression is.
    pub(crate) hidden_slot_params: Option<ScopeId>,
}

/// One operand of a logical condition. `a || (b && c)` has three operands in
/// two groups: `a` in group 0, `b` and `c` in group 1.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Operand {
    pub(crate) range: TextRange,
    pub(crate) fingerprint: u64,
    pub(crate) or_group: u16,
}

impl Operand {
    /// The range of the operand in the host document.
    pub fn host_range(&self) -> TextRange {
        self.range
    }

    /// A hash of the operand's tokens, ignoring whitespace and comments.
    pub fn fingerprint(&self) -> u64 {
        self.fingerprint
    }

    /// The index of the `||` alternative this operand belongs to.
    pub fn or_group(&self) -> u16 {
        self.or_group
    }
}

/// What a scope belongs to.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ScopeKind {
    /// Variables an element introduces with `v-for` or `v-slot`.
    Element(ElementId),
    /// The top-level bindings of a script block.
    Module(Option<BlockId>),
    /// What a component instance exposes: props, data, computed, methods.
    Instance(ComponentId),
    /// Names Vue provides in every template, such as `$emit`.
    Builtins,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct ScopeData {
    pub(crate) kind: ScopeKind,
    pub(crate) parent: Option<ScopeId>,
    pub(crate) symbols: Vec<SymbolId>,
}

/// What kind of declaration a symbol is.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum SymbolKind {
    /// A binding introduced by an `import`.
    Import,
    /// A top-level variable, function, class or type of a script block.
    Local,
    /// A variable introduced by `v-for`.
    VForAlias,
    /// A parameter introduced by `v-slot`.
    SlotParam,
    Prop,
    /// A two-way binding declared with `defineModel()`.
    Model,
    Data,
    /// Nuxt's `asyncData` option.
    AsyncData,
    Computed,
    Method,
    /// A member of the object returned by `setup()`.
    SetupReturn,
    Inject,
    Emit,
    Slot,
    ComponentRegistration,
    DirectiveRegistration,
    /// A static `ref="name"` in the template.
    TemplateRef,
    Watcher,
    LifecycleHook,
    /// A name Vue provides, such as `$emit`.
    Builtin,
}

/// What produced the value of a script binding.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Origin {
    #[default]
    None,
    DefineProps,
    DefineEmits,
    DefineModel,
    DefineSlots,
    UseSlots,
    UseAttrs,
    Ref,
    ShallowRef,
    UseTemplateRef,
    Computed,
    /// The first parameter of `setup()`.
    SetupProps,
    /// The second parameter of `setup()`.
    SetupContext,
    /// `emit` destructured from the second parameter of `setup()`.
    SetupEmit,
    /// A variable destructured from the props object.
    PropsDestructure,
}

/// One runtime type a prop accepts.
#[bitflags]
#[repr(u16)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PropType {
    Boolean = 1 << 0,
    String = 1 << 1,
    Number = 1 << 2,
    Array = 1 << 3,
    Object = 1 << 4,
    Function = 1 << 5,
    Symbol = 1 << 6,
    Date = 1 << 7,
    BigInt = 1 << 8,
    /// A type the model does not classify, or no type at all.
    Unknown = 1 << 9,
}

/// The set of runtime types a prop accepts.
pub type TypeSet = BitFlags<PropType>;

/// The syntax a prop was declared with.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PropForm {
    /// `props: ['name']`
    ArrayString,
    /// `props: { name: String }`
    Constructor,
    /// `props: { name: { type: String } }` or `defineModel({ type: String })`
    Options,
    /// `defineProps<{ name: string }>()` or `defineModel<string>()`
    TypeMember,
}

/// Where a prop's default value is written.
#[bitflags]
#[repr(u8)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DefaultSource {
    /// `{ type: Boolean, default: true }`
    Inline = 1 << 0,
    /// `withDefaults(defineProps<Props>(), { name: true })`
    WithDefaults = 1 << 1,
    /// `const { name = true } = defineProps<Props>()`
    Destructure = 1 << 2,
}

/// A set of places where a prop's default value can be written.
pub type DefaultSources = BitFlags<DefaultSource>;

/// A default value of a prop.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PropDefaultData {
    pub(crate) range: TextRange,
    /// The node of the value, or of the object member that holds it when the
    /// value is written as a method or a shorthand property.
    pub(crate) node: JsNodeId,
    pub(crate) source: DefaultSource,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct PropDetail {
    pub(crate) types: TypeSet,
    pub(crate) required: Tri,
    pub(crate) defaults: Box<[PropDefaultData]>,
    /// The places outside the prop's own declaration where the component
    /// lets a default value be written for it.
    pub(crate) external_default_sources: DefaultSources,
    /// Whether `defaults` lists every default value written for the prop.
    pub(crate) defaults_complete: bool,
    pub(crate) validator: Option<TextRange>,
    /// The expression written as the prop's runtime type, as in `String` or
    /// `{ type: String }`.
    pub(crate) runtime_type: Option<JsNodeRef>,
    pub(crate) form: PropForm,
}

/// The syntax an emit was declared with.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EmitForm {
    /// `emits: ['change']`
    ArrayString,
    /// `emits: { change: null }` or `emits: { change: (id) => true }`
    Object,
    /// `defineEmits<{ (e: 'change', id: number): void }>()`
    CallSignature,
    /// `defineEmits<(e: 'change', id: number) => void>()`
    FunctionType,
    /// `defineEmits<{ change: [id: number] }>()` or
    /// `defineEmits<{ change(id: number): void }>()`
    TypeMember,
}

/// What an expression evaluates to, as far as the model needs to tell whether
/// it is a function.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum ValueSource {
    /// A value that is never a function: a literal, an object, an array, or
    /// the result of an operator.
    NotFunction,
    /// A function or a class.
    Function,
    /// A member of the component instance: `this.name`.
    Member(TokenText),
    /// The result of calling a member of the component instance:
    /// `this.name()`.
    MemberCall(TokenText),
    Unknown,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum Detail {
    None,
    Prop(PropDetail),
    Data {
        /// What the member's value may be. More than one source for a value
        /// such as `a ? b : c`.
        value: Box<[ValueSource]>,
    },
    Emit {
        /// The number of payload arguments, when the declaration says.
        payload_params: Option<u8>,
        validator: Option<JsNodeRef>,
        form: EmitForm,
    },
    Method {
        params: u8,
        rest: bool,
        /// What the method's `return` statements return.
        returns: Box<[ValueSource]>,
    },
    Computed {
        getter: Option<JsNodeRef>,
        setter: Option<TextRange>,
        /// What the getter's `return` statements return. `None` when the
        /// getter is not a function the model can read.
        returns: Option<Box<[ValueSource]>>,
    },
    /// A data property whose value is an object literal.
    Object {
        /// Whether the object has members the model cannot name, such as a
        /// spread or a computed key.
        open: bool,
    },
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct SymbolData {
    pub(crate) name: TokenText,
    /// The range of the name.
    pub(crate) range: TextRange,
    /// The range of the whole declaration.
    pub(crate) declaration: TextRange,
    pub(crate) snippet: Option<SnippetId>,
    pub(crate) scope: ScopeId,
    pub(crate) namespace: Namespace,
    pub(crate) kind: SymbolKind,
    pub(crate) origin: Origin,
    pub(crate) parent: Option<SymbolId>,
    pub(crate) component: Option<ComponentId>,
    pub(crate) detail: Detail,
    pub(crate) type_only: bool,
    /// The node of the whole declaration, for a declaration written in
    /// JavaScript.
    pub(crate) node: Option<JsNodeId>,
    /// The node of the name, for a declaration made by a JavaScript binding.
    pub(crate) name_node: Option<JsNodeId>,
}

/// Where a reference is written.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RefSite {
    /// An identifier in a JavaScript tree.
    Identifier,
    /// The tag name of an element.
    TagName(ElementId),
    /// The value of an `is` attribute.
    IsValue(AttrId),
    /// The name of a custom directive.
    DirectiveName(AttrId),
    /// The name of a `<slot>` element.
    SlotName(ElementId),
    /// The first argument of an emit call.
    EventName,
    /// The name passed to `useTemplateRef()`, or the member read from `$refs`.
    TemplateRefKey,
    /// A name written as a string in a component option: a key of `watch`,
    /// a method named as a watcher, or an entry of `expose`.
    OptionName,
}

/// What a reference is reached through.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RefBase {
    /// A plain name: `title`.
    Bare,
    /// A member of the component instance: `this.title`.
    This,
    /// A member of another binding: `props.title`, `emit('change')`.
    Via(SymbolId),
    /// A member of a name Vue provides: `$props.title`, `$emit('change')`.
    Builtin,
}

/// What a reference does with the value.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Access {
    Read,
    /// Assigned to, incremented, or deleted.
    Write,
    /// A method that changes the value in place is called on it, or it is
    /// the target of `Object.assign()`.
    Mutate,
    Call,
    /// The value goes somewhere the model does not follow: it is passed as an
    /// argument, returned, spread, assigned to another variable, or its keys
    /// are enumerated with `for...in`.
    Escape,
}

/// What a reference refers to.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Resolution {
    Symbol(SymbolId),
    /// A JavaScript global the template may use, such as `Math`.
    Global,
    /// Nothing declares the name, and every place that could is readable.
    Unresolved,
    /// Nothing readable declares the name, but something unreadable might.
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
    pub(crate) path: Box<[TokenText]>,
    pub(crate) path_open: bool,
    pub(crate) access: Access,
    pub(crate) type_only: bool,
    pub(crate) call_args: Option<u8>,
    pub(crate) resolution: Resolution,
    /// The node `range` covers, for a reference written in JavaScript.
    pub(crate) node: Option<JsNodeId>,
}

/// The syntax a component was defined with.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ComponentKind {
    /// A `<script setup>` block.
    Setup,
    /// `export default { ... }` in a single-file component.
    OptionsObject,
    /// `defineComponent(...)`.
    DefineComponent,
    /// `createApp(...)`.
    CreateApp,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct ComponentData {
    pub(crate) kind: ComponentKind,
    pub(crate) definition: TextRange,
    pub(crate) node: JsNodeId,
    pub(crate) snippet: Option<SnippetId>,
    pub(crate) has_template: bool,
    pub(crate) instance: ScopeId,
    pub(crate) name: Option<(TokenText, TextRange)>,
    pub(crate) inherit_attrs: Tri,
    /// The `render` option.
    pub(crate) render: Option<JsNodeRef>,
    /// The `model` option, when its value is an object.
    pub(crate) model_option: Option<TextRange>,
    pub(crate) decl_open: [OpenReasons; Namespace::COUNT],
    pub(crate) uses_open: [bool; Namespace::COUNT],
    pub(crate) macro_options: MacroOptions,
    /// The function the `data` option is written as.
    pub(crate) data_function: Option<JsNodeRef>,
    /// The `setup()` function.
    pub(crate) setup_function: Option<JsNodeRef>,
    /// The object literal the definition is written as.
    pub(crate) options_object: Option<JsNodeRef>,
    /// The range of the `mixins` option.
    pub(crate) mixins: Option<TextRange>,
    /// The object the options are written in: the definition object, or the
    /// object passed to `defineOptions()`.
    pub(crate) options_literal: Option<JsNodeRef>,
    /// Whether the definition is written in place rather than reused from a
    /// value defined elsewhere.
    pub(crate) is_defined_in_place: bool,
    /// Whether the component is the default export of the plain `<script>`
    /// block of a single-file component.
    pub(crate) is_default_export: bool,
    /// For a `<script setup>` component, the component defined by the default
    /// export of the plain `<script>` block of the same file.
    pub(crate) merged: Option<ComponentId>,
    /// For the component defined by the default export of the plain
    /// `<script>` block, the `<script setup>` component it is merged into.
    pub(crate) merged_into: Option<ComponentId>,
    pub(crate) symbols: Vec<SymbolId>,
}

#[derive(Debug, Default, Eq, PartialEq)]
pub(crate) struct SemanticModelData {
    pub(crate) blocks: ModelTable<Block, BlockData>,
    pub(crate) elements: ModelTable<Element, ElementData>,
    pub(crate) attrs: ModelTable<Attr, AttrData>,
    pub(crate) chains: ModelTable<Chain, ChainData>,
    pub(crate) class_entries: Vec<ClassEntryData>,
    pub(crate) snippets: ModelTable<Snippet, SnippetData>,
    pub(crate) operands: Vec<Operand>,
    pub(crate) scopes: ModelTable<Scope, ScopeData>,
    pub(crate) symbols: ModelTable<Symbol, SymbolData>,
    pub(crate) references: ModelTable<Reference, ReferenceData>,
    /// For each symbol, the references that resolve to it.
    pub(crate) uses: ModelTable<Symbol, Vec<ReferenceId>>,
    /// The references written outside every snippet, then those of each
    /// snippet: index `0` holds the former, index `i + 1` those of snippet `i`.
    pub(crate) references_by_snippet: Vec<Vec<ReferenceId>>,
    pub(crate) components: ModelTable<Component, ComponentData>,
    /// Whether template refs may be used in ways the model cannot follow
    /// while no component renders the template: by `$refs[key]` in the
    /// template, or by a `<script src>` block.
    pub(crate) template_ref_uses_open: bool,
    pub(crate) js_nodes: Vec<JsNodeData>,
    /// The nodes of the host document that rows of the model point to.
    pub(crate) html_nodes: Vec<HtmlNodeData>,
}

/// A node of the host document that a row of the model points to.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct HtmlNodeData {
    /// The node, in the coordinates of the host document.
    pub(crate) ptr: SyntaxNodePtr<HtmlLanguage>,
    /// The row the node stands for.
    pub(crate) row: HtmlRow,
}

/// The row of the model that a node of the host document stands for.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum HtmlRow {
    Element(ElementId),
    Attr(AttrId),
}

/// A JavaScript syntax node a row of the model stands for, by its range in the
/// host document and its id.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct JsNodeRef {
    pub(crate) range: TextRange,
    pub(crate) node: JsNodeId,
}

/// A JavaScript syntax node that rows of the model point to.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct JsNodeData {
    /// The snippet whose tree holds the node. `None` for a JavaScript file.
    pub(crate) snippet: Option<SnippetId>,
    /// The node, in the coordinates of its tree.
    pub(crate) ptr: SyntaxNodePtr<JsLanguage>,
    /// The first reference written at the node, if any.
    pub(crate) reference: Option<ReferenceId>,
}

impl SemanticModelData {
    fn snippet_offset(&self, snippet: Option<SnippetId>) -> TextSize {
        snippet.map_or(TextSize::from(0), |id| self.snippets[id].offset)
    }

    /// Converts a host range to the coordinates of the tree it belongs to.
    fn local(&self, range: TextRange, snippet: Option<SnippetId>) -> TextRange {
        let offset = self.snippet_offset(snippet);
        range.checked_sub(offset).unwrap_or(range)
    }
}

/// The semantic model of the Vue components in one file.
///
/// For a `.vue` file the model describes the component, its template, and how
/// names in the template and the scripts relate. For a JavaScript or
/// TypeScript file it describes the components the file defines with
/// `defineComponent()` or `createApp()`, and has no template.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VueSemanticModel {
    pub(crate) data: Arc<SemanticModelData>,
}

impl Default for VueSemanticModel {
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
    /// A top-level block of a single-file component.
    Block,
    BlockId,
    blocks,
    BlockData
);
define_handle!(
    /// An element of the host document.
    Element,
    ElementId,
    elements,
    ElementData
);
define_handle!(
    /// An attribute or directive of an element.
    Attr,
    AttrId,
    attrs,
    AttrData
);
define_handle!(
    /// A chain of `v-if`, `v-else-if` and `v-else` siblings.
    Chain,
    ChainId,
    chains,
    ChainData
);
define_handle!(
    /// An embedded JavaScript snippet.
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
define_handle!(
    /// A component.
    Component,
    ComponentId,
    components,
    ComponentData
);

impl VueSemanticModel {
    pub(crate) fn new(data: SemanticModelData) -> Self {
        Self {
            data: Arc::new(data),
        }
    }

    /// Returns every component the file defines, in source order.
    pub fn components(&self) -> impl Iterator<Item = Component> + '_ {
        self.data.components.ids().map(|id| Component {
            data: self.data.clone(),
            id,
        })
    }

    /// Returns the component that owns the template of a single-file
    /// component.
    pub fn template_component(&self) -> Option<Component> {
        self.components().find(Component::has_template)
    }

    /// Returns the top-level blocks of a single-file component, in source
    /// order.
    pub fn blocks(&self) -> impl Iterator<Item = Block> + '_ {
        self.data.blocks.ids().map(|id| Block {
            data: self.data.clone(),
            id,
        })
    }

    /// Returns every element of the host document, parents before children.
    pub fn elements(&self) -> impl Iterator<Item = Element> + '_ {
        self.data.elements.ids().map(|id| self.element(id))
    }

    /// Returns every embedded JavaScript snippet, in source order.
    pub fn snippets(&self) -> impl Iterator<Item = Snippet> + '_ {
        self.data.snippets.ids().map(|id| self.snippet(id))
    }

    /// Returns every declaration in the model.
    pub fn symbols(&self) -> impl Iterator<Item = Symbol> + '_ {
        self.data.symbols.ids().map(|id| self.symbol(id))
    }

    /// Returns every reference in the model.
    pub fn references(&self) -> impl Iterator<Item = Reference> + '_ {
        self.data.references.ids().map(|id| self.reference(id))
    }

    /// Returns the references written in `snippet`, or, for `None`, those of a
    /// model built from a single JavaScript tree.
    pub fn references_in(
        &self,
        snippet: Option<SnippetId>,
    ) -> impl Iterator<Item = Reference> + '_ {
        self.data
            .references_by_snippet
            .get(snippet.map_or(0, |id| id.index() + 1))
            .into_iter()
            .flatten()
            .map(|id| self.reference(*id))
    }

    /// Returns every conditional chain in the template.
    pub fn chains(&self) -> impl Iterator<Item = Chain> + '_ {
        self.data.chains.ids().map(|id| Chain {
            data: self.data.clone(),
            id,
        })
    }

    /// Returns the element with the given id.
    ///
    /// # Panics
    ///
    /// Panics if `id` was not obtained from this model.
    pub fn element(&self, id: ElementId) -> Element {
        Element {
            data: self.data.clone(),
            id,
        }
    }

    /// Returns the snippet with the given id.
    ///
    /// # Panics
    ///
    /// Panics if `id` was not obtained from this model.
    pub fn snippet(&self, id: SnippetId) -> Snippet {
        Snippet {
            data: self.data.clone(),
            id,
        }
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

    /// Returns the reference with the given id.
    ///
    /// # Panics
    ///
    /// Panics if `id` was not obtained from this model.
    pub fn reference(&self, id: ReferenceId) -> Reference {
        Reference {
            data: self.data.clone(),
            id,
        }
    }

    /// Returns the snippet whose tree starts at `offset` in the host document.
    ///
    /// A lint rule analyzing an embedded snippet knows that offset, and uses
    /// this to find which snippet it is running in.
    pub fn snippet_at_offset(&self, offset: TextSize) -> Option<Snippet> {
        self.data
            .snippets
            .iter()
            .position(|snippet| snippet.offset == offset)
            .map(|index| self.snippet(self.data.snippets.id(index)))
    }

    /// Returns the elements at the root of the template block.
    pub fn roots(&self) -> impl Iterator<Item = Element> + '_ {
        let template = self
            .data
            .blocks
            .iter()
            .find(|block| block.kind == BlockKind::Template)
            .map(|block| block.element);
        self.elements()
            .filter(move |element| template.is_some() && element.row().parent == template)
    }
}

impl Block {
    pub fn kind(&self) -> BlockKind {
        self.row().kind
    }

    /// The element that makes up the block.
    pub fn element(&self) -> Element {
        Element {
            data: self.data.clone(),
            id: self.row().element,
        }
    }

    /// The range of the block's content in the host document.
    pub fn content_range(&self) -> TextRange {
        self.row().content
    }

    /// The value of the `lang` attribute.
    pub fn lang(&self) -> Option<&str> {
        self.row().lang.as_ref().map(TokenText::text)
    }

    /// Whether the block is a `<script setup>`.
    pub fn is_setup(&self) -> bool {
        self.row().setup
    }

    pub fn is_scoped(&self) -> bool {
        self.row().scoped
    }

    pub fn is_module(&self) -> bool {
        self.row().module
    }

    /// Whether the block has a `src` attribute, which moves its content to
    /// another file.
    pub fn has_src(&self) -> bool {
        self.row().has_src
    }

    /// Whether the block has no content other than whitespace.
    pub fn is_empty(&self) -> bool {
        self.row().is_empty
    }

    /// The snippet holding the block's content, for a script block.
    pub fn snippet(&self) -> Option<Snippet> {
        self.row().snippet.map(|id| Snippet {
            data: self.data.clone(),
            id,
        })
    }
}

impl Element {
    /// The range of the element in the host document.
    pub fn range(&self) -> TextRange {
        self.row().range
    }

    /// The range of the opening tag in the host document.
    pub fn start_tag_range(&self) -> TextRange {
        self.row().start_tag
    }

    /// The node of the element, the one [`Self::range`] covers.
    pub fn html_node(&self) -> HtmlNodeId {
        self.row().node
    }

    pub fn parent(&self) -> Option<Self> {
        self.row().parent.map(|id| Self {
            data: self.data.clone(),
            id,
        })
    }

    /// The tag name as written.
    pub fn tag(&self) -> &str {
        self.row().tag.text()
    }

    /// Whether the tag names a component and not a native element.
    pub fn is_component(&self) -> bool {
        self.row().is_component
    }

    /// The reference from the tag name to a component, for a component tag.
    pub fn tag_reference(&self) -> Option<Reference> {
        self.row().tag_ref.map(|id| Reference {
            data: self.data.clone(),
            id,
        })
    }

    pub fn is_self_closing(&self) -> bool {
        self.row().self_closing
    }

    pub fn attrs(&self) -> impl Iterator<Item = Attr> + '_ {
        self.row().attrs.clone().map(|index| Attr {
            data: self.data.clone(),
            id: self.data.attrs.id(index as usize),
        })
    }

    /// Returns the first directive of the given kind.
    pub fn directive(&self, kind: DirectiveKind) -> Option<Attr> {
        self.attrs()
            .find(|attr| attr.directive_kind() == Some(kind))
    }

    /// The scope that holds the variables this element introduces.
    pub fn scope(&self) -> Scope {
        Scope {
            data: self.data.clone(),
            id: self.row().scope,
        }
    }

    /// The conditional chain this element is a branch of, and its position in
    /// it.
    pub fn chain(&self) -> Option<(Chain, usize)> {
        self.row().chain.map(|(id, index)| {
            (
                Chain {
                    data: self.data.clone(),
                    id,
                },
                index as usize,
            )
        })
    }

    /// Returns the value of the attribute `name`, whether it is written as a
    /// plain attribute or bound with `v-bind`.
    pub fn effective(&self, name: &str) -> EffectiveValue {
        for attr in self.attrs() {
            match &attr.row().name {
                AttrName::Plain(plain) if plain.text() == name => {
                    return match &attr.row().value {
                        AttrValueData::Static(text) => EffectiveValue::Static(text.text().into()),
                        _ => EffectiveValue::Present,
                    };
                }
                AttrName::Directive {
                    kind: DirectiveKind::Bind,
                    arg: DirectiveArg::Static(arg),
                    ..
                } if arg.text() == name => {
                    return match attr.value() {
                        AttrValue::Expr(snippet) => match snippet.root() {
                            RootShape::String(text) => EffectiveValue::Static(text.clone()),
                            RootShape::Bool(value) => EffectiveValue::Bool(*value),
                            _ => EffectiveValue::Dynamic(snippet),
                        },
                        _ => EffectiveValue::Present,
                    };
                }
                _ => {}
            }
        }
        EffectiveValue::Absent
    }

    /// Returns the classes this element carries, from `class` and `:class`.
    pub fn classes(&self) -> impl Iterator<Item = ClassEntry<'_>> + '_ {
        self.data.class_entries[self.row().classes.start as usize..self.row().classes.end as usize]
            .iter()
            .map(|data| ClassEntry { data })
    }

    /// Whether part of the `:class` expression could not be read, so
    /// [`Self::classes`] may be incomplete.
    pub fn has_open_classes(&self) -> bool {
        self.row().class_open
    }
}

/// The value of an attribute, merged across its plain and bound forms.
#[derive(Clone, Debug, PartialEq)]
pub enum EffectiveValue {
    /// The element has no such attribute.
    Absent,
    /// The attribute is written without a value.
    Present,
    /// The value is a known string.
    Static(Box<str>),
    /// The value is a known boolean, as in `:disabled="true"`.
    Bool(bool),
    /// The value is computed at runtime.
    Dynamic(Snippet),
}

/// A class of an element.
#[derive(Clone, Copy, Debug)]
pub struct ClassEntry<'a> {
    data: &'a ClassEntryData,
}

impl ClassEntry<'_> {
    pub fn name(&self) -> &str {
        &self.data.name
    }

    /// The range of the class name in the host document.
    pub fn host_range(&self) -> TextRange {
        self.data.range
    }

    pub fn certainty(&self) -> Certainty {
        self.data.certainty
    }

    /// Whether the class comes from `:class` and not from `class`.
    pub fn is_from_expression(&self) -> bool {
        self.data.from_expr
    }
}

/// The value of an attribute or directive.
#[derive(Clone, Debug, PartialEq)]
pub enum AttrValue {
    /// No value is written.
    Absent,
    /// A plain string.
    Static(Box<str>),
    /// A JavaScript expression.
    Expr(Snippet),
    /// A value the model does not describe, such as that of `v-for`.
    Unparsed,
}

impl Attr {
    /// The range of the attribute in the host document.
    pub fn range(&self) -> TextRange {
        self.row().range
    }

    /// The range of the value, without its quotes, in the host document.
    pub fn value_range(&self) -> Option<TextRange> {
        self.row().value_range
    }

    /// The node of the attribute or directive, the one [`Self::range`]
    /// covers.
    pub fn html_node(&self) -> HtmlNodeId {
        self.row().node
    }

    pub fn element(&self) -> Element {
        Element {
            data: self.data.clone(),
            id: self.row().element,
        }
    }

    /// The name of a plain attribute.
    pub fn plain_name(&self) -> Option<&str> {
        match &self.row().name {
            AttrName::Plain(name) => Some(name.text()),
            AttrName::Directive { .. } => None,
        }
    }

    pub fn is_directive(&self) -> bool {
        matches!(self.row().name, AttrName::Directive { .. })
    }

    pub fn directive_kind(&self) -> Option<DirectiveKind> {
        match &self.row().name {
            AttrName::Directive { kind, .. } => Some(*kind),
            AttrName::Plain(_) => None,
        }
    }

    /// The directive name in its long form, such as `v-bind` for `:href`.
    pub fn directive_name(&self) -> Option<&str> {
        match &self.row().name {
            AttrName::Directive { name, .. } => Some(name.text()),
            AttrName::Plain(_) => None,
        }
    }

    pub fn directive_arg(&self) -> Option<&DirectiveArg> {
        match &self.row().name {
            AttrName::Directive { arg, .. } => Some(arg),
            AttrName::Plain(_) => None,
        }
    }

    /// The static argument of a directive: `href` for `:href`.
    pub fn static_arg(&self) -> Option<&str> {
        match self.directive_arg()? {
            DirectiveArg::Static(arg) => Some(arg.text()),
            _ => None,
        }
    }

    pub fn modifiers(&self) -> impl Iterator<Item = &str> + '_ {
        let modifiers: &[TokenText] = match &self.row().name {
            AttrName::Directive { modifiers, .. } => modifiers,
            AttrName::Plain(_) => &[],
        };
        modifiers.iter().map(TokenText::text)
    }

    pub fn has_modifier(&self, name: &str) -> bool {
        self.modifiers().any(|modifier| modifier == name)
    }

    /// Whether the directive is written in its short form: `:`, `@` or `#`.
    pub fn is_shorthand(&self) -> bool {
        matches!(
            self.row().name,
            AttrName::Directive {
                shorthand: true,
                ..
            }
        )
    }

    /// The reference from a custom directive's name to its declaration.
    pub fn directive_reference(&self) -> Option<Reference> {
        match &self.row().name {
            AttrName::Directive {
                name_ref: Some(id), ..
            } => Some(Reference {
                data: self.data.clone(),
                id: *id,
            }),
            _ => None,
        }
    }

    pub fn value(&self) -> AttrValue {
        match &self.row().value {
            AttrValueData::Absent => AttrValue::Absent,
            AttrValueData::Static(text) => AttrValue::Static(text.text().into()),
            AttrValueData::Expr(id) => AttrValue::Expr(Snippet {
                data: self.data.clone(),
                id: *id,
            }),
            AttrValueData::Unparsed => AttrValue::Unparsed,
        }
    }

    /// The snippet holding the value of a directive.
    pub fn value_snippet(&self) -> Option<Snippet> {
        match self.value() {
            AttrValue::Expr(snippet) => Some(snippet),
            _ => None,
        }
    }
}

/// A branch of a conditional chain.
#[derive(Clone, Debug)]
pub struct Branch {
    pub element: Element,
    pub kind: BranchKind,
    pub condition: Option<Snippet>,
}

impl Chain {
    /// The element whose children form the chain.
    pub fn parent(&self) -> Option<Element> {
        self.row().parent.map(|id| Element {
            data: self.data.clone(),
            id,
        })
    }

    pub fn branches(&self) -> impl Iterator<Item = Branch> + '_ {
        self.row().branches.iter().map(|branch| Branch {
            element: Element {
                data: self.data.clone(),
                id: branch.element,
            },
            kind: branch.kind,
            condition: branch.condition.map(|id| Snippet {
                data: self.data.clone(),
                id,
            }),
        })
    }
}

impl Snippet {
    /// The range of the snippet's content in the host document.
    pub fn host_range(&self) -> TextRange {
        self.row().range
    }

    /// The range of the snippet's content, in the coordinates of its tree.
    pub fn range(&self) -> TextRange {
        self.data.local(self.row().range, Some(self.id))
    }

    /// The position in the host document of the start of the snippet's tree.
    pub fn offset(&self) -> TextSize {
        self.row().offset
    }

    pub fn host(&self) -> SnippetHost {
        self.row().host
    }

    /// The directive whose value, iterable or default value this snippet is.
    pub fn attr(&self) -> Option<Attr> {
        match self.row().host {
            SnippetHost::DirectiveValue(id)
            | SnippetHost::VForIterable(id)
            | SnippetHost::VForDefault(id) => Some(Attr {
                data: self.data.clone(),
                id,
            }),
            _ => None,
        }
    }

    /// The element this snippet sits in or on.
    pub fn element(&self) -> Option<Element> {
        match self.row().host {
            SnippetHost::Interpolation(Some(id)) => Some(Element {
                data: self.data.clone(),
                id,
            }),
            SnippetHost::DirectiveValue(_)
            | SnippetHost::VForIterable(_)
            | SnippetHost::VForDefault(_) => self.attr().map(|attr| attr.element()),
            _ => None,
        }
    }

    pub fn root(&self) -> &RootShape {
        &self.row().root
    }

    pub fn assignability(&self) -> Assignability {
        self.row().assignability
    }

    /// A hash of the snippet's tokens, ignoring whitespace and comments.
    ///
    /// Two snippets with equal fingerprints hold the same expression, up to
    /// hash collisions.
    pub fn fingerprint(&self) -> u64 {
        self.row().fingerprint
    }

    /// Whether the snippet contains a comment.
    pub fn has_comments(&self) -> bool {
        self.row().has_comments
    }

    /// Returns the value of the string at the root of the snippet, with its
    /// escapes resolved: `it's` for `'it\'s'`.
    ///
    /// Returns `None` when the root isn't a string, and when the string has an
    /// escape that stands for another character, such as `\n`, `\x41` or
    /// `\0`, or a backslash that continues the string on the next line. The
    /// escapes that remain stand for the escaped character itself, such as
    /// `\'` and `\\`.
    pub fn string_value(&self) -> Option<Cow<'_, str>> {
        let RootShape::String(text) = self.root() else {
            return None;
        };
        let Some(first_escape) = text.find('\\') else {
            return Some(Cow::Borrowed(text));
        };
        let mut value = String::with_capacity(text.len());
        value.push_str(&text[..first_escape]);
        let mut chars = text[first_escape..].chars();
        while let Some(char) = chars.next() {
            if char != '\\' {
                value.push(char);
                continue;
            }
            match chars.next() {
                Some(escaped) if !is_special_escape(escaped) => value.push(escaped),
                _ => return None,
            }
        }
        Some(Cow::Owned(value))
    }

    /// The operands of the snippet's root, when it is a `||` or `&&`
    /// expression.
    pub fn operands(&self) -> &[Operand] {
        let range = &self.row().operands;
        &self.data.operands[range.start as usize..range.end as usize]
    }

    /// The references written inside this snippet.
    pub fn references(&self) -> impl Iterator<Item = Reference> + '_ {
        self.data
            .references_by_snippet
            .get(self.id.index() + 1)
            .into_iter()
            .flatten()
            .map(|id| Reference {
                data: self.data.clone(),
                id: *id,
            })
    }

    /// Finds the declaration that the bare name `name` refers to when it is
    /// written in this snippet, such as a `v-for` variable, a slot parameter
    /// or a prop.
    ///
    /// Returns `None` when nothing the model reads declares `name`, and for
    /// a script block, which resolves its own names.
    pub fn lookup(&self, name: &str) -> Option<Symbol> {
        let name_scope = self.row().name_scope?;
        let id = super::references::lookup(
            &self.data,
            name_scope.scope,
            name,
            name_scope.hidden_slot_params,
        )?;
        Some(Symbol {
            data: self.data.clone(),
            id,
        })
    }
}

/// Whether a backslash followed by `char` in a JavaScript string stands for
/// something other than `char` itself: a control character, a character
/// code, or nothing at all when the backslash continues the string on the
/// next line.
fn is_special_escape(char: char) -> bool {
    char.is_ascii_digit() || SPECIAL_ESCAPES.binary_search(&char).is_ok()
}

/// The characters, other than digits, that make an escape special. Sorted, so
/// [`is_special_escape`] can search it.
const SPECIAL_ESCAPES: &[char] = &[
    '\n', '\r', 'b', 'f', 'n', 'r', 't', 'u', 'v', 'x', '\u{2028}', '\u{2029}',
];

impl Scope {
    pub fn kind(&self) -> ScopeKind {
        self.row().kind
    }

    pub fn parent(&self) -> Option<Self> {
        self.row().parent.map(|id| Self {
            data: self.data.clone(),
            id,
        })
    }

    /// The declarations made directly in this scope.
    pub fn symbols(&self) -> impl Iterator<Item = Symbol> + '_ {
        self.row().symbols.iter().map(|id| Symbol {
            data: self.data.clone(),
            id: *id,
        })
    }

    /// This scope followed by each enclosing scope, innermost first.
    pub fn ancestors(&self) -> impl Iterator<Item = Self> {
        std::iter::successors(Some(self.clone()), Self::parent)
    }

    /// Looks `name` up in this scope and its enclosing scopes.
    pub fn lookup(&self, namespace: Namespace, name: &str) -> Option<Symbol> {
        self.ancestors().find_map(|scope| {
            scope
                .symbols()
                .find(|symbol| symbol.namespace() == namespace && symbol.name() == name)
        })
    }
}

impl Symbol {
    pub fn name(&self) -> &str {
        self.row().name.text()
    }

    /// The range of the name, in the coordinates of the tree that declares it.
    pub fn range(&self) -> TextRange {
        self.data.local(self.row().range, self.row().snippet)
    }

    /// The range of the name in the host document.
    pub fn host_range(&self) -> TextRange {
        self.row().range
    }

    /// The range of the whole declaration, in the coordinates of the tree
    /// that declares it.
    pub fn declaration_range(&self) -> TextRange {
        self.data.local(self.row().declaration, self.row().snippet)
    }

    /// The snippet that declares the symbol. `None` for a declaration in the
    /// host document, or in a JavaScript file.
    pub fn snippet(&self) -> Option<Snippet> {
        self.row().snippet.map(|id| Snippet {
            data: self.data.clone(),
            id,
        })
    }

    pub fn kind(&self) -> SymbolKind {
        self.row().kind
    }

    pub fn namespace(&self) -> Namespace {
        self.row().namespace
    }

    pub fn origin(&self) -> Origin {
        self.row().origin
    }

    pub fn scope(&self) -> Scope {
        Scope {
            data: self.data.clone(),
            id: self.row().scope,
        }
    }

    /// The symbol this one is nested in: `user` for `name` in
    /// `data() { return { user: { name: '' } } }`.
    pub fn parent(&self) -> Option<Self> {
        self.row().parent.map(|id| Self {
            data: self.data.clone(),
            id,
        })
    }

    pub fn component(&self) -> Option<Component> {
        self.row().component.map(|id| Component {
            data: self.data.clone(),
            id,
        })
    }

    /// Whether the symbol only exists in the type system.
    pub fn is_type_only(&self) -> bool {
        self.row().type_only
    }

    /// The symbols nested in this one: `name` for `user` in
    /// `data() { return { user: { name: '' } } }`.
    pub fn members(&self) -> impl Iterator<Item = Self> + '_ {
        let siblings: &[SymbolId] = match self.row().component {
            Some(component) => &self.data.components[component.index()].symbols,
            None => &[],
        };
        siblings
            .iter()
            .filter(|id| self.data.symbols[id.index()].parent == Some(self.id))
            .map(|id| Self {
                data: self.data.clone(),
                id: *id,
            })
    }

    /// Whether [`Self::members`] lists every member of the symbol's value.
    ///
    /// That is only the case for a data property whose value is an object
    /// literal with no spread and no computed key.
    pub fn has_known_members(&self) -> bool {
        matches!(self.row().detail, Detail::Object { open: false })
    }

    /// The node of the whole declaration, the one [`Self::declaration_range`]
    /// covers, for a declaration written in JavaScript.
    ///
    /// The node is in the tree [`Self::snippet`] names.
    pub fn js_node(&self) -> Option<JsNodeId> {
        self.row().node
    }

    /// The node of the name, the one [`Self::range`] covers, for a
    /// declaration made by a JavaScript binding: a top-level binding of a
    /// script block, or a parameter of `v-slot`.
    ///
    /// Returns `None` for every other declaration. The name of a prop, for
    /// example, is part of the syntax of [`Self::js_node`].
    ///
    /// The node is in the tree [`Self::snippet`] names.
    pub fn name_node(&self) -> Option<JsNodeId> {
        self.row().name_node
    }

    /// The references that resolve to this symbol.
    pub fn uses(&self) -> impl Iterator<Item = Reference> + '_ {
        self.data.uses[self.id.index()].iter().map(|id| Reference {
            data: self.data.clone(),
            id: *id,
        })
    }

    /// Whether [`Self::uses`] lists every use.
    ///
    /// It does not when the component uses names of this namespace in a way
    /// the model cannot follow, such as `$refs[key]` or `emit(eventName)`,
    /// or when the model could not read the template of the component. For a
    /// template ref, it also does not when a `<script src>` block keeps a
    /// script in another file.
    pub fn has_complete_uses(&self) -> bool {
        match self.row().component {
            Some(component) => {
                !self.data.components[component.index()].uses_open[self.row().namespace.index()]
            }
            None => {
                self.row().namespace != Namespace::TemplateRef || !self.data.template_ref_uses_open
            }
        }
    }

    pub(crate) fn detail(&self) -> &Detail {
        &self.row().detail
    }
}

impl Reference {
    pub fn name(&self) -> &str {
        self.row().name.text()
    }

    /// The range of the reference, in the coordinates of the tree it is
    /// written in.
    pub fn range(&self) -> TextRange {
        self.data.local(self.row().range, self.row().snippet)
    }

    /// The range of the reference in the host document.
    pub fn host_range(&self) -> TextRange {
        self.row().range
    }

    /// The node of the reference, the one [`Self::range`] covers, for a
    /// reference written in JavaScript.
    ///
    /// Returns `None` for a reference written in the markup of the template,
    /// whose [`Self::site`] names its element or attribute instead.
    ///
    /// The node is in the tree [`Self::snippet`] names.
    pub fn js_node(&self) -> Option<JsNodeId> {
        self.row().node
    }

    pub fn snippet(&self) -> Option<Snippet> {
        self.row().snippet.map(|id| Snippet {
            data: self.data.clone(),
            id,
        })
    }

    pub fn site(&self) -> RefSite {
        self.row().site
    }

    pub fn namespace(&self) -> Namespace {
        self.row().namespace
    }

    pub fn base(&self) -> RefBase {
        self.row().base
    }

    /// The binding the reference is reached through: `props` in
    /// `props.title`.
    pub fn base_symbol(&self) -> Option<Symbol> {
        match self.row().base {
            RefBase::Via(id) => Some(Symbol {
                data: self.data.clone(),
                id,
            }),
            _ => None,
        }
    }

    /// The static members read after the name: `[b, c]` for `a.b.c`.
    pub fn path(&self) -> impl Iterator<Item = &str> + '_ {
        self.row().path.iter().map(TokenText::text)
    }

    /// Whether the member chain continues after [`Self::path`] with a member
    /// the model cannot name, such as `a.b[key]`.
    pub fn has_open_path(&self) -> bool {
        self.row().path_open
    }

    pub fn access(&self) -> Access {
        self.row().access
    }

    /// Whether the reference is only used in a type context.
    pub fn is_type_only(&self) -> bool {
        self.row().type_only
    }

    /// The number of arguments, when the reference is called. For an event
    /// name, the number of payload arguments.
    pub fn call_args(&self) -> Option<u8> {
        self.row().call_args
    }

    pub fn resolution(&self) -> Resolution {
        self.row().resolution
    }

    /// The symbol the reference resolves to.
    pub fn symbol(&self) -> Option<Symbol> {
        match self.row().resolution {
            Resolution::Symbol(id) => Some(Symbol {
                data: self.data.clone(),
                id,
            }),
            _ => None,
        }
    }
}

macro_rules! define_declaration {
    ($(#[$meta:meta])* $name:ident) => {
        $(#[$meta])*
        #[derive(Clone, Debug, Eq, PartialEq)]
        pub struct $name(pub(crate) Symbol);

        impl std::ops::Deref for $name {
            type Target = Symbol;

            fn deref(&self) -> &Symbol {
                &self.0
            }
        }
    };
}

define_declaration!(
    /// A prop of a component, whatever syntax declared it.
    Prop
);
define_declaration!(
    /// An event a component declares it can emit.
    Emit
);
define_declaration!(
    /// A method of a component.
    Method
);
define_declaration!(
    /// A computed property of a component.
    Computed
);

/// A default value of a prop.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PropDefault {
    range: TextRange,
    host_range: TextRange,
    node: JsNodeId,
    source: DefaultSource,
}

impl PropDefault {
    /// The range of the default value, in the coordinates of the tree that
    /// declares the prop.
    pub fn range(&self) -> TextRange {
        self.range
    }

    /// The range of the default value in the host document.
    pub fn host_range(&self) -> TextRange {
        self.host_range
    }

    pub fn source(&self) -> DefaultSource {
        self.source
    }

    /// The node of the default value, the one [`Self::range`] covers: the
    /// expression, or the object member that holds it when the value is
    /// written as a method or a shorthand property.
    ///
    /// The node is in the tree that declares the prop.
    pub fn js_node(&self) -> JsNodeId {
        self.node
    }
}

impl Prop {
    fn prop_detail(&self) -> Option<&PropDetail> {
        match self.0.detail() {
            Detail::Prop(detail) => Some(detail),
            _ => None,
        }
    }

    /// The runtime types the prop accepts.
    ///
    /// The set is empty when the declaration names no type, as in
    /// `props: ['name']`.
    pub fn types(&self) -> TypeSet {
        self.prop_detail().map_or_default(|detail| detail.types)
    }

    pub fn required(&self) -> Tri {
        self.prop_detail()
            .map_or(Tri::Unknown, |detail| detail.required)
    }

    /// The default values of the prop. A prop can have more than one when a
    /// default is written in several places.
    pub fn defaults(&self) -> impl Iterator<Item = PropDefault> + '_ {
        let snippet = self.0.row().snippet;
        self.prop_detail()
            .map_or_default(|detail| &*detail.defaults)
            .iter()
            .map(move |default| PropDefault {
                range: self.0.data.local(default.range, snippet),
                host_range: default.range,
                node: default.node,
                source: default.source,
            })
    }

    /// The places outside the prop's own declaration where the component
    /// lets a default value be written for it:
    /// [`DefaultSource::WithDefaults`] when the `defineProps()` call is passed
    /// to `withDefaults()`, and [`DefaultSource::Destructure`] when the props
    /// object is destructured.
    pub fn external_default_sources(&self) -> DefaultSources {
        self.prop_detail()
            .map_or_default(|detail| detail.external_default_sources)
    }

    /// Whether [`Self::defaults`] lists every default value of the prop.
    ///
    /// It does not when the prop's options object, or the object passed to
    /// `withDefaults()`, holds members the model cannot read, such as a
    /// spread, or when `withDefaults()` receives a variable or a function
    /// call.
    pub fn has_complete_defaults(&self) -> bool {
        self.prop_detail()
            .is_none_or(|detail| detail.defaults_complete)
    }

    /// The range of the prop's validator function, in the coordinates of the
    /// tree that declares the prop.
    pub fn validator_range(&self) -> Option<TextRange> {
        let range = self.prop_detail()?.validator?;
        Some(self.0.data.local(range, self.0.row().snippet))
    }

    /// The range of the expression that gives the prop's runtime type, in
    /// the coordinates of the tree that declares the prop: `Object as
    /// PropType<User>` in `user: Object as PropType<User>` or in
    /// `user: { type: Object as PropType<User> }`.
    ///
    /// `None` when the declaration has no runtime type, as in
    /// `props: ['user']`, `{ default: null }`, or a prop declared with a
    /// TypeScript type.
    pub fn runtime_type_range(&self) -> Option<TextRange> {
        let runtime_type = self.prop_detail()?.runtime_type?;
        Some(self.0.data.local(runtime_type.range, self.0.row().snippet))
    }

    /// The node of the expression that gives the prop's runtime type, the
    /// one [`Self::runtime_type_range`] covers.
    pub fn runtime_type_node(&self) -> Option<JsNodeId> {
        Some(self.prop_detail()?.runtime_type?.node)
    }

    pub fn form(&self) -> Option<PropForm> {
        self.prop_detail().map(|detail| detail.form)
    }
}

impl Emit {
    /// The number of payload arguments the declaration specifies.
    pub fn payload_params(&self) -> Option<u8> {
        match self.0.detail() {
            Detail::Emit { payload_params, .. } => *payload_params,
            _ => None,
        }
    }

    /// The range of the validator function, in the coordinates of the tree
    /// that declares the emit.
    pub fn validator_range(&self) -> Option<TextRange> {
        let validator = self.validator()?;
        Some(self.0.data.local(validator.range, self.0.row().snippet))
    }

    /// The node of the validator function, the one [`Self::validator_range`]
    /// covers.
    pub fn validator_node(&self) -> Option<JsNodeId> {
        Some(self.validator()?.node)
    }

    fn validator(&self) -> Option<JsNodeRef> {
        match self.0.detail() {
            Detail::Emit { validator, .. } => *validator,
            _ => None,
        }
    }

    pub fn form(&self) -> Option<EmitForm> {
        match self.0.detail() {
            Detail::Emit { form, .. } => Some(*form),
            _ => None,
        }
    }
}

impl Method {
    /// The number of parameters the method declares.
    pub fn params(&self) -> Option<u8> {
        match self.0.detail() {
            Detail::Method { params, .. } => Some(*params),
            _ => None,
        }
    }

    pub fn has_rest_param(&self) -> bool {
        matches!(self.0.detail(), Detail::Method { rest: true, .. })
    }
}

impl Computed {
    /// Returns `symbol` as a computed property, or `None` when it is not one.
    pub fn from_symbol(symbol: Symbol) -> Option<Self> {
        (symbol.kind() == SymbolKind::Computed || symbol.origin() == Origin::Computed)
            .then_some(Self(symbol))
    }

    /// The range of the getter function, in the coordinates of the tree that
    /// declares the computed property.
    pub fn getter_range(&self) -> Option<TextRange> {
        let getter = self.getter()?;
        Some(self.0.data.local(getter.range, self.0.row().snippet))
    }

    /// The node of the getter function, the one [`Self::getter_range`]
    /// covers.
    pub fn getter_node(&self) -> Option<JsNodeId> {
        Some(self.getter()?.node)
    }

    fn getter(&self) -> Option<JsNodeRef> {
        match self.0.detail() {
            Detail::Computed { getter, .. } => *getter,
            _ => None,
        }
    }

    pub fn has_setter(&self) -> bool {
        matches!(
            self.0.detail(),
            Detail::Computed {
                setter: Some(_),
                ..
            }
        )
    }

    /// Whether the value of the computed property is a function.
    ///
    /// The model reads what the getter returns: literals and other values
    /// that are never functions, functions, and members of the component
    /// instance read as `this.name` or called as `this.name()`, which it
    /// follows to their declarations. It answers [`Tri::Unknown`] as soon as
    /// one returned value is something else, such as a variable or a call of
    /// an imported function.
    pub fn value_is_function(&self) -> Tri {
        let mut budget = MAX_VALUE_LOOKUPS;
        self.0.data.value_is_function(self.0.id, false, &mut budget)
    }
}

/// How many declarations [`Computed::value_is_function`] follows before it
/// gives up. Getters can refer to each other in cycles.
const MAX_VALUE_LOOKUPS: u8 = 32;

impl SemanticModelData {
    /// Whether the value of `symbol` is a function, or with `called`, whether
    /// calling `symbol` returns one.
    fn value_is_function(&self, symbol: SymbolId, called: bool, budget: &mut u8) -> Tri {
        if *budget == 0 {
            return Tri::Unknown;
        }
        *budget -= 1;
        let row = &self.symbols[symbol.index()];
        match (&row.detail, called) {
            (Detail::Method { returns, .. }, true) => {
                self.sources_are_functions(returns, row.component, budget)
            }
            (Detail::Method { .. }, false) => Tri::Yes,
            (_, false) if row.kind == SymbolKind::Method => Tri::Yes,
            (Detail::Computed { returns, .. }, false) => {
                returns.as_ref().map_or(Tri::Unknown, |returns| {
                    self.sources_are_functions(returns, row.component, budget)
                })
            }
            // Data can be replaced after it is initialized, as in
            // `this.name = fn`, so its initializer only tells when nothing
            // else is assigned to it.
            (Detail::Data { value }, false) if !self.may_be_reassigned(symbol) => {
                self.sources_are_functions(value, row.component, budget)
            }
            // Data initialized with an object literal.
            (Detail::Object { .. }, false) if !self.may_be_reassigned(symbol) => Tri::No,
            (Detail::Prop(prop), false) => {
                if prop.types.is_empty() || prop.types.contains(PropType::Unknown) {
                    Tri::Unknown
                } else if prop.types == PropType::Function {
                    Tri::Yes
                } else if prop.types.contains(PropType::Function) {
                    Tri::Unknown
                } else {
                    Tri::No
                }
            }
            _ => Tri::Unknown,
        }
    }

    /// Whether a value may be assigned to `symbol` itself, as in
    /// `this.name = value`. Assigning to a member of it, as in
    /// `this.name.key = value`, does not count.
    ///
    /// The answer is `true` when the model cannot see every use of `symbol`.
    fn may_be_reassigned(&self, symbol: SymbolId) -> bool {
        let row = &self.symbols[symbol.index()];
        let uses_open = row.component.is_some_and(|component| {
            self.components[component.index()].uses_open[row.namespace.index()]
        });
        uses_open
            || self.uses[symbol.index()].iter().any(|reference| {
                let reference = &self.references[reference.index()];
                reference.access == Access::Write && reference.path.is_empty()
            })
    }

    /// Combines what each of `sources` is: [`Tri::Yes`] or [`Tri::No`] when
    /// all of them agree, [`Tri::No`] when there are none.
    fn sources_are_functions(
        &self,
        sources: &[ValueSource],
        component: Option<ComponentId>,
        budget: &mut u8,
    ) -> Tri {
        let mut result = None;
        for source in sources {
            let is_function = match source {
                ValueSource::NotFunction => Tri::No,
                ValueSource::Function => Tri::Yes,
                ValueSource::Member(name) | ValueSource::MemberCall(name) => {
                    match self.instance_member(component, name.text()) {
                        Some(member) => self.value_is_function(
                            member,
                            matches!(source, ValueSource::MemberCall(_)),
                            budget,
                        ),
                        None => Tri::Unknown,
                    }
                }
                ValueSource::Unknown => Tri::Unknown,
            };
            if is_function == Tri::Unknown || result.is_some_and(|result| result != is_function) {
                return Tri::Unknown;
            }
            result = Some(is_function);
        }
        result.unwrap_or(Tri::No)
    }

    /// Finds what the instance of `component` exposes as `name`, including
    /// what the plain `<script>` block merged into it declares.
    ///
    /// Returns `None` when the declarations may be incomplete, because the
    /// name could then belong to a declaration the model cannot see.
    fn instance_member(&self, component: Option<ComponentId>, name: &str) -> Option<SymbolId> {
        let component = &self.components[component?.index()];
        let components = std::iter::once(component).chain(
            component
                .merged
                .map(|merged| &self.components[merged.index()]),
        );
        let mut found = None;
        for component in components {
            if !component.decl_open[Namespace::Binding.index()].is_empty() {
                return None;
            }
            found = found.or_else(|| {
                component.symbols.iter().copied().find(|id| {
                    let symbol = &self.symbols[id.index()];
                    symbol.namespace == Namespace::Binding
                        && symbol.parent.is_none()
                        && symbol.name.text() == name
                })
            });
        }
        found
    }
}

impl Component {
    pub fn kind(&self) -> ComponentKind {
        self.row().kind
    }

    /// The range of the definition, in the coordinates of the tree that holds
    /// it: the options object, the call, or the whole `<script setup>` block.
    pub fn range(&self) -> TextRange {
        self.data.local(self.row().definition, self.row().snippet)
    }

    /// The range of the definition in the host document.
    pub fn host_range(&self) -> TextRange {
        self.row().definition
    }

    /// The node of the definition, the one [`Self::range`] covers.
    ///
    /// The node is in the tree [`Self::snippet`] names.
    pub fn js_node(&self) -> JsNodeId {
        self.row().node
    }

    /// The snippet that defines the component, in a single-file component.
    pub fn snippet(&self) -> Option<Snippet> {
        self.row().snippet.map(|id| Snippet {
            data: self.data.clone(),
            id,
        })
    }

    /// Whether this component renders the template of the single-file
    /// component.
    pub fn has_template(&self) -> bool {
        self.row().has_template
    }

    /// The name the definition gives the component.
    pub fn name(&self) -> Option<&str> {
        self.row().name.as_ref().map(|(name, _)| name.text())
    }

    /// The range of the name, in the coordinates of the tree that holds it.
    pub fn name_range(&self) -> Option<TextRange> {
        let (_, range) = self.row().name.as_ref()?;
        Some(self.data.local(*range, self.row().snippet))
    }

    /// The value of the `inheritAttrs` option.
    pub fn inherit_attrs(&self) -> Tri {
        self.row().inherit_attrs
    }

    /// The range of the `render` option, in the coordinates of the tree that
    /// holds it. The range covers the whole object member, such as
    /// `render() {}` or `render: h`, whatever its value is.
    pub fn render_range(&self) -> Option<TextRange> {
        let render = self.row().render?;
        Some(self.data.local(render.range, self.row().snippet))
    }

    /// The node of the `render` option, the one [`Self::render_range`]
    /// covers.
    pub fn render_node(&self) -> Option<JsNodeId> {
        Some(self.row().render?.node)
    }

    /// The range of the `mixins` option, in the coordinates of the tree that
    /// holds it.
    pub fn mixins_range(&self) -> Option<TextRange> {
        let range = self.row().mixins?;
        Some(self.data.local(range, self.row().snippet))
    }

    /// The range of the object literal the options of the component are
    /// written in, in the coordinates of the tree that holds it: the object
    /// passed to `defineComponent()` or `createApp()`, the object of
    /// `export default { ... }`, or the object passed to the first
    /// `defineOptions()` call of `<script setup>`.
    ///
    /// `None` when the options are not written as an object literal in
    /// place, as in `export default options`.
    pub fn options_range(&self) -> Option<TextRange> {
        let options_literal = self.row().options_literal?;
        Some(self.data.local(options_literal.range, self.row().snippet))
    }

    /// The node of the object literal the options of the component are
    /// written in, the one [`Self::options_range`] covers. It casts to
    /// [`JsObjectExpression`](biome_js_syntax::JsObjectExpression).
    pub fn options_node(&self) -> Option<JsNodeId> {
        Some(self.row().options_literal?.node)
    }

    /// The range of the `model` option, in the coordinates of the tree that
    /// holds it, when its value is an object such as
    /// `model: { prop: "checked", event: "change" }`.
    ///
    /// Vue 3 ignores this option.
    pub fn model_option_range(&self) -> Option<TextRange> {
        let range = self.row().model_option?;
        Some(self.data.local(range, self.row().snippet))
    }

    /// The range of the `model` option in the host document.
    pub fn model_option_host_range(&self) -> Option<TextRange> {
        self.row().model_option
    }

    /// Whether the plain `<script>` block declares props or emits that the
    /// `<script setup>` block also declares with a macro.
    pub fn has_macro_conflict(&self) -> bool {
        !self.macro_options().is_empty()
    }

    /// For a `<script setup>` component, the options among `props` and
    /// `emits` that the default export of the plain `<script>` block of the
    /// same file writes, whatever their value.
    pub fn macro_options(&self) -> MacroOptions {
        self.row().macro_options
    }

    /// The range of the function the `data` option is written as, in the
    /// coordinates of the tree that holds the component: `data() { ... }`,
    /// `data: function () { ... }` or `data: () => ({ ... })`.
    ///
    /// `None` when the component has no `data` option, or when its value is
    /// not a function written in place, as in `data: { ... }` or
    /// `data: createData`.
    pub fn data_function_range(&self) -> Option<TextRange> {
        let data_function = self.row().data_function?;
        Some(self.data.local(data_function.range, self.row().snippet))
    }

    /// The node of the function the `data` option is written as, the one
    /// [`Self::data_function_range`] covers.
    pub fn data_function_node(&self) -> Option<JsNodeId> {
        Some(self.row().data_function?.node)
    }

    /// The range of the object literal that defines the component's options,
    /// in the coordinates of the tree that holds the component: the object in
    /// `export default { ... }`, the last argument of
    /// `defineComponent(..., { ... })`, or the first argument of
    /// `createApp({ ... })`.
    ///
    /// `None` for a `<script setup>` component, and when the options are not
    /// an object literal written in place, as in `createApp(App)`.
    pub fn options_object_range(&self) -> Option<TextRange> {
        let options_object = self.row().options_object?;
        Some(self.data.local(options_object.range, self.row().snippet))
    }

    /// The node of the options object, the one
    /// [`Self::options_object_range`] covers. It casts to
    /// [`JsObjectExpression`](biome_js_syntax::JsObjectExpression).
    pub fn options_object_node(&self) -> Option<JsNodeId> {
        Some(self.row().options_object?.node)
    }

    /// The range of the `setup()` function, in the coordinates of the tree
    /// that holds the component: the `setup` option written as
    /// `setup() { ... }`, `setup: function () { ... }` or
    /// `setup: () => { ... }`, or the function passed to
    /// `defineComponent((props, context) => { ... }, { ... })`.
    ///
    /// When `defineComponent()` receives both a function and an options
    /// object, Vue runs the function and ignores the `setup` option.
    ///
    /// `None` for a `<script setup>` component, which has no such function,
    /// and when the function that runs is not written in place, as in
    /// `setup: sharedSetup` or `defineComponent(sharedSetup, { ... })`.
    pub fn setup_function_range(&self) -> Option<TextRange> {
        let setup_function = self.row().setup_function?;
        Some(self.data.local(setup_function.range, self.row().snippet))
    }

    /// The node of the `setup()` function, the one
    /// [`Self::setup_function_range`] covers. It casts to
    /// [`AnyFunctionLike`](biome_js_syntax::AnyFunctionLike).
    pub fn setup_function_node(&self) -> Option<JsNodeId> {
        Some(self.row().setup_function?.node)
    }

    /// Whether the definition is written where the component is created: a
    /// `<script setup>` block, an options object, or the setup function
    /// passed to `defineComponent()`.
    ///
    /// `false` when the component reuses a value defined elsewhere, as in
    /// `createApp(App)` or `export default options`.
    pub fn is_defined_in_place(&self) -> bool {
        self.row().is_defined_in_place
    }

    /// Whether the component is the default export of the plain `<script>`
    /// block of a single-file component, as in `export default { ... }` or
    /// `export default defineComponent({ ... })`.
    ///
    /// Unlike [`Self::has_template`], this is known when the model is built
    /// from the block alone.
    pub fn is_default_export(&self) -> bool {
        self.row().is_default_export
    }

    /// For a `<script setup>` component, the component defined by the default
    /// export of the plain `<script>` block of the same file.
    ///
    /// Vue merges the options of that export into the component, so the
    /// template can also use what it declares.
    pub fn plain_block_component(&self) -> Option<Self> {
        self.row().merged.map(|id| Self {
            data: self.data.clone(),
            id,
        })
    }

    /// For the component defined by the default export of the plain
    /// `<script>` block, the `<script setup>` component of the same file
    /// that Vue merges it into.
    pub fn setup_block_component(&self) -> Option<Self> {
        self.row().merged_into.map(|id| Self {
            data: self.data.clone(),
            id,
        })
    }

    /// Why the declarations in `namespace` may be incomplete.
    ///
    /// When the result is not empty, a name that no declaration matches may
    /// still be declared, and must not be reported as missing.
    pub fn open_reasons(&self, namespace: Namespace) -> OpenReasons {
        self.row().decl_open[namespace.index()]
    }

    /// Whether every declaration in `namespace` is known.
    pub fn is_complete(&self, namespace: Namespace) -> bool {
        self.open_reasons(namespace).is_empty()
    }

    /// The scope holding what the component instance exposes.
    pub fn instance_scope(&self) -> Scope {
        Scope {
            data: self.data.clone(),
            id: self.row().instance,
        }
    }

    /// Every declaration of the component, in source order.
    ///
    /// All of them are written in the tree that defines the component, so
    /// their [`Symbol::range`] can be used by a rule analyzing that tree.
    pub fn declarations(&self) -> impl Iterator<Item = Symbol> + '_ {
        self.row().symbols.iter().map(|id| Symbol {
            data: self.data.clone(),
            id: *id,
        })
    }

    fn of_kind(&self, kind: SymbolKind) -> impl Iterator<Item = Symbol> + '_ {
        self.declarations()
            .filter(move |symbol| symbol.kind() == kind)
    }

    pub fn props(&self) -> impl Iterator<Item = Prop> + '_ {
        self.of_kind(SymbolKind::Prop).map(Prop)
    }

    /// The models the component declares with `defineModel()`. Each model
    /// declares a prop, described by the returned [`Prop`].
    pub fn models(&self) -> impl Iterator<Item = Prop> + '_ {
        self.of_kind(SymbolKind::Model).map(Prop)
    }

    pub fn emits(&self) -> impl Iterator<Item = Emit> + '_ {
        self.of_kind(SymbolKind::Emit).map(Emit)
    }

    pub fn data(&self) -> impl Iterator<Item = Symbol> + '_ {
        self.of_kind(SymbolKind::Data)
            .filter(|symbol| symbol.row().parent.is_none())
    }

    pub fn async_data(&self) -> impl Iterator<Item = Symbol> + '_ {
        self.of_kind(SymbolKind::AsyncData)
    }

    /// Computed properties, declared in the `computed` option or with
    /// `computed()` at the top level of `<script setup>`.
    pub fn computed(&self) -> impl Iterator<Item = Computed> + '_ {
        self.declarations().filter_map(Computed::from_symbol)
    }

    pub fn methods(&self) -> impl Iterator<Item = Method> + '_ {
        self.of_kind(SymbolKind::Method).map(Method)
    }

    /// Bindings a setup function exposes to the template: the top-level
    /// bindings of `<script setup>`, or the members of the object `setup()`
    /// returns.
    pub fn setup_bindings(&self) -> impl Iterator<Item = Symbol> + '_ {
        self.declarations().filter(|symbol| {
            matches!(
                symbol.kind(),
                SymbolKind::SetupReturn | SymbolKind::Local | SymbolKind::Import
            )
        })
    }

    pub fn watchers(&self) -> impl Iterator<Item = Symbol> + '_ {
        self.of_kind(SymbolKind::Watcher)
    }

    pub fn hooks(&self) -> impl Iterator<Item = Symbol> + '_ {
        self.of_kind(SymbolKind::LifecycleHook)
    }

    pub fn slots(&self) -> impl Iterator<Item = Symbol> + '_ {
        self.of_kind(SymbolKind::Slot)
    }

    pub fn injects(&self) -> impl Iterator<Item = Symbol> + '_ {
        self.of_kind(SymbolKind::Inject)
    }

    pub fn registered_components(&self) -> impl Iterator<Item = Symbol> + '_ {
        self.of_kind(SymbolKind::ComponentRegistration)
    }

    pub fn registered_directives(&self) -> impl Iterator<Item = Symbol> + '_ {
        self.of_kind(SymbolKind::DirectiveRegistration)
    }
}

#[cfg(test)]
mod tests {
    use super::SPECIAL_ESCAPES;

    #[test]
    fn special_escapes_are_sorted() {
        for pair in SPECIAL_ESCAPES.windows(2) {
            assert!(
                pair[0] < pair[1],
                "{:?} must come after {:?}",
                pair[0],
                pair[1]
            );
        }
    }
}
