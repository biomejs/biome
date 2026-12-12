//! Snapshot-scoped symbols and navigation between declarations.
//!
//! A local handle is meaningful only in the module that allocated it. A
//! property belongs to the owner selected during inference, even through
//! inheritance or substitution. Neither syntax nor a structural type is
//! needed for identity comparisons.

mod declaration;
mod semantic_type;

pub use declaration::Declaration;
pub use semantic_type::{Property, SemanticType, SemanticTypeRequest};

use super::super::{
    Sealed, TypeInferenceCaller, TypeInferenceCodeReference, TypeInferenceRequest,
    TypeInferenceRequestContext, TypeInferenceRequestMetadata, TypeInferenceRequestOrigin,
    execute_type_inference_request,
};
use crate::db::queries::exported_site;
use crate::{ImportSymbol, JsExport, JsOwnExport, ModuleDb, ModuleInfo};
use biome_js_semantic::Binding;
use biome_js_type_info::{TypeId, TypeReference, interned_types::TypeData};
use biome_rowan::{Text, TextRange};
use rustc_hash::FxHashSet;
use std::fmt;
use std::hash::{Hash, Hasher};

const MAX_ALIAS_STEPS: usize = 1024;

#[derive(Clone, Copy)]
struct Navigation<'db> {
    db: &'db dyn ModuleDb,
    caller: TypeInferenceCaller,
    origin: TypeInferenceRequestOrigin,
}

impl<'db> Navigation<'db> {
    fn new(context: &TypeInferenceRequestContext<'db>, origin: TypeInferenceRequestOrigin) -> Self {
        Self {
            db: context.db(),
            caller: context.caller,
            origin,
        }
    }

    fn request<R: TypeInferenceRequest<'db>>(self, request: R) -> R::Output {
        execute_type_inference_request(self.db, self.caller, request)
    }

    fn binding(self, module: ModuleInfo, range: TextRange) -> Option<Symbol<'db>> {
        let info = module.kind(self.db).as_js_module_info()?;
        let binding = info.semantic_model.as_binding_by_range(range)?;
        if binding.range() != range {
            return None;
        }
        let binding = match binding.overloads().last() {
            Some(id) => info.semantic_model.binding_by_id(*id)?,
            None => binding,
        };
        Some(Symbol {
            navigation: self,
            module,
            key: SymbolKey::Binding(binding),
        })
    }

    fn export(self, module: ModuleInfo, name: &str, immediate: bool) -> Option<Symbol<'db>> {
        let (module, name) = exported_site(self.db, module, name, immediate)?;
        let info = module.kind(self.db).as_js_module_info()?;
        if immediate && info.export_sites.contains_key(name.text()) {
            return Some(Symbol {
                navigation: self,
                module,
                key: SymbolKey::Export(name),
            });
        }
        let JsOwnExport::Binding(range) = info.exports.get(name.text())?.as_own_export()? else {
            return None;
        };
        self.binding(module, *range)
    }
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
enum SymbolKey {
    Binding(Binding),
    Export(Text),
    Property {
        owner: TypeId,
        name: Text,
        is_static: bool,
    },
}

/// A binding, explicit export alias, or property in a module graph snapshot.
///
/// Equality is scoped to the borrowed database and owning module. A renamed
/// import and its target are different symbols. Instantiating a generic owner
/// with different arguments preserves the identity of its properties.
#[derive(Clone)]
pub struct Symbol<'db> {
    navigation: Navigation<'db>,
    module: ModuleInfo,
    key: SymbolKey,
}

impl fmt::Debug for Symbol<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Symbol")
            .field("module", &self.module)
            .field("key", &self.key)
            .finish()
    }
}

impl PartialEq for Symbol<'_> {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::addr_eq(self.navigation.db, other.navigation.db)
            && self.module == other.module
            && self.key == other.key
    }
}

impl Eq for Symbol<'_> {}

impl Hash for Symbol<'_> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.module.hash(state);
        self.key.hash(state);
    }
}

impl<'db> Symbol<'db> {
    pub fn module(&self) -> ModuleInfo {
        self.module
    }

    pub fn is_alias(&self) -> bool {
        match &self.key {
            SymbolKey::Binding(binding) => binding.is_imported(),
            SymbolKey::Export(_) => true,
            SymbolKey::Property { .. } => false,
        }
    }

    /// Follows one import or explicit export specifier. Star exports are
    /// transparent and require a unique resolved binding.
    pub fn immediate_target(&self) -> Option<Self> {
        self.follow(true)
    }

    /// Follows the complete alias chain. Returns `None` for non-aliases,
    /// namespace imports, missing or ambiguous bindings, cycles or exhausted walks.
    pub fn target(&self) -> Option<Self> {
        self.follow(false)
    }

    fn follow(&self, immediate: bool) -> Option<Self> {
        if !self.is_alias() {
            return None;
        }
        self.navigation.request(SymbolRequest {
            origin: self.navigation.origin,
            lookup: Lookup::Alias(self, immediate),
        })
    }

    fn resolve_alias(&self, immediate: bool) -> Option<Self> {
        let nav = self.navigation;
        let info = self.module.kind(nav.db).as_js_module_info()?;
        let (module, symbol) = match &self.key {
            SymbolKey::Binding(binding) => {
                let TypeReference::Import(import) = info.raw_binding_types.get(&binding.range())?
                else {
                    return None;
                };
                let resolved = crate::resolve_module_import(
                    nav.db,
                    self.module,
                    &import.specifier,
                    crate::ResolutionMode::JavaScript,
                );
                (
                    nav.db.module_for_path(resolved.path().as_path()?)?,
                    &import.symbol,
                )
            }
            SymbolKey::Export(name) => match info.exports.get(name.text())? {
                JsExport::Own(JsOwnExport::Binding(range))
                | JsExport::OwnType(JsOwnExport::Binding(range)) => {
                    return nav.binding(self.module, *range);
                }
                JsExport::Reexport(export) | JsExport::ReexportType(export) => {
                    let resolved = export.import.resolve_js(nav.db, self.module);
                    (
                        nav.db.module_for_path(resolved.path().as_path()?)?,
                        &export.import.symbol,
                    )
                }
                _ => return None,
            },
            SymbolKey::Property { .. } => return None,
        };
        let name = match symbol {
            ImportSymbol::Named(name) => name.text(),
            ImportSymbol::Default => "default",
            ImportSymbol::All => return None,
        };
        nav.export(module, name, immediate)
    }
}

/// Resolves a lexical binding in the analyzed module. Alias traversal is lazy.
pub struct SymbolRequest<'a, 'db> {
    origin: TypeInferenceRequestOrigin,
    lookup: Lookup<'a, 'db>,
}

enum Lookup<'a, 'db> {
    Binding(TextRange),
    Type(TypeData<'db>),
    Alias(&'a Symbol<'db>, bool),
}

impl SymbolRequest<'_, '_> {
    pub fn new_binding(module: ModuleInfo, origin: TextRange, binding: TextRange) -> Self {
        Self {
            origin: TypeInferenceRequestOrigin::new(module, origin),
            lookup: Lookup::Binding(binding),
        }
    }
}

impl Sealed for SymbolRequest<'_, '_> {}

impl TypeInferenceRequestMetadata for SymbolRequest<'_, '_> {
    const ID: &'static str = "request.symbol";
    const LABEL: &'static str = "Resolve symbol";
}

impl<'db> TypeInferenceRequest<'db> for SymbolRequest<'_, 'db> {
    type Output = Option<Symbol<'db>>;

    const IMPLEMENTATION: TypeInferenceCodeReference =
        TypeInferenceCodeReference::new(file!(), line!(), "SymbolRequest::execute");

    fn origin(&self) -> TypeInferenceRequestOrigin {
        self.origin
    }

    fn execute(self, context: &TypeInferenceRequestContext<'db>) -> Self::Output {
        match self.lookup {
            Lookup::Binding(range) => {
                Navigation::new(context, self.origin).binding(self.origin.module(), range)
            }
            Lookup::Type(mut ty) => {
                let db = context.db();
                for _ in 0..MAX_ALIAS_STEPS {
                    let TypeData::InstanceOf(instance) = ty else {
                        break;
                    };
                    ty = instance.ty(db);
                }
                let TypeData::Local(handle) = ty else {
                    return None;
                };
                let module = crate::module_for_key(db, handle.module(db))?;
                let info = module.kind(db).as_js_module_info()?;
                let id = TypeId::new(handle.type_id(db).index());
                Navigation::new(context, self.origin).binding(module, info.declaration_owner(id)?)
            }
            Lookup::Alias(alias, immediate) => {
                let mut next = alias.resolve_alias(immediate)?;
                if immediate {
                    return Some(next);
                }
                let mut seen = FxHashSet::default();
                for _ in 0..MAX_ALIAS_STEPS {
                    if !next.is_alias() {
                        return Some(next);
                    }
                    if !seen.insert((next.module, next.key.clone())) {
                        return None;
                    }
                    next = next.resolve_alias(false)?;
                }
                None
            }
        }
    }
}
