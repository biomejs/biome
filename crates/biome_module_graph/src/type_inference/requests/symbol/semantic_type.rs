//! Opt-in type navigation. Only the structural view normalizes away handles.

use super::{
    Navigation, Sealed, Symbol, SymbolKey, TypeInferenceCodeReference, TypeInferenceRequest,
    TypeInferenceRequestContext, TypeInferenceRequestMetadata, TypeInferenceRequestOrigin,
};
use crate::db::queries::{TypeSubstitutionInput, substitute_types};
use crate::{ModuleInfo, module_for_key};
use biome_js_type_info::{InferredType, TypeId, interned_types::TypeData};
use biome_rowan::{Text, TextRange};

/// A type that can be queried for further properties without a source expression.
///
/// Keep this view while navigating. The normalized view returned by
/// [Self::inferred] may be shared by unrelated declarations.
#[derive(Clone, Copy)]
pub struct SemanticType<'db> {
    navigation: Navigation<'db>,
    ty: TypeData<'db>,
    captured: Option<TypeSubstitutionInput<'db>>,
}

impl<'db> SemanticType<'db> {
    /// Returns the ordinary normalized type for structural checks.
    pub fn inferred(self) -> InferredType<'db> {
        let ty = self.navigation.request(NormalizeRequest(self));
        InferredType::new(self.navigation.db, ty)
    }

    /// Returns the named declaration of this type or its instance target.
    /// Anonymous, compound and library types may have no symbol.
    pub fn symbol(self) -> Option<Symbol<'db>> {
        self.navigation.request(super::SymbolRequest {
            origin: self.navigation.origin,
            lookup: super::Lookup::Type(self.ty),
        })
    }

    /// Resolves the return of one unambiguous callable. Overload sets and
    /// predicates require more context and yield `None`.
    pub fn return_type(self) -> Option<Self> {
        self.navigation.request(SemanticTypeRequest {
            origin: self.navigation.origin,
            source: Source::Return(self),
        })
    }

    /// Selects the property and its instantiated type in the same lookup.
    /// Returns `None` when inference cannot supply a member type.
    pub fn property(self, name: &str) -> Option<Property<'db>> {
        self.navigation.request(PropertyRequest {
            receiver: self,
            name,
        })
    }
}

/// The type of a property and the source candidates that contributed to it.
///
/// Built-ins, index signatures and synthesized properties can have a type
/// without a source. A partial lookup can expose known candidates even when
/// other branches are unresolved.
pub struct Property<'db> {
    ty: SemanticType<'db>,
    candidates: Vec<Symbol<'db>>,
    incomplete: bool,
}

impl<'db> Property<'db> {
    /// Includes substitutions from the receiver and getter evaluation.
    pub fn ty(&self) -> SemanticType<'db> {
        self.ty
    }

    /// Returns a symbol only when all contributing paths identify one owner.
    pub fn symbol(&self) -> Option<&Symbol<'db>> {
        match self.candidates.as_slice() {
            [symbol] if !self.incomplete => Some(symbol),
            _ => None,
        }
    }

    pub fn candidates(&self) -> &[Symbol<'db>] {
        &self.candidates
    }

    /// Whether some branch lacks a reliable source. Complete results can
    /// still be ambiguous when different owners declare the same property.
    pub fn is_incomplete(&self) -> bool {
        self.incomplete
    }
}

impl<'db> Symbol<'db> {
    /// Resolves a binding without an expression. For an explicit export
    /// specifier, follow its target first. For a property, use [Property::ty]
    /// to retain the receiver's type arguments.
    pub fn declared_type(&self) -> Option<SemanticType<'db>> {
        let SymbolKey::Binding(binding) = &self.key else {
            return None;
        };
        self.navigation.request(SemanticTypeRequest {
            origin: self.navigation.origin,
            source: Source::Binding(self.module, binding.range()),
        })
    }
}

/// Requests an unnormalized type for declaration-aware navigation.
pub struct SemanticTypeRequest<'db> {
    origin: TypeInferenceRequestOrigin,
    source: Source<'db>,
}

enum Source<'db> {
    Expression,
    Binding(ModuleInfo, TextRange),
    Return(SemanticType<'db>),
}

impl SemanticTypeRequest<'_> {
    pub fn new(module: ModuleInfo, range: TextRange) -> Self {
        Self {
            origin: TypeInferenceRequestOrigin::new(module, range),
            source: Source::Expression,
        }
    }
}

impl Sealed for SemanticTypeRequest<'_> {}

impl TypeInferenceRequestMetadata for SemanticTypeRequest<'_> {
    const ID: &'static str = "request.semantic-type";
    const LABEL: &'static str = "Type with declaration handles";
}

impl<'db> TypeInferenceRequest<'db> for SemanticTypeRequest<'db> {
    type Output = Option<SemanticType<'db>>;
    const IMPLEMENTATION: TypeInferenceCodeReference =
        TypeInferenceCodeReference::new(file!(), line!(), "SemanticTypeRequest::execute");

    fn origin(&self) -> TypeInferenceRequestOrigin {
        self.origin
    }

    fn execute(self, context: &TypeInferenceRequestContext<'db>) -> Self::Output {
        let (ty, captured) = match self.source {
            Source::Expression => {
                context.semantic_expression_type(self.origin.module(), self.origin.range())?
            }
            Source::Binding(module, range) => context.semantic_binding_type(module, range)?,
            Source::Return(ty) => context.semantic_return_type(ty.ty, ty.captured)?,
        };
        Some(SemanticType {
            ty,
            captured,
            navigation: Navigation::new(context, self.origin),
        })
    }
}

struct NormalizeRequest<'db>(SemanticType<'db>);
impl Sealed for NormalizeRequest<'_> {}

impl TypeInferenceRequestMetadata for NormalizeRequest<'_> {
    const ID: &'static str = "request.normalize-semantic-type";
    const LABEL: &'static str = "Normalize semantic type";
}

impl<'db> TypeInferenceRequest<'db> for NormalizeRequest<'db> {
    type Output = TypeData<'db>;
    const IMPLEMENTATION: TypeInferenceCodeReference =
        TypeInferenceCodeReference::new(file!(), line!(), "NormalizeRequest::execute");

    fn origin(&self) -> TypeInferenceRequestOrigin {
        self.0.navigation.origin
    }

    fn execute(self, context: &TypeInferenceRequestContext<'db>) -> Self::Output {
        let ty = context.normalize_type(self.origin().module(), self.0.ty);
        if let Some(input) = self.0.captured {
            let db = context.db();
            substitute_types(
                db,
                TypeSubstitutionInput::new(db, ty, input.substitutions(db).as_ref()),
            )
        } else {
            ty
        }
    }
}

struct PropertyRequest<'a, 'db> {
    receiver: SemanticType<'db>,
    name: &'a str,
}

impl Sealed for PropertyRequest<'_, '_> {}

impl TypeInferenceRequestMetadata for PropertyRequest<'_, '_> {
    const ID: &'static str = "request.property";
    const LABEL: &'static str = "Select property and declaration";
}

impl<'db> TypeInferenceRequest<'db> for PropertyRequest<'_, 'db> {
    type Output = Option<Property<'db>>;
    const IMPLEMENTATION: TypeInferenceCodeReference =
        TypeInferenceCodeReference::new(file!(), line!(), "PropertyRequest::execute");

    fn origin(&self) -> TypeInferenceRequestOrigin {
        self.receiver.navigation.origin
    }

    fn execute(self, context: &TypeInferenceRequestContext<'db>) -> Self::Output {
        let db = context.db();
        let navigation = self.receiver.navigation;
        let &(ty, ref selection) = context.selected_property(
            self.origin().module(),
            self.receiver.ty,
            self.receiver.captured,
            self.name,
        )?;
        let mut candidates = Vec::with_capacity(selection.owners.len());
        let mut seen = rustc_hash::FxHashSet::default();
        let mut incomplete = selection.incomplete || selection.owners.is_empty();
        for &(handle, is_static) in &selection.owners {
            let owner = TypeId::new(handle.type_id(db).index());
            let Some((module, owner)) = module_for_key(db, handle.module(db)).and_then(|module| {
                let info = module.kind(db).as_js_module_info()?;
                Some((module, info.property_owner(owner)?))
            }) else {
                incomplete = true;
                continue;
            };
            if selection.owners.len() > 1 && !seen.insert((module, owner, is_static)) {
                continue;
            }
            let symbol = Symbol {
                navigation,
                module,
                key: SymbolKey::Property {
                    owner,
                    name: Text::from(self.name.to_owned()),
                    is_static,
                },
            };
            candidates.push(symbol);
        }
        Some(Property {
            ty: SemanticType {
                ty,
                navigation,
                captured: selection.captured,
            },
            candidates,
            incomplete,
        })
    }
}
