//! Events emitted by the [SemanticEventExtractor] which are then constructed into the Semantic Model

use JsSyntaxKind::*;
use biome_js_syntax::binding_ext::{AnyJsBindingDeclaration, AnyJsIdentifierBinding};
use biome_js_syntax::{
    AnyJsIdentifierReference, JsDirective, JsLanguage, JsSyntaxKind, JsSyntaxNode, TextRange,
    TsTypeParameterName, inner_string_text,
};
use biome_js_syntax::{AnyJsImportClause, AnyJsNamedImportSpecifier, AnyTsType};

use crate::JsDeclarationKind;
use biome_rowan::{
    AstNode, RawSyntaxKind, SyntaxKindSet, SyntaxNodeOptionExt, Text, TextSize, syntax::Preorder,
};
use rustc_hash::FxHashMap;
use std::collections::VecDeque;
use std::mem;

use crate::{ScopeId, SemanticFlavor};

/// Events emitted by the [SemanticEventExtractor].
/// These events are later made into the Semantic Model.
#[derive(Debug, Eq, PartialEq)]
pub enum SemanticEvent {
    /// Tracks where a new symbol declaration is found.
    /// Generated for:
    /// - Variable Declarations
    /// - Import bindings
    /// - Functions parameters
    /// - Type parameters
    DeclarationFound {
        range: TextRange,
        scope_id: ScopeId,
        hoisted_scope_id: Option<ScopeId>,
        declaration_kind: JsDeclarationKind,
    },

    /// Tracks where a symbol is read, but only if its declaration is before this reference.
    /// Generated for:
    /// - All reference identifiers
    Read {
        range: TextRange,
        declaration_at: TextSize,
        scope_id: ScopeId,
    },

    /// Tracks where a symbol is read, but only if its declaration was hoisted.
    /// This means that its declaration is after this reference.
    /// - All reference identifiers
    HoistedRead {
        range: TextRange,
        declaration_at: TextSize,
        scope_id: ScopeId,
    },

    /// Tracks where a symbol is written, but only if its declaration is before this reference.
    /// Generated for:
    /// - All identifier assignments
    Write {
        range: TextRange,
        declaration_at: TextSize,
        scope_id: ScopeId,
    },

    /// Tracks where a symbol is written, but only if its declaration was hoisted.
    /// This means that its declaration is after this reference.
    /// Generated for:
    /// - All identifier assignments
    HoistedWrite {
        range: TextRange,
        declaration_at: TextSize,
        scope_id: ScopeId,
    },

    /// Tracks references that do no have any matching binding
    /// Generated for:
    /// - Unmatched reference identifiers
    UnresolvedReference { is_read: bool, range: TextRange },

    /// Tracks where a new scope starts
    /// Generated for:
    /// - Blocks
    /// - Function body
    ScopeStarted {
        /// Scope range
        range: TextRange,
        parent_scope_id: Option<ScopeId>,
        is_closure: bool,
    },

    /// Tracks where a scope ends
    ScopeEnded {
        /// Scope range
        range: TextRange,
    },

    /// Tracks where a symbol is exported.
    Export {
        range: TextRange,
        declaration_at: TextSize,
    },
}

impl SemanticEvent {
    pub fn range(&self) -> TextRange {
        match self {
            Self::DeclarationFound { range, .. }
            | Self::ScopeStarted { range, .. }
            | Self::ScopeEnded { range }
            | Self::Read { range, .. }
            | Self::HoistedRead { range, .. }
            | Self::Write { range, .. }
            | Self::HoistedWrite { range, .. }
            | Self::UnresolvedReference { range, .. }
            | Self::Export { range, .. } => *range,
        }
    }
}

/// Extracts [SemanticEvent] from [JsSyntaxNode].
///
/// The extraction is not entirely pull based, nor entirely push based.
/// This happens because some nodes can generate multiple events.
/// A hoisted variable declaration like `var a`, being the more obvious
/// example. As soon `a` is hoisted, all references of `a` are solved
/// on this node.
///
/// For a simpler way to extract [SemanticEvent] see [semantic_events].
///
/// To use the [SemanticEventExtractor] one must push the current node, following
/// the pre-order of the tree, and must pull events until `pop` returns [None].
///
/// ```rust
/// use biome_js_parser::*;
/// use biome_js_syntax::*;
/// use biome_js_semantic::*;
/// use biome_languages::JsFileSource;
/// let tree = parse("let a = 1", JsFileSource::js_script(), JsParserOptions::default());
/// let mut extractor = SemanticEventExtractor::default();
/// for e in tree.syntax().preorder() {
///     match e {
///         WalkEvent::Enter(node) => extractor.enter(&node),
///         WalkEvent::Leave(node) => extractor.leave(&node),
///         _ => {}
///     }
///
///     while let Some(e) = extractor.pop() {
///         dbg!(e);
///     }
/// }
/// ```
#[derive(Debug, Default)]
pub struct SemanticEventExtractor {
    /// Event queue
    stash: VecDeque<SemanticEvent>,
    /// Stack of scopes
    scopes: Vec<Scope>,
    /// Number of generated scopes
    /// This allows assigning a unique id to every scope.
    scope_count: usize,
    /// At any point this is the set of available bindings and their range in the current scope
    bindings: FxHashMap<BindingName, BindingInfo>,
    /// Type parameters bound in a `infer T` clause.
    infers: Vec<TsTypeParameterName>,
    is_ambient_context: bool,
    flavor: SemanticFlavor,
}

/// A binding name is either a type or a value.
///
/// Two bindings (a type and a value bindings) can be associated to the same range.
/// This represents a declaration that is both a type and a value.
/// For example, in TypeScript a class and a enum are both a type and a value.
/// Allocating two bindings allows to for properly detecting type and value shadowing in inner scopes.
#[derive(Debug, Hash, Eq, PartialEq, Clone)]
enum BindingName {
    Type(Text),
    Value(Text),
}
impl BindingName {
    /// Turn a type into a value and a value into a type.
    fn dual(self) -> Self {
        match self {
            Self::Type(name) => Self::Value(name),
            Self::Value(name) => Self::Type(name),
        }
    }
}

#[derive(Debug, Clone)]
struct BindingInfo {
    /// range start of the name
    range_start: TextSize,
    /// Kind of the declaration,
    /// or in the case of a bogus declaration, the kind of the name
    declaration_kind: JsSyntaxKind,
}

impl BindingInfo {
    fn new(range_start: TextSize, declaration_kind: JsSyntaxKind) -> Self {
        Self {
            range_start,
            declaration_kind,
        }
    }

    fn is_imported(&self) -> bool {
        matches!(
            self.declaration_kind,
            JsSyntaxKind::TS_IMPORT_EQUALS_DECLARATION
                | JsSyntaxKind::JS_DEFAULT_IMPORT_SPECIFIER
                | JsSyntaxKind::JS_NAMESPACE_IMPORT_SPECIFIER
                | JsSyntaxKind::JS_BOGUS_NAMED_IMPORT_SPECIFIER
                | JsSyntaxKind::JS_SHORTHAND_NAMED_IMPORT_SPECIFIER
                | JsSyntaxKind::JS_NAMED_IMPORT_SPECIFIER,
        )
    }
}

/// This type allows reporting a reference and bind to a binding (if any) later.
/// The range is the range of the referenced binding.
#[derive(Debug, Clone)]
enum Reference {
    /// Read and export a type, a value, or both.
    /// ```js
    /// export { A }
    /// ```
    Export(TextRange),
    /// Read a value or a type.
    /// ```js
    /// f();
    /// a;
    /// ```
    Read(TextRange),
    /// Read a value, or read an imported value as a type (`import type { Value }`).
    /// ```ts
    /// import type Y from ""
    /// typeof Y;
    /// const X = 0;
    /// typeof X;
    ///
    /// type T = {[X]: number, [Y]: number };
    ///
    /// namespace A { type B = number; }
    /// let a: A.B = 1;
    /// ```
    AmbientRead(TextRange),
    /// Assignment
    /// ```js
    /// a = 0;
    /// a += 1;
    /// ```
    Write(TextRange),
}

impl Reference {
    const fn is_write(&self) -> bool {
        matches!(self, Self::Write { .. })
    }

    const fn is_ambient_read(&self) -> bool {
        matches!(self, Self::AmbientRead { .. })
    }

    /// Range of the referenced binding
    const fn range(&self) -> TextRange {
        match self {
            Self::Export(range)
            | Self::Read(range)
            | Self::AmbientRead(range)
            | Self::Write(range) => *range,
        }
    }
}

#[derive(Debug, Eq, PartialEq)]
enum ScopeHoisting {
    DontHoistDeclarationsToParent,
    HoistDeclarationsToParent,
}

#[derive(Debug)]
struct Scope {
    scope_id: ScopeId,
    /// All bindings declared inside this scope.
    bindings: Vec<BindingName>,
    /// References that still needs to be bound and will be solved at the end of the scope.
    references: FxHashMap<BindingName, Vec<Reference>>,
    /// All bindings that were shadowed and will be restored after this scope ends.
    shadowed: Vec<(BindingName, BindingInfo)>,
    /// If this scope allows declarations to be hoisted to parent scope or not.
    hoisting: ScopeHoisting,
    is_in_strict_mode: bool,
    is_ambient: bool,
}

#[derive(Debug, Default)]
struct ScopeOptions {
    /// Is the scope a closure (function-like)?
    is_closure: bool,
    /// Does the scope imply the strict mode?
    /// For example, it is the case for classes.
    implies_strict_mode: bool,
}

/// Returns the set of `kinds`, for building sets of [JsSyntaxKind] in constants.
pub(crate) const fn kind_set(kinds: &[JsSyntaxKind]) -> SyntaxKindSet<JsLanguage> {
    let mut set = SyntaxKindSet::EMPTY;
    let mut index = 0;
    while index < kinds.len() {
        set = set.union(SyntaxKindSet::from_raw(RawSyntaxKind(kinds[index] as u16)));
        index += 1;
    }
    set
}

impl SemanticEventExtractor {
    /// The kinds of the nodes that [Self::enter] and [Self::leave] read.
    ///
    /// Passing only the events of these nodes, such as the ones of
    /// [biome_rowan::SyntaxNode::preorder_of_kinds], extracts the same events
    /// as passing the events of every node.
    pub const VISITED_KINDS: SyntaxKindSet<JsLanguage> = kind_set(&[
        TS_DECLARE_STATEMENT,
        TS_EXPORT_DECLARE_CLAUSE,
        JS_IDENTIFIER_BINDING,
        TS_IDENTIFIER_BINDING,
        TS_TYPE_PARAMETER_NAME,
        TS_LITERAL_ENUM_MEMBER_NAME,
        JS_REFERENCE_IDENTIFIER,
        JSX_REFERENCE_IDENTIFIER,
        JS_IDENTIFIER_ASSIGNMENT,
        JS_MODULE,
        TS_DECLARATION_MODULE,
        JS_SCRIPT,
        JS_EXPRESSION_TEMPLATE_ROOT,
        JS_SVELTE_DECLARATION_ROOT,
        JS_SVELTE_AWAIT_BINDING_ROOT,
        JS_SVELTE_EACH_BINDING_ROOT,
        JS_SVELTE_LEGACY_CONST_ROOT,
        JS_SVELTE_SNIPPET_ROOT,
        JS_VUE_SLOT_PROPS_ROOT,
        JS_VUE_GENERIC_ROOT,
        JSX_SINGLE_TAG_ROOT,
        JS_DIRECTIVE,
        JS_CONSTRUCTOR_CLASS_MEMBER,
        JS_METHOD_CLASS_MEMBER,
        JS_GETTER_CLASS_MEMBER,
        JS_SETTER_CLASS_MEMBER,
        JS_FUNCTION_DECLARATION,
        JS_FUNCTION_EXPRESSION,
        JS_ARROW_FUNCTION_EXPRESSION,
        JS_METHOD_OBJECT_MEMBER,
        JS_GETTER_OBJECT_MEMBER,
        JS_SETTER_OBJECT_MEMBER,
        JS_FUNCTION_EXPORT_DEFAULT_DECLARATION,
        JS_FUNCTION_BODY,
        JS_CLASS_DECLARATION,
        JS_CLASS_EXPORT_DEFAULT_DECLARATION,
        JS_CLASS_EXPRESSION,
        JS_STATIC_INITIALIZATION_BLOCK_CLASS_MEMBER,
        TS_MODULE_DECLARATION,
        TS_ENUM_DECLARATION,
        TS_EXTERNAL_MODULE_DECLARATION,
        TS_INTERFACE_DECLARATION,
        TS_TYPE_ALIAS_DECLARATION,
        TS_DECLARE_FUNCTION_DECLARATION,
        TS_DECLARE_FUNCTION_EXPORT_DEFAULT_DECLARATION,
        TS_CALL_SIGNATURE_TYPE_MEMBER,
        TS_CONSTRUCT_SIGNATURE_TYPE_MEMBER,
        TS_CONSTRUCTOR_SIGNATURE_CLASS_MEMBER,
        TS_METHOD_SIGNATURE_CLASS_MEMBER,
        TS_METHOD_SIGNATURE_TYPE_MEMBER,
        TS_GETTER_SIGNATURE_CLASS_MEMBER,
        TS_SETTER_SIGNATURE_CLASS_MEMBER,
        TS_INDEX_SIGNATURE_CLASS_MEMBER,
        TS_INDEX_SIGNATURE_TYPE_MEMBER,
        JS_BLOCK_STATEMENT,
        JS_FOR_STATEMENT,
        JS_FOR_OF_STATEMENT,
        JS_FOR_IN_STATEMENT,
        JS_SWITCH_STATEMENT,
        JS_CATCH_CLAUSE,
    ])
    .union(AnyTsType::KIND_SET);

    /// See [SemanticEvent] for a more detailed description of which events [JsSyntaxNode] generates.
    #[inline]
    pub fn enter(&mut self, node: &JsSyntaxNode) {
        // IMPORTANT: If you push a scope for a given node type, don't forget to
        // update `Self::leave`. You should also edit [SemanticModelBuilder::push_node].
        // If you read a new node kind, add it to [Self::VISITED_KINDS].
        match node.kind() {
            TS_DECLARE_STATEMENT | TS_EXPORT_DECLARE_CLAUSE => {
                self.is_ambient_context = true;
            }
            JS_IDENTIFIER_BINDING
            | TS_IDENTIFIER_BINDING
            | TS_TYPE_PARAMETER_NAME
            | TS_LITERAL_ENUM_MEMBER_NAME => {
                self.enter_identifier_binding(&AnyJsIdentifierBinding::unwrap_cast(node.clone()));
            }

            JS_REFERENCE_IDENTIFIER | JSX_REFERENCE_IDENTIFIER | JS_IDENTIFIER_ASSIGNMENT => {
                self.enter_identifier_reference(AnyJsIdentifierReference::unwrap_cast(
                    node.clone(),
                ));
            }

            JS_MODULE => {
                self.push_scope(
                    node.text_trimmed_range(),
                    ScopeHoisting::DontHoistDeclarationsToParent,
                    ScopeOptions {
                        is_closure: false,
                        implies_strict_mode: true,
                    },
                );
            }

            TS_DECLARATION_MODULE => {
                self.is_ambient_context = true;
                self.push_scope(
                    node.text_trimmed_range(),
                    ScopeHoisting::DontHoistDeclarationsToParent,
                    ScopeOptions {
                        is_closure: false,
                        implies_strict_mode: true,
                    },
                );
            }

            JS_SCRIPT => {
                self.push_scope(
                    node.text_trimmed_range(),
                    ScopeHoisting::DontHoistDeclarationsToParent,
                    ScopeOptions {
                        is_closure: false,
                        implies_strict_mode: false,
                    },
                );
            }

            JS_EXPRESSION_TEMPLATE_ROOT
            | JS_SVELTE_DECLARATION_ROOT
            | JS_SVELTE_AWAIT_BINDING_ROOT
            | JS_SVELTE_EACH_BINDING_ROOT
            | JS_SVELTE_LEGACY_CONST_ROOT
            | JS_SVELTE_SNIPPET_ROOT
            | JS_VUE_SLOT_PROPS_ROOT
            | JS_VUE_GENERIC_ROOT
            | JSX_SINGLE_TAG_ROOT => {
                self.push_scope(
                    node.text_trimmed_range(),
                    ScopeHoisting::DontHoistDeclarationsToParent,
                    ScopeOptions {
                        is_closure: false,
                        implies_strict_mode: false,
                    },
                );
            }

            JS_DIRECTIVE => {
                if JsDirective::unwrap_cast(node.clone())
                    .inner_string_text()
                    .is_ok_and(|diretcive| diretcive == "use strict")
                {
                    if let Some(scope) = self.scopes.last_mut() {
                        scope.is_in_strict_mode = true;
                    }
                    if node
                        .grand_parent()
                        .is_some_and(|grand_parent| grand_parent.kind() == JS_FUNCTION_BODY)
                    {
                        // Skip the scope of the function bopdy,
                        // and set `is_in_strict_mode` on the scope of the function declaration.
                        if let Some(scope) = self.scopes.iter_mut().rev().nth(1) {
                            scope.is_in_strict_mode = true;
                        }
                    }
                }
            }

            JS_CONSTRUCTOR_CLASS_MEMBER
            | JS_METHOD_CLASS_MEMBER
            | JS_GETTER_CLASS_MEMBER
            | JS_SETTER_CLASS_MEMBER => {
                self.push_scope(
                    node.text_trimmed_range(),
                    ScopeHoisting::DontHoistDeclarationsToParent,
                    ScopeOptions {
                        is_closure: true,
                        // classes are in strict mode
                        implies_strict_mode: true,
                    },
                );
            }

            JS_FUNCTION_DECLARATION
            | JS_FUNCTION_EXPRESSION
            | JS_ARROW_FUNCTION_EXPRESSION
            | JS_METHOD_OBJECT_MEMBER
            | JS_GETTER_OBJECT_MEMBER
            | JS_SETTER_OBJECT_MEMBER => {
                self.push_scope(
                    node.text_trimmed_range(),
                    ScopeHoisting::DontHoistDeclarationsToParent,
                    ScopeOptions {
                        is_closure: true,
                        implies_strict_mode: false,
                    },
                );
            }

            JS_FUNCTION_EXPORT_DEFAULT_DECLARATION => {
                self.push_scope(
                    node.text_trimmed_range(),
                    ScopeHoisting::DontHoistDeclarationsToParent,
                    ScopeOptions {
                        is_closure: true,
                        implies_strict_mode: false,
                    },
                );
            }

            JS_FUNCTION_BODY => {
                self.push_scope(
                    node.text_trimmed_range(),
                    ScopeHoisting::DontHoistDeclarationsToParent,
                    ScopeOptions {
                        is_closure: false,
                        implies_strict_mode: false,
                    },
                );
            }

            JS_CLASS_DECLARATION
            | JS_CLASS_EXPORT_DEFAULT_DECLARATION
            | JS_CLASS_EXPRESSION
            | JS_STATIC_INITIALIZATION_BLOCK_CLASS_MEMBER
            | TS_MODULE_DECLARATION
            | TS_ENUM_DECLARATION => {
                self.push_scope(
                    node.text_trimmed_range(),
                    ScopeHoisting::DontHoistDeclarationsToParent,
                    ScopeOptions {
                        is_closure: false,
                        // classes and TypeScript imply strict mode
                        implies_strict_mode: true,
                    },
                );
            }

            TS_EXTERNAL_MODULE_DECLARATION
            | TS_INTERFACE_DECLARATION
            | TS_TYPE_ALIAS_DECLARATION
            | TS_DECLARE_FUNCTION_DECLARATION
            | TS_DECLARE_FUNCTION_EXPORT_DEFAULT_DECLARATION
            | TS_CALL_SIGNATURE_TYPE_MEMBER
            | TS_CONSTRUCT_SIGNATURE_TYPE_MEMBER
            | TS_CONSTRUCTOR_SIGNATURE_CLASS_MEMBER
            | TS_METHOD_SIGNATURE_CLASS_MEMBER
            | TS_METHOD_SIGNATURE_TYPE_MEMBER
            | TS_GETTER_SIGNATURE_CLASS_MEMBER
            | TS_SETTER_SIGNATURE_CLASS_MEMBER
            | TS_INDEX_SIGNATURE_CLASS_MEMBER
            | TS_INDEX_SIGNATURE_TYPE_MEMBER => {
                self.is_ambient_context = true;
                self.push_scope(
                    node.text_trimmed_range(),
                    ScopeHoisting::DontHoistDeclarationsToParent,
                    ScopeOptions {
                        is_closure: false,
                        // classes and TypeScript imply strict mode
                        implies_strict_mode: true,
                    },
                );
            }

            JS_BLOCK_STATEMENT | JS_FOR_STATEMENT | JS_FOR_OF_STATEMENT | JS_FOR_IN_STATEMENT
            | JS_SWITCH_STATEMENT | JS_CATCH_CLAUSE => {
                self.push_scope(
                    node.text_trimmed_range(),
                    ScopeHoisting::HoistDeclarationsToParent,
                    ScopeOptions::default(),
                );
            }

            _ => {
                if let Some(node) = AnyTsType::cast_ref(node) {
                    self.is_ambient_context = true;
                    self.enter_any_type(&node);
                }
            }
        }
    }

    fn enter_any_type(&mut self, node: &AnyTsType) {
        if node.in_conditional_true_type() {
            self.push_scope(
                node.syntax().text_trimmed_range(),
                ScopeHoisting::DontHoistDeclarationsToParent,
                ScopeOptions {
                    is_closure: false,
                    // TypeScript implies strict mode
                    implies_strict_mode: true,
                },
            );
            self.push_infers_in_scope();
            return;
        }
        let node = node.syntax();
        if matches!(
            node.kind(),
            JsSyntaxKind::TS_CONSTRUCTOR_TYPE
                | JsSyntaxKind::TS_FUNCTION_TYPE
                | JsSyntaxKind::TS_MAPPED_TYPE
        ) {
            self.push_scope(
                node.text_trimmed_range(),
                ScopeHoisting::DontHoistDeclarationsToParent,
                ScopeOptions {
                    is_closure: false,
                    // TypeScript implies strict mode
                    implies_strict_mode: true,
                },
            );
        }
    }

    fn enter_identifier_binding(&mut self, node: &AnyJsIdentifierBinding) {
        let mut hoisted_scope_id = None;
        let mut declaration_kind = JsDeclarationKind::Unknown;
        let is_exported = if let Ok(name_token) = node.name_token() {
            let name = crate::identifier_name(name_token.token_text_trimmed());
            if let Some(declaration) = node.declaration() {
                let info = BindingInfo::new(
                    name_token.text_trimmed_range().start(),
                    declaration.syntax().kind(),
                );
                let is_exported = declaration.export().is_some();
                match declaration {
                    AnyJsBindingDeclaration::JsArrayBindingPatternElement(_)
                    | AnyJsBindingDeclaration::JsArrayBindingPatternRestElement(_)
                    | AnyJsBindingDeclaration::JsObjectBindingPatternProperty(_)
                    | AnyJsBindingDeclaration::JsObjectBindingPatternRest(_)
                    | AnyJsBindingDeclaration::JsObjectBindingPatternShorthandProperty(_) => {
                        if let Some(AnyJsBindingDeclaration::JsVariableDeclarator(declarator)) =
                            declaration.parent_binding_pattern_declaration()
                            && declarator.declaration().is_some_and(|x| x.is_var())
                        {
                            hoisted_scope_id = self.scope_index_to_hoist_declarations(0);
                            declaration_kind = JsDeclarationKind::HoistedValue;
                        } else {
                            // Binding pattern inside let/const/using — use from_node to
                            // determine the exact kind from the parent declarator.
                            declaration_kind = JsDeclarationKind::from_node(node.syntax());
                        }
                        self.push_binding(hoisted_scope_id, BindingName::Value(name), info);
                    }
                    AnyJsBindingDeclaration::JsVariableDeclarator(declarator) => {
                        if declarator.declaration().is_some_and(|x| x.is_var()) {
                            hoisted_scope_id = self.scope_index_to_hoist_declarations(0);
                            declaration_kind = JsDeclarationKind::HoistedValue;
                        } else {
                            declaration_kind = JsDeclarationKind::from_node(node.syntax());
                        }
                        self.push_binding(hoisted_scope_id, BindingName::Value(name), info);
                    }
                    AnyJsBindingDeclaration::JsFunctionDeclaration(_) => {
                        declaration_kind = JsDeclarationKind::Function;
                        let is_in_strict_mode = self
                            .scopes
                            .last()
                            .is_some_and(|scope| scope.is_in_strict_mode);
                        hoisted_scope_id = if !is_in_strict_mode {
                            self.scope_index_to_hoist_declarations(1)
                        } else {
                            self.scopes.iter().rev().nth(1).map(|scope| scope.scope_id)
                        };
                        self.push_binding(hoisted_scope_id, BindingName::Value(name), info);
                    }
                    AnyJsBindingDeclaration::TsDeclareFunctionDeclaration(_) => {
                        declaration_kind = JsDeclarationKind::Function;
                        hoisted_scope_id = self.scope_index_to_hoist_declarations(1);
                        self.push_binding(hoisted_scope_id, BindingName::Value(name), info);
                    }
                    AnyJsBindingDeclaration::TsDeclareFunctionExportDefaultDeclaration(_)
                    | AnyJsBindingDeclaration::JsFunctionExportDefaultDeclaration(_) => {
                        declaration_kind = JsDeclarationKind::HoistedValue;
                        hoisted_scope_id = self.scope_index_to_hoist_declarations(1);
                        self.push_binding(hoisted_scope_id, BindingName::Value(name), info);
                    }
                    AnyJsBindingDeclaration::TsEnumMember(_) => {
                        declaration_kind = JsDeclarationKind::Enum;
                        let name = if name_token.kind() == JS_STRING_LITERAL {
                            inner_string_text(&name_token).into()
                        } else {
                            name
                        };
                        self.push_binding(None, BindingName::Value(name.clone()), info.clone());
                        self.push_binding(None, BindingName::Type(name), info);
                    }
                    AnyJsBindingDeclaration::JsClassExpression(_) => {
                        declaration_kind = JsDeclarationKind::Class;
                        self.push_binding(None, BindingName::Value(name.clone()), info.clone());
                        self.push_binding(None, BindingName::Type(name), info);
                    }
                    AnyJsBindingDeclaration::JsFunctionExpression(_) => {
                        declaration_kind = JsDeclarationKind::HoistedValue;
                        self.push_binding(None, BindingName::Value(name.clone()), info.clone());
                        self.push_binding(None, BindingName::Type(name), info);
                    }
                    AnyJsBindingDeclaration::JsClassDeclaration(_)
                    | AnyJsBindingDeclaration::JsClassExportDefaultDeclaration(_) => {
                        declaration_kind = JsDeclarationKind::Class;
                        // These declarations have their own scope.
                        // Thus we need to hoist the declaration to the parent scope.
                        hoisted_scope_id = self
                            .scopes
                            .get(self.scopes.len() - 2)
                            .map(|scope| scope.scope_id);
                        self.push_binding(
                            hoisted_scope_id,
                            BindingName::Value(name.clone()),
                            info.clone(),
                        );
                        self.push_binding(hoisted_scope_id, BindingName::Type(name), info);
                    }
                    AnyJsBindingDeclaration::TsEnumDeclaration(_) => {
                        declaration_kind = JsDeclarationKind::Enum;
                        // These declarations have their own scope.
                        // Thus we need to hoist the declaration to the parent scope.
                        hoisted_scope_id = self
                            .scopes
                            .get(self.scopes.len() - 2)
                            .map(|scope| scope.scope_id);
                        self.push_binding(
                            hoisted_scope_id,
                            BindingName::Value(name.clone()),
                            info.clone(),
                        );
                        self.push_binding(hoisted_scope_id, BindingName::Type(name), info);
                    }
                    AnyJsBindingDeclaration::TsInterfaceDeclaration(_) => {
                        declaration_kind = JsDeclarationKind::Interface;
                        // These declarations have their own scope.
                        // Thus we need to hoist the declaration to the parent scope.
                        hoisted_scope_id = self
                            .scopes
                            .get(self.scopes.len() - 2)
                            .map(|scope| scope.scope_id);
                        self.push_binding(hoisted_scope_id, BindingName::Type(name), info);
                    }
                    AnyJsBindingDeclaration::TsTypeAliasDeclaration(_) => {
                        declaration_kind = JsDeclarationKind::Type;
                        // These declarations have their own scope.
                        // Thus we need to hoist the declaration to the parent scope.
                        hoisted_scope_id = self
                            .scopes
                            .get(self.scopes.len() - 2)
                            .map(|scope| scope.scope_id);
                        self.push_binding(hoisted_scope_id, BindingName::Type(name), info);
                    }
                    AnyJsBindingDeclaration::TsExternalModuleDeclaration(_) => {
                        declaration_kind = JsDeclarationKind::Module;
                        // This declaration has its own scope.
                        // Thus we need to hoist the declaration to the parent scope.
                        hoisted_scope_id = self
                            .scopes
                            .get(self.scopes.len() - 2)
                            .map(|scope| scope.scope_id);
                        self.push_binding(hoisted_scope_id, BindingName::Value(name), info);
                    }
                    AnyJsBindingDeclaration::TsModuleDeclaration(ref decl) => {
                        declaration_kind = if decl
                            .module_or_namespace()
                            .is_ok_and(|token| token.text_trimmed() == "namespace")
                        {
                            JsDeclarationKind::Namespace
                        } else {
                            JsDeclarationKind::Module
                        };
                        // This declaration has its own scope.
                        // Thus we need to hoist the declaration to the parent scope.
                        hoisted_scope_id = self
                            .scopes
                            .get(self.scopes.len() - 2)
                            .map(|scope| scope.scope_id);
                        self.push_binding(hoisted_scope_id, BindingName::Value(name), info);
                    }
                    AnyJsBindingDeclaration::TsMappedType(_) => {
                        declaration_kind = JsDeclarationKind::Generic;
                        self.push_binding(None, BindingName::Type(name), info);
                    }
                    AnyJsBindingDeclaration::TsTypeParameter(_) => {
                        declaration_kind = JsDeclarationKind::Generic;
                        self.push_binding(None, BindingName::Type(name), info);
                    }
                    AnyJsBindingDeclaration::TsImportEqualsDeclaration(ref ts_decl) => {
                        declaration_kind = if ts_decl.type_token().is_some() {
                            JsDeclarationKind::ImportType
                        } else {
                            JsDeclarationKind::Import
                        };
                        if ts_decl.type_token().is_none() {
                            self.push_binding(None, BindingName::Value(name.clone()), info.clone());
                        }
                        self.push_binding(None, BindingName::Type(name), info);
                    }
                    AnyJsBindingDeclaration::JsDefaultImportSpecifier(_) => {
                        let type_token = declaration
                            .parent::<AnyJsImportClause>()
                            .and_then(|clause| clause.type_token());
                        declaration_kind = if type_token.is_some() {
                            JsDeclarationKind::ImportType
                        } else {
                            JsDeclarationKind::Import
                        };
                        if type_token.is_none() {
                            self.push_binding(None, BindingName::Value(name.clone()), info.clone());
                        }
                        self.push_binding(None, BindingName::Type(name), info);
                    }
                    AnyJsBindingDeclaration::JsNamespaceImportSpecifier(_) => {
                        let type_token = declaration
                            .parent::<AnyJsImportClause>()
                            .and_then(|clause| clause.type_token());
                        declaration_kind = if type_token.is_some() {
                            JsDeclarationKind::ImportType
                        } else {
                            JsDeclarationKind::Import
                        };
                        if type_token.is_none() {
                            self.push_binding(None, BindingName::Value(name.clone()), info.clone());
                            self.push_binding(None, BindingName::Type(name.clone()), info.clone());
                        } else {
                            self.push_binding(None, BindingName::Type(name), info);
                        }
                    }
                    AnyJsBindingDeclaration::JsBogusNamedImportSpecifier(_)
                    | AnyJsBindingDeclaration::JsShorthandNamedImportSpecifier(_)
                    | AnyJsBindingDeclaration::JsNamedImportSpecifier(_) => {
                        let specifier =
                            AnyJsNamedImportSpecifier::unwrap_cast(declaration.into_syntax());
                        let imports_only_types = specifier.imports_only_types();
                        declaration_kind = if imports_only_types {
                            JsDeclarationKind::ImportType
                        } else {
                            JsDeclarationKind::Import
                        };
                        if !imports_only_types {
                            self.push_binding(None, BindingName::Value(name.clone()), info.clone());
                        }
                        self.push_binding(None, BindingName::Type(name), info);
                    }
                    AnyJsBindingDeclaration::JsArrowFunctionExpression(_)
                    | AnyJsBindingDeclaration::JsBogusParameter(_)
                    | AnyJsBindingDeclaration::JsFormalParameter(_)
                    | AnyJsBindingDeclaration::JsRestParameter(_)
                    | AnyJsBindingDeclaration::TsIndexSignatureParameter(_)
                    | AnyJsBindingDeclaration::TsPropertyParameter(_)
                    | AnyJsBindingDeclaration::JsCatchDeclaration(_) => {
                        declaration_kind = JsDeclarationKind::Value;
                        self.push_binding(None, BindingName::Value(name), info);
                    }
                    AnyJsBindingDeclaration::TsInferType(_) => {
                        // Delay the declaration of parameter types that are inferred.
                        // Their scope corresponds to the true branch of the conditional type.
                        self.infers
                            .push(TsTypeParameterName::unwrap_cast(node.syntax().clone()));
                        return;
                    }
                }
                is_exported
            } else {
                // Handle identifiers in bogus nodes
                let info = BindingInfo::new(
                    name_token.text_trimmed_range().start(),
                    node.syntax().kind(),
                );
                self.push_binding(None, BindingName::Value(name), info);
                false
            }
        } else {
            // The binding has a bogus name
            false
        };
        let scope_id = self.current_scope_mut().scope_id;
        let range = node.syntax().text_trimmed_range();
        self.stash.push_back(SemanticEvent::DeclarationFound {
            scope_id,
            hoisted_scope_id,
            range,
            declaration_kind,
        });
        if is_exported {
            self.stash.push_back(SemanticEvent::Export {
                range,
                declaration_at: range.start(),
            });
        }
    }

    fn enter_identifier_reference(&mut self, node: AnyJsIdentifierReference) {
        let range = node.syntax().text_trimmed_range();
        let Ok(name_token) = node.value_token() else {
            return;
        };
        let name = crate::identifier_name(name_token.token_text_trimmed());
        match node {
            AnyJsIdentifierReference::JsReferenceIdentifier(node) => {
                let Some(parent) = node.syntax().parent() else {
                    self.push_reference(
                        BindingName::Value(name),
                        if self.is_ambient_context {
                            Reference::AmbientRead(range)
                        } else {
                            Reference::Read(range)
                        },
                    );
                    return;
                };
                match parent.kind() {
                    JS_EXPORT_NAMED_SHORTHAND_SPECIFIER | JS_EXPORT_NAMED_SPECIFIER => {
                        self.push_reference(
                            BindingName::Value(name.clone()),
                            Reference::Export(range),
                        );
                        self.push_reference(BindingName::Type(name), Reference::Export(range));
                    }
                    JS_IDENTIFIER_EXPRESSION => {
                        let Some(grand_parent) = parent.parent() else {
                            self.push_reference(
                                BindingName::Value(name),
                                if self.is_ambient_context {
                                    Reference::AmbientRead(range)
                                } else {
                                    Reference::Read(range)
                                },
                            );
                            return;
                        };
                        match grand_parent.kind() {
                            JS_EXPORT_DEFAULT_EXPRESSION_CLAUSE | TS_EXPORT_ASSIGNMENT_CLAUSE => {
                                self.push_reference(
                                    BindingName::Value(name.clone()),
                                    Reference::Export(range),
                                );
                                self.push_reference(
                                    BindingName::Type(name),
                                    Reference::Export(range),
                                );
                            }
                            JS_COMPUTED_MEMBER_NAME
                                if matches!(
                                    grand_parent.parent().kind(),
                                    Some(
                                        TS_PROPERTY_SIGNATURE_CLASS_MEMBER
                                            | TS_INITIALIZED_PROPERTY_SIGNATURE_CLASS_MEMBER
                                    )
                                ) =>
                            {
                                self.push_reference(
                                    BindingName::Value(name),
                                    Reference::AmbientRead(range),
                                );
                            }
                            _ => {
                                self.push_reference(
                                    BindingName::Value(name.clone()),
                                    if self.is_ambient_context {
                                        Reference::AmbientRead(range)
                                    } else {
                                        Reference::Read(range)
                                    },
                                );
                            }
                        }
                    }
                    _ => {
                        if name.text() == "this" {
                            // Ignore `this` in typeof position. e.g. `typeof this.prop`.
                            return;
                        }
                        match parent
                            .ancestors()
                            .find(|x| x.kind() != TS_QUALIFIED_NAME)
                            .kind()
                        {
                            Some(TS_REFERENCE_TYPE) => {
                                if matches!(parent.kind(), TS_QUALIFIED_NAME) {
                                    self.push_reference(
                                        BindingName::Value(name),
                                        Reference::AmbientRead(range),
                                    )
                                } else {
                                    self.push_reference(
                                        BindingName::Type(name),
                                        Reference::Read(range),
                                    );
                                }
                            }
                            // Ignore binding `<X>` from `import().<X>`.
                            Some(TS_IMPORT_TYPE_QUALIFIER) => {}
                            Some(TS_TYPEOF_TYPE) => {
                                // A `typeof` type expression refers a value.
                                // It can also refer to an imported value as a type.
                                // We handle this particular case in `pop_scope` (unresolved reference)
                                self.push_reference(
                                    BindingName::Value(name.clone()),
                                    Reference::AmbientRead(range),
                                );
                            }
                            _ => {
                                self.push_reference(
                                    BindingName::Value(name),
                                    Reference::Read(range),
                                );
                            }
                        };
                    }
                }
            }
            AnyJsIdentifierReference::JsxReferenceIdentifier(_) => {
                if name.text() == "this" {
                    // Ignore `this` in JSX. e.g. `<this.foo />`.
                    return;
                }
                self.push_reference(BindingName::Value(name), Reference::Read(range));
            }
            AnyJsIdentifierReference::JsIdentifierAssignment(_) => {
                self.push_reference(BindingName::Value(name), Reference::Write(range));
            }
        }
    }

    /// See [SemanticEvent] for a more detailed description
    /// of which ```SyntaxNode``` generates which events.
    #[inline]
    pub fn leave(&mut self, node: &JsSyntaxNode) {
        match node.kind() {
            TS_DECLARE_STATEMENT | TS_EXPORT_DECLARE_CLAUSE => {
                if let Some(current_scope) = self.scopes.last() {
                    self.is_ambient_context = current_scope.is_ambient;
                }
            }
            JS_MODULE
            | JS_SCRIPT
            | JS_EXPRESSION_TEMPLATE_ROOT
            | JS_SVELTE_DECLARATION_ROOT
            | JS_SVELTE_AWAIT_BINDING_ROOT
            | JS_SVELTE_EACH_BINDING_ROOT
            | JS_SVELTE_LEGACY_CONST_ROOT
            | JS_SVELTE_SNIPPET_ROOT
            | JS_VUE_SLOT_PROPS_ROOT
            | JS_VUE_GENERIC_ROOT
            | JSX_SINGLE_TAG_ROOT
            | TS_DECLARATION_MODULE
            | JS_FUNCTION_DECLARATION
            | JS_FUNCTION_EXPORT_DEFAULT_DECLARATION
            | JS_FUNCTION_EXPRESSION
            | JS_ARROW_FUNCTION_EXPRESSION
            | JS_CLASS_DECLARATION
            | JS_CLASS_EXPORT_DEFAULT_DECLARATION
            | JS_CLASS_EXPRESSION
            | JS_CONSTRUCTOR_CLASS_MEMBER
            | JS_METHOD_CLASS_MEMBER
            | JS_GETTER_CLASS_MEMBER
            | JS_SETTER_CLASS_MEMBER
            | JS_METHOD_OBJECT_MEMBER
            | JS_GETTER_OBJECT_MEMBER
            | JS_SETTER_OBJECT_MEMBER
            | JS_FUNCTION_BODY
            | JS_BLOCK_STATEMENT
            | JS_FOR_STATEMENT
            | JS_FOR_OF_STATEMENT
            | JS_FOR_IN_STATEMENT
            | JS_SWITCH_STATEMENT
            | JS_CATCH_CLAUSE
            | JS_STATIC_INITIALIZATION_BLOCK_CLASS_MEMBER
            | TS_DECLARE_FUNCTION_DECLARATION
            | TS_DECLARE_FUNCTION_EXPORT_DEFAULT_DECLARATION
            | TS_CALL_SIGNATURE_TYPE_MEMBER
            | TS_CONSTRUCT_SIGNATURE_TYPE_MEMBER
            | TS_CONSTRUCTOR_SIGNATURE_CLASS_MEMBER
            | TS_METHOD_SIGNATURE_CLASS_MEMBER
            | TS_METHOD_SIGNATURE_TYPE_MEMBER
            | TS_GETTER_SIGNATURE_CLASS_MEMBER
            | TS_SETTER_SIGNATURE_CLASS_MEMBER
            | TS_INDEX_SIGNATURE_CLASS_MEMBER
            | TS_INDEX_SIGNATURE_TYPE_MEMBER
            | TS_INTERFACE_DECLARATION
            | TS_ENUM_DECLARATION
            | TS_TYPE_ALIAS_DECLARATION
            | TS_MODULE_DECLARATION
            | TS_EXTERNAL_MODULE_DECLARATION => {
                self.pop_scope(node.text_trimmed_range());
                if let Some(current_scope) = self.scopes.last() {
                    self.is_ambient_context = current_scope.is_ambient;
                }
            }
            _ => {
                if let Some(node) = AnyTsType::cast_ref(node) {
                    self.leave_any_type(&node);
                    if let Some(current_scope) = self.scopes.last() {
                        self.is_ambient_context = current_scope.is_ambient;
                    }
                }
            }
        }
    }

    fn leave_any_type(&mut self, node: &AnyTsType) {
        if node.in_conditional_true_type() {
            self.pop_scope(node.syntax().text_trimmed_range());
            return;
        }
        let node = node.syntax();
        if matches!(
            node.kind(),
            JsSyntaxKind::TS_CONSTRUCTOR_TYPE
                | JsSyntaxKind::TS_FUNCTION_TYPE
                | JsSyntaxKind::TS_MAPPED_TYPE
        ) {
            self.pop_scope(node.text_trimmed_range());
        }
        // FALLBACK
        // If the conditional type has a bogus true type,
        // then infer declarations was never pushed into any scope.
        // To ensure that every declaration has a binding,
        // we bind the declaration directly in the scope of the conditional type.
        if matches!(node.kind(), JsSyntaxKind::TS_CONDITIONAL_TYPE) && !self.infers.is_empty() {
            self.push_infers_in_scope()
        }
    }

    /// Return any previous extracted [SemanticEvent].
    #[inline]
    pub fn pop(&mut self) -> Option<SemanticEvent> {
        self.stash.pop_front()
    }

    pub fn set_flavor(&mut self, flavor: SemanticFlavor) {
        self.flavor = flavor;
    }

    fn maybe_svelte_store_dereference_binding_name(
        &self,
        name: &BindingName,
    ) -> Option<BindingName> {
        let BindingName::Value(name) = name else {
            return None;
        };
        if self.flavor != SemanticFlavor::Svelte {
            return None;
        }
        let store_name = self.flavor.store_reference_name(name.text())?;
        Some(BindingName::Value(store_name.to_string().into()))
    }

    fn push_infers_in_scope(&mut self) {
        let infers = mem::take(&mut self.infers);
        for infer in infers {
            if let Ok(name_token) = infer.ident_token() {
                let name = crate::identifier_name(name_token.token_text_trimmed());
                let name_range = name_token.text_trimmed_range();
                let binding_info =
                    BindingInfo::new(name_range.start(), JsSyntaxKind::TS_INFER_TYPE);
                self.push_binding(None, BindingName::Type(name), binding_info);
                let scope_id = self.current_scope_mut().scope_id;
                self.stash.push_back(SemanticEvent::DeclarationFound {
                    scope_id,
                    hoisted_scope_id: None,
                    range: name_range,
                    declaration_kind: JsDeclarationKind::Generic,
                });
            }
        }
    }

    fn push_scope(&mut self, range: TextRange, hoisting: ScopeHoisting, options: ScopeOptions) {
        let scope_id = ScopeId::new(self.scope_count);
        self.scope_count += 1;
        self.stash.push_back(SemanticEvent::ScopeStarted {
            range,
            parent_scope_id: self.scopes.iter().last().map(|x| x.scope_id),
            is_closure: options.is_closure,
        });
        self.scopes.push(Scope {
            scope_id,
            bindings: vec![],
            references: FxHashMap::default(),
            shadowed: vec![],
            hoisting,
            is_in_strict_mode: options.implies_strict_mode
                || self
                    .scopes
                    .last()
                    .is_some_and(|scope| scope.is_in_strict_mode),
            is_ambient: self.is_ambient_context,
        });
    }

    /// When a scope dies we do the following:
    /// 1 - Match all references and declarations;
    /// 2 - Unmatched references are promoted to its parent scope or become [UnresolvedReference] events;
    /// 3 - All declarations of this scope are removed;
    /// 4 - All shadowed declarations are restored.
    fn pop_scope(&mut self, scope_range: TextRange) {
        debug_assert!(!self.scopes.is_empty());
        let scope = self.scopes.pop().unwrap();
        let scope_id = scope.scope_id;

        // Bind references to declarations
        for (name, mut references) in scope.references {
            if let Some(info) = self.bindings.get(&name).cloned() {
                self.resolve_references_in_scope(name, references, &info, scope_id);
                continue;
            }

            if let Some(info) = self.bindings.get(&name.clone().dual()).cloned() {
                self.resolve_references_in_dual_scope(name, references, &info);
                continue;
            }

            let fallback_name = self.maybe_svelte_store_dereference_binding_name(&name);
            if let Some(fallback_name) = fallback_name {
                // `$store = ...` updates the store value in Svelte; it is not a write to the
                // backing `store` binding, so treat fallback writes as reads.
                normalize_svelte_store_write_references(&mut references);

                if let Some(info) = self.bindings.get(&fallback_name).cloned() {
                    self.resolve_references_in_scope(fallback_name, references, &info, scope_id);
                    continue;
                }

                if let Some(info) = self.bindings.get(&fallback_name.clone().dual()).cloned() {
                    self.resolve_references_in_dual_scope(fallback_name, references, &info);
                    continue;
                }

                if let Some(parent) = self.scopes.last_mut() {
                    let parent_references = parent.references.entry(fallback_name).or_default();
                    parent_references.append(&mut references);
                } else {
                    for reference in references {
                        self.stash.push_back(SemanticEvent::UnresolvedReference {
                            is_read: !reference.is_write(),
                            range: reference.range(),
                        });
                    }
                }
                continue;
            }

            if let Some(parent) = self.scopes.last_mut() {
                let parent_references = parent.references.entry(name).or_default();
                parent_references.append(&mut references);
            } else {
                for reference in references {
                    self.stash.push_back(SemanticEvent::UnresolvedReference {
                        is_read: !reference.is_write(),
                        range: reference.range(),
                    });
                }
            }
        }

        // Remove all bindings declared in this scope
        for binding in scope.bindings {
            self.bindings.remove(&binding);
        }

        // Restore shadowed bindings
        self.bindings.extend(scope.shadowed);

        self.stash
            .push_back(SemanticEvent::ScopeEnded { range: scope_range });
    }

    fn current_scope_mut(&mut self) -> &mut Scope {
        // We should at least have the global scope
        debug_assert!(!self.scopes.is_empty());
        self.scopes.last_mut().unwrap()
    }

    fn resolve_references_in_scope(
        &mut self,
        name: BindingName,
        references: Vec<Reference>,
        info: &BindingInfo,
        scope_id: ScopeId,
    ) {
        let declaration_at = info.range_start;
        for reference in references {
            let declaration_before_reference = declaration_at < reference.range().start();
            let event = match reference {
                Reference::Export(range) => {
                    self.stash.push_back(SemanticEvent::Export {
                        range,
                        declaration_at,
                    });
                    if declaration_before_reference {
                        SemanticEvent::Read {
                            range,
                            declaration_at,
                            scope_id,
                        }
                    } else {
                        SemanticEvent::HoistedRead {
                            range,
                            declaration_at,
                            scope_id,
                        }
                    }
                }
                reference @ (Reference::Read(_) | Reference::AmbientRead(_)) => {
                    if info.declaration_kind == JsSyntaxKind::JS_NAMESPACE_IMPORT_SPECIFIER
                        && matches!(&name, BindingName::Type(_))
                    {
                        // An import namespace imported as a type can only be
                        // used in a qualified name, e.g `Namespace.Type`.
                        // Thus, the reference is unresolved.
                        // Note that we don't need to forward the reference in a parent scope,
                        // because an import namespace is already in the root scope.
                        // TODO(semantic-invalid-namespace-type-ref): Split semantic events for
                        // invalid namespace-type references from usage tracking. We currently
                        // emit both unresolved and read events so `noUndeclaredVariables` and
                        // `noUnusedImports` stay consistent.
                        self.stash.push_back(SemanticEvent::UnresolvedReference {
                            is_read: !reference.is_write(),
                            range: reference.range(),
                        });
                    }
                    // A value binding can shadow a type-only import with the same name.
                    // Promote ambient reads so the parent scope can resolve the type binding.
                    // Only do this when the dual binding is imported; otherwise `typeof a`
                    // should keep resolving to the local value binding (#9519).
                    if reference.is_ambient_read()
                        && !info.is_imported()
                        && self
                            .bindings
                            .get(&name.clone().dual())
                            .is_some_and(|dual| dual.is_imported())
                        && let Some(parent) = self.scopes.last_mut()
                    {
                        let parent_references = parent.references.entry(name.clone()).or_default();
                        parent_references.push(Reference::AmbientRead(reference.range()));
                        continue;
                    }
                    if declaration_before_reference {
                        SemanticEvent::Read {
                            range: reference.range(),
                            declaration_at,
                            scope_id,
                        }
                    } else {
                        SemanticEvent::HoistedRead {
                            range: reference.range(),
                            declaration_at,
                            scope_id,
                        }
                    }
                }
                Reference::Write(range) => {
                    if declaration_before_reference {
                        SemanticEvent::Write {
                            range,
                            declaration_at,
                            scope_id,
                        }
                    } else {
                        SemanticEvent::HoistedWrite {
                            range,
                            declaration_at,
                            scope_id,
                        }
                    }
                }
            };
            self.stash.push_back(event);
        }
    }

    fn resolve_references_in_dual_scope(
        &mut self,
        name: BindingName,
        references: Vec<Reference>,
        info: &BindingInfo,
    ) {
        let mut parent_references = self
            .scopes
            .last_mut()
            .map(|parent| parent.references.entry(name.clone()).or_default());
        let is_dual_imported = info.is_imported();
        for reference in references {
            match reference {
                Reference::Export(_) => {
                    // An export can export both a value and a type.
                    // If a dual binding exists, then it exports the dual binding.
                }
                Reference::AmbientRead(range) if is_dual_imported => {
                    // An ambient read can only read a value,
                    // but also an imported value as a type (with the `type` modifier)
                    let declaration_before_reference = info.range_start < reference.range().start();
                    let event = if declaration_before_reference {
                        SemanticEvent::Read {
                            range,
                            declaration_at: info.range_start,
                            scope_id: ScopeId::new(0),
                        }
                    } else {
                        SemanticEvent::HoistedRead {
                            range,
                            declaration_at: info.range_start,
                            scope_id: ScopeId::new(0),
                        }
                    };
                    self.stash.push_back(event);
                }
                reference => {
                    if let Some(parent_references) = &mut parent_references {
                        parent_references.push(reference);
                    } else {
                        self.stash.push_back(SemanticEvent::UnresolvedReference {
                            is_read: !reference.is_write(),
                            range: reference.range(),
                        });
                    }
                }
            }
        }
    }

    /// Finds the scope where declarations that are hoisted will be declared at.
    /// For example:
    ///
    /// ```js
    /// function f() {
    ///     if (true) {
    ///         var a;
    ///     }
    /// }
    /// ```
    ///
    /// `a` declaration will be hoisted to the scope of
    /// function `f`.
    ///
    /// This method when called inside the `f` scope will return
    /// the `f` scope index.
    fn scope_index_to_hoist_declarations(&mut self, skip: u32) -> Option<ScopeId> {
        debug_assert!(self.scopes.len() > (skip as usize));
        // We should at least have the global scope
        // that do not hoist
        debug_assert!(matches!(
            self.scopes[0].hoisting,
            ScopeHoisting::DontHoistDeclarationsToParent
        ));
        self.scopes
            .iter()
            .rev()
            .skip(skip as usize)
            .find(|scope| scope.hoisting == ScopeHoisting::DontHoistDeclarationsToParent)
            .map(|x| x.scope_id)
            .filter(|scope_id| self.current_scope_mut().scope_id != *scope_id)
    }

    /// Push `binding` into the hoisted scope if it exists, or into the current scope.
    fn push_binding(
        &mut self,
        hoisted_scope_id: Option<ScopeId>,
        binding_name: BindingName,
        binding_info: BindingInfo,
    ) {
        let current_scope_id = self.current_scope_mut().scope_id;
        let binding_scope_id = hoisted_scope_id.unwrap_or(current_scope_id);
        let scope = self
            .scopes
            .iter_mut()
            .rev()
            .find(|s| s.scope_id == binding_scope_id);
        // A scope will always be found
        debug_assert!(scope.is_some());
        let scope = scope.unwrap();

        // insert this name into the list of available names
        // and save shadowed names to be used later
        if let Some(shadowed) = self.bindings.insert(binding_name.clone(), binding_info) {
            scope.shadowed.push((binding_name.clone(), shadowed));
        }
        scope.bindings.push(binding_name);
    }

    /// Push the reference `reference` of the binding `binding_name` into the current scope.
    fn push_reference(&mut self, binding_name: BindingName, reference: Reference) {
        self.current_scope_mut()
            .references
            .entry(binding_name)
            .or_default()
            .push(reference);
    }
}

/// In Svelte fallback resolution, convert `$store = ...` references into reads of `store`.
/// This keeps write-sensitive rules from treating auto-subscription updates as binding writes.
fn normalize_svelte_store_write_references(references: &mut [Reference]) {
    for reference in references {
        if let Reference::Write(range) = reference {
            *reference = Reference::Read(*range);
        }
    }
}

/// Extracts [SemanticEvent] from [SyntaxNode].
/// See [semantic_events] how to create this iterator.
struct SemanticEventIterator {
    iter: Preorder<JsLanguage>,
    extractor: SemanticEventExtractor,
}

impl Iterator for SemanticEventIterator {
    type Item = SemanticEvent;

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            if let Some(e) = self.extractor.pop() {
                break Some(e);
            } else {
                use biome_js_syntax::WalkEvent::*;
                match self.iter.next() {
                    Some(Enter(node)) => {
                        self.extractor.enter(&node);
                    }
                    Some(Leave(node)) => {
                        self.extractor.leave(&node);
                    }
                    None => {
                        if let Some(e) = self.extractor.pop() {
                            break Some(e);
                        } else {
                            // Check that every scope was pop.
                            debug_assert!(self.extractor.scopes.is_empty());
                            break None;
                        }
                    }
                }
            }
        }
    }
}

/// Extracts [SemanticEvent] from [JsSyntaxNode].
///
/// For a way to extract [SemanticEvent] which gives more control see [SemanticEventExtractor].
///
/// ```rust
/// use biome_js_parser::*;
/// use biome_js_syntax::*;
/// use biome_js_semantic::*;
/// use biome_languages::JsFileSource;
/// let tree = parse("let a = 1", JsFileSource::js_script(), JsParserOptions::default());
/// for e in semantic_events(tree.syntax()) {
///     dbg!(e);
/// }
/// ```
pub fn semantic_events(root: JsSyntaxNode) -> impl IntoIterator<Item = SemanticEvent> {
    SemanticEventIterator {
        iter: root.preorder(),
        extractor: SemanticEventExtractor::default(),
    }
}
