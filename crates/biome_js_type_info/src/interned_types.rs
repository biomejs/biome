//! Database-backed type data for the resolved type-inference world.
//!
//! The existing `type_data` module is the raw, collector-side representation.
//! This module provides the interned resolved representation used by module
//! inference and type-aware analyzer rules.

#![allow(
    unused_lifetimes,
    reason = "Salsa interned handle lifetimes are used by generated code."
)]

use biome_js_syntax::numbers::canonicalize_js_bigint_literal;
use biome_rowan::Text;
use rustc_hash::FxHashSet;
use std::iter::FusedIterator;

use crate::{
    ObjectKind, ScopeId,
    builders::{IntersectionBuilder, UnionBuilder},
    generated::global_types::ids::{
        ARRAY_ID_GLOBAL_TYPE_ID, ASYNC_DISPOSABLE_ID_GLOBAL_TYPE_ID, BOOLEAN_ID_GLOBAL_TYPE_ID,
        DATE_ID_GLOBAL_TYPE_ID, DISPOSABLE_ID_GLOBAL_TYPE_ID, ERROR_ID_GLOBAL_TYPE_ID,
        MAP_ID_GLOBAL_TYPE_ID, NUMBER_ID_GLOBAL_TYPE_ID, PROMISE_ID_GLOBAL_TYPE_ID,
        PROMISE_LIKE_ID_GLOBAL_TYPE_ID, READONLY_ARRAY_ID_GLOBAL_TYPE_ID,
        REG_EXP_ID_GLOBAL_TYPE_ID, SET_ID_GLOBAL_TYPE_ID, STRING_ID_GLOBAL_TYPE_ID,
        SYMBOL_ID_GLOBAL_TYPE_ID, WEAK_MAP_ID_GLOBAL_TYPE_ID,
    },
    globals_ids::GlobalTypeId,
    literal::{BooleanLiteral, NumberLiteral, RegexpLiteral, StringLiteral},
    type_data as raw,
};

pub use crate::type_transform::{TypeSubstitution, TypeTransformError, TypeTransformResult};

pub type RawTypeData = raw::TypeData;
pub type ReferenceResolver<'db, 'resolver> =
    dyn FnMut(&raw::TypeReference) -> TypeData<'db> + 'resolver;
const MAX_GENERIC_REPLACEMENT_STEPS: usize = 64;
const MAX_OBJECT_RELATION_DEPTH: usize = 50;

/// Expands `local` and any supporting-type handle that it resolves to.
///
/// Supporting types are ordered so that each only refers to earlier entries,
/// so repeated expansion terminates.
#[inline(never)]
/// Returns whether `ty` is [`TypeData::Unknown`] or an instance of it.
fn is_unknown_operand<'db>(db: &'db dyn TypeDb, ty: TypeData<'db>) -> bool {
    match ty {
        TypeData::Unknown => true,
        TypeData::InstanceOf(instance) => instance.ty(db) == TypeData::Unknown,
        _ => false,
    }
}

fn expand_global_local_handle<'db>(
    db: &'db dyn TypeDb,
    local: crate::GlobalTypeInput<'db>,
) -> TypeData<'db> {
    let mut ty = local.expand(db);
    while let TypeData::GlobalLocal(local) = ty {
        ty = local.expand(db);
    }
    ty
}

pub fn well_known_symbol_name(ty: TypeData) -> Option<Text> {
    let TypeData::GlobalType(id) = ty else {
        return None;
    };
    let name = crate::globals_ids::global_type_name(id.as_type_id())?;
    name.starts_with("Symbol.").then(|| Text::new_static(name))
}

pub fn well_known_symbol_type<'db>(member_name: &str) -> Option<TypeData<'db>> {
    crate::global_type_id_for_value(&format!("Symbol.{member_name}")).map(TypeData::GlobalType)
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, salsa::SalsaValue)]
pub struct ModuleKey {
    id: salsa::Id,
}

impl ModuleKey {
    pub fn new(id: salsa::Id) -> Self {
        Self { id }
    }

    pub fn as_id(self) -> salsa::Id {
        self.id
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, salsa::SalsaValue)]
pub struct LocalTypeId {
    index: u32,
}

impl LocalTypeId {
    pub fn new(index: usize) -> Self {
        Self {
            index: index as u32,
        }
    }

    pub const fn index(self) -> usize {
        self.index as usize
    }
}

#[salsa::db]
pub trait TypeDb: biome_db::Db {
    fn local_type_name(&self, module: ModuleKey, type_id: LocalTypeId) -> Option<Text> {
        let _ = (module, type_id);
        None
    }

    /// Returns the interface declarations that the project merges into the
    /// global `id`, as the module and local type of each.
    ///
    /// The declarations come from `declare global` blocks and from the
    /// top-level interfaces of declaration scripts. They are in the order
    /// that member lookup searches them. The global's data includes them as
    /// contributions (see [`TypeData::with_contributions`]). The default has
    /// none, for a database without modules.
    fn global_contributions(&self, id: GlobalTypeId) -> &[(ModuleKey, LocalTypeId)] {
        let _ = id;
        &[]
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq, salsa::SalsaValue)]
pub enum TypeData<'db> {
    #[default]
    Unknown,
    Global,
    BigInt,
    Boolean,
    Null,
    Number,
    String,
    Symbol,
    Undefined,
    Conditional,
    Class(InternedClass<'db>),
    Constructor(InternedConstructor<'db>),
    Function(InternedFunction<'db>),
    Interface(InternedInterface<'db>),
    Module(InternedModule<'db>),
    Namespace(InternedNamespace<'db>),
    Object(InternedObject<'db>),
    Tuple(InternedTuple<'db>),
    Generic(InternedGenericTypeParameter<'db>),
    Local(LocalTypeHandle<'db>),
    GlobalType(GlobalTypeId),
    /// An entry in a global's supporting-type table, resolved on demand.
    ///
    /// Unlike [`Self::GlobalType`], the handle carries no nominal identity:
    /// expansion always replaces it with its data.
    GlobalLocal(crate::GlobalTypeInput<'db>),
    Intersection(InternedIntersection<'db>),
    Union(InternedUnion<'db>),
    TypeOperator(InternedTypeOperatorType<'db>),
    IndexedAccess(InternedIndexedAccessType<'db>),
    MappedType(InternedMappedType<'db>),
    Extends(InternedExtendsType<'db>),
    Literal(InternedLiteral<'db>),
    InstanceOf(InternedTypeInstance<'db>),
    MergedReference(InternedMergedReference<'db>),
    TypeofExpression(InternedTypeofExpression<'db>),
    TypeofType(InternedTypeofType<'db>),
    TypeofValue(InternedTypeofValue<'db>),
    AnyKeyword,
    NeverKeyword,
    ObjectKeyword,
    ThisKeyword,
    UnknownKeyword,
    VoidKeyword,
}

/// Iterates over a union's variants, or over a non-union type as one variant.
pub(crate) struct UnionIterator<'db> {
    variants: &'db [TypeData<'db>],
    single: Option<TypeData<'db>>,
    index: usize,
}

impl<'db> Iterator for UnionIterator<'db> {
    type Item = TypeData<'db>;

    fn next(&mut self) -> Option<Self::Item> {
        if let Some(single) = self.single.take() {
            return Some(single);
        }
        let variant = self.variants.get(self.index).copied()?;
        self.index += 1;
        Some(variant)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let len = self.len();
        (len, Some(len))
    }
}

impl ExactSizeIterator for UnionIterator<'_> {
    fn len(&self) -> usize {
        usize::from(self.single.is_some()) + self.variants.len().saturating_sub(self.index)
    }
}

impl FusedIterator for UnionIterator<'_> {}

#[derive(Clone, Copy, Eq, PartialEq)]
pub enum ConditionalType {
    Anything,
    Falsy,
    FalsyButNotNullish,
    NonNullish,
    Nullish,
    Truthy,
    Unknown,
}

impl ConditionalType {
    pub fn is_falsy(self) -> bool {
        matches!(self, Self::Falsy | Self::FalsyButNotNullish | Self::Nullish)
    }

    pub fn is_inferred(self) -> bool {
        !matches!(self, Self::Unknown)
    }

    pub fn is_non_nullish(self) -> bool {
        matches!(
            self,
            Self::FalsyButNotNullish | Self::NonNullish | Self::Truthy
        )
    }

    pub fn is_nullish(self) -> bool {
        matches!(self, Self::Nullish)
    }

    pub fn is_truthy(self) -> bool {
        matches!(self, Self::Truthy)
    }

    pub fn is_mergeable(self) -> bool {
        !matches!(self, Self::Anything | Self::Unknown)
    }

    pub fn merged_with(self, other: Self) -> Self {
        match (self, other) {
            (Self::Anything, _)
            | (_, Self::Anything)
            | (Self::Falsy | Self::Nullish, Self::NonNullish)
            | (Self::Falsy | Self::FalsyButNotNullish | Self::Nullish, Self::Truthy)
            | (Self::NonNullish, Self::Falsy | Self::Nullish)
            | (Self::Truthy, Self::Falsy | Self::FalsyButNotNullish | Self::Nullish) => {
                Self::Anything
            }
            (Self::Falsy, Self::Falsy | Self::FalsyButNotNullish | Self::Nullish)
            | (Self::FalsyButNotNullish | Self::Nullish, Self::Falsy)
            | (Self::FalsyButNotNullish, Self::Nullish)
            | (Self::Nullish, Self::FalsyButNotNullish) => Self::Falsy,
            (Self::FalsyButNotNullish, Self::FalsyButNotNullish) => Self::FalsyButNotNullish,
            (Self::NonNullish, Self::FalsyButNotNullish | Self::NonNullish | Self::Truthy)
            | (Self::FalsyButNotNullish | Self::Truthy, Self::NonNullish) => Self::NonNullish,
            (Self::Nullish, Self::Nullish) => Self::Nullish,
            (Self::Truthy, Self::Truthy) => Self::Truthy,
            (Self::Unknown, _) | (_, Self::Unknown) => Self::Unknown,
        }
    }
}

#[derive(Clone, Copy)]
pub enum ConditionalSubset {
    Falsy,
    Truthy,
    NonNullish,
}

impl<'db> TypeData<'db> {
    // #region Type inspection

    /// Returns whether this type prevents a consumer from reaching a
    /// conclusive negative result without further resolution.
    pub const fn is_indeterminate(self) -> bool {
        matches!(
            self,
            Self::Unknown
                | Self::Local(_)
                | Self::TypeofExpression(_)
                | Self::IndexedAccess(_)
                | Self::MappedType(_)
                | Self::Extends(_)
                | Self::AnyKeyword
                | Self::UnknownKeyword
        )
    }

    /// Returns whether this type represents an object-like value.
    ///
    /// Instance targets are followed iteratively. A recursive instance chain is
    /// considered object-like.
    pub fn is_object_like(mut self, db: &'db dyn TypeDb) -> bool {
        let mut seen = FxHashSet::default();
        loop {
            if !seen.insert(self) {
                return true;
            }
            match self {
                Self::Class(_)
                | Self::Constructor(_)
                | Self::Function(_)
                | Self::Interface(_)
                | Self::Module(_)
                | Self::Namespace(_)
                | Self::Object(_)
                | Self::ObjectKeyword
                | Self::Tuple(_) => return true,
                Self::InstanceOf(instance) => self = instance.ty(db),
                _ => return false,
            }
        }
    }

    /// Returns a stable category name suitable for diagnostics.
    ///
    /// Instance targets are followed iteratively. Compound types use their
    /// category name instead of constructing a description from their members.
    pub fn type_description(mut self, db: &'db dyn TypeDb) -> &'static str {
        let mut seen = FxHashSet::default();
        loop {
            if !seen.insert(self) {
                return "object";
            }
            return match self {
                Self::Unknown | Self::UnknownKeyword => "unknown",
                Self::AnyKeyword => "any",
                Self::NeverKeyword => "never",
                Self::Null => "null",
                Self::Undefined | Self::VoidKeyword => "undefined",
                Self::Boolean => "boolean",
                Self::Number => "number",
                Self::String => "string",
                Self::BigInt => "bigint",
                Self::Symbol => "symbol",
                Self::ObjectKeyword | Self::Object(_) => "object",
                Self::Interface(_) => "interface",
                Self::Class(_) => "class",
                Self::Function(_) => "function",
                Self::Tuple(_) => "tuple",
                Self::Module(_) | Self::Namespace(_) => "namespace",
                Self::Constructor(_) => "constructor",
                Self::InstanceOf(instance) => {
                    self = instance.ty(db);
                    continue;
                }
                Self::GlobalLocal(local) => {
                    self = local.expand(db);
                    continue;
                }
                Self::Intersection(_) => "intersection",
                Self::Union(_) => "union",
                Self::Literal(literal) => match literal.literal(db) {
                    Literal::BigInt(_) => "bigint",
                    Literal::Boolean(_) => "boolean",
                    Literal::Number(_) => "number",
                    Literal::String(_) | Literal::Template(_) => "string",
                    Literal::Object(_) => "object",
                    Literal::RegExp(_) => "RegExp",
                },
                Self::Generic(_) => "generic",
                Self::Local(_) => "unresolved",
                Self::MergedReference(_) => "merged type",
                Self::TypeOperator(_) => "type operator",
                Self::IndexedAccess(_) => "indexed access",
                Self::MappedType(_) => "mapped type",
                Self::Extends(_) => "conditional type",
                Self::TypeofExpression(_) | Self::TypeofType(_) | Self::TypeofValue(_) => "typeof",
                Self::Conditional => "conditional",
                Self::Global | Self::GlobalType(_) => "global",
                Self::ThisKeyword => "this",
            };
        }
    }

    pub fn is_string_key_type(self, db: &'db dyn TypeDb) -> bool {
        match self {
            Self::String => true,
            Self::InstanceOf(instance) => instance.ty(db) == Self::String,
            _ => false,
        }
    }

    pub fn is_string_literal_key(self, db: &'db dyn TypeDb, name: &str) -> bool {
        matches!(
            self,
            Self::Literal(literal)
                if matches!(literal.literal(db), Literal::String(string) if string.as_str() == name)
        )
    }

    pub(crate) fn is_boolean_literal(self, db: &'db dyn TypeDb, value: bool) -> bool {
        matches!(
            self,
            Self::Literal(literal)
                if matches!(literal.literal(db), Literal::Boolean(boolean) if boolean.as_bool() == value)
        )
    }

    pub(crate) fn literal_base_type(self, db: &'db dyn TypeDb) -> Option<Self> {
        let Self::Literal(literal) = self else {
            return None;
        };

        match literal.literal(db) {
            Literal::BigInt(_) => Some(Self::BigInt),
            Literal::Boolean(_) => Some(Self::Boolean),
            Literal::Number(_) => Some(Self::Number),
            Literal::String(_) | Literal::Template(_) => Some(Self::String),
            Literal::Object(_) | Literal::RegExp(_) => None,
        }
    }

    pub(crate) fn is_literal_of_primitive(self, db: &'db dyn TypeDb) -> bool {
        match self {
            Self::Literal(literal) => matches!(
                literal.literal(db),
                Literal::BigInt(_)
                    | Literal::Boolean(_)
                    | Literal::Number(_)
                    | Literal::String(_)
                    | Literal::Template(_)
            ),
            Self::Union(union) if union.types(db).len() == 1 => {
                union.types(db)[0].is_literal_of_primitive(db)
            }
            _ => false,
        }
    }

    /// Returns whether this type is `object` or has `object` as a direct union
    /// variant.
    pub(crate) fn includes_object_keyword(self, db: &'db dyn TypeDb) -> bool {
        matches!(self, Self::ObjectKeyword)
            || matches!(self, Self::Union(union) if union.types(db).contains(&Self::ObjectKeyword))
    }

    /// Returns whether this type is `undefined` or `void`, or has either as a
    /// direct union variant.
    pub(crate) fn includes_undefined(self, db: &'db dyn TypeDb) -> bool {
        matches!(self, Self::Undefined | Self::VoidKeyword)
            || matches!(self, Self::Union(union) if union.types(db).iter().any(|ty| matches!(ty, Self::Undefined | Self::VoidKeyword)))
    }

    /// Returns whether `any` is this type or a direct constituent of its union
    /// or intersection.
    pub(crate) fn is_any_contaminated(self, db: &'db dyn TypeDb) -> bool {
        match self {
            Self::AnyKeyword => true,
            Self::Union(union) => union
                .types(db)
                .iter()
                .any(|ty| matches!(ty, Self::AnyKeyword)),
            Self::Intersection(intersection) => intersection
                .types(db)
                .iter()
                .any(|ty| matches!(ty, Self::AnyKeyword)),
            _ => false,
        }
    }

    /// Iterates over direct union variants without allocating.
    ///
    /// A non-union type is yielded once.
    pub(crate) fn union_iterator(self, db: &'db dyn TypeDb) -> UnionIterator<'db> {
        match self {
            Self::Union(union) => UnionIterator {
                variants: union.types(db),
                single: None,
                index: 0,
            },
            ty => UnionIterator {
                variants: &[],
                single: Some(ty),
                index: 0,
            },
        }
    }

    /// Returns the members of an object type or object literal.
    pub(crate) fn as_type_members(self, db: &'db dyn TypeDb) -> Option<&'db [TypeMember<'db>]> {
        match self {
            Self::Object(object) => Some(object.members(db)),
            Self::Literal(literal) => match literal.literal(db) {
                Literal::Object(members) => Some(members),
                _ => None,
            },
            _ => None,
        }
    }

    /// Returns whether this type exposes structure more specific than
    /// TypeScript's `object` keyword.
    ///
    /// `None` means class inheritance is cyclic or exceeds the traversal limit.
    pub(crate) fn is_strictly_narrower_than_object_keyword(
        self,
        db: &'db dyn TypeDb,
    ) -> Option<bool> {
        match self {
            Self::Object(object) => Some(!object.members(db).is_empty()),
            Self::InstanceOf(instance) => match instance.ty(db) {
                Self::Class(class) => Self::class_has_instance_shape(db, class),
                _ => Some(true),
            },
            Self::Tuple(_) | Self::Function(_) => Some(true),
            Self::Literal(literal) => match literal.literal(db) {
                Literal::RegExp(_) => Some(true),
                Literal::Object(members) => Some(!members.is_empty()),
                Literal::BigInt(_)
                | Literal::Boolean(_)
                | Literal::Number(_)
                | Literal::String(_)
                | Literal::Template(_) => Some(false),
            },
            _ => Some(false),
        }
    }

    fn class_has_instance_shape(
        db: &'db dyn TypeDb,
        mut class: InternedClass<'db>,
    ) -> Option<bool> {
        let mut seen = FxHashSet::default();
        for _ in 0..MAX_OBJECT_RELATION_DEPTH {
            if !seen.insert(class) {
                return None;
            }
            if class
                .members(db)
                .iter()
                .any(|member| !member.kind.is_static())
            {
                return Some(true);
            }
            let ClassParents {
                extends,
                interface_bases,
            } = class.parents(db);
            // The instances have the members that the interface bases give.
            if !interface_bases.is_empty() {
                return Some(true);
            }
            class = match *extends {
                None => return Some(false),
                Some(Self::Class(base)) => base,
                Some(Self::InstanceOf(instance)) => match instance.ty(db) {
                    Self::Class(base) => base,
                    _ => return Some(true),
                },
                Some(_) => return Some(true),
            };
        }
        None
    }

    pub(crate) fn is_primitive(self, db: &'db dyn TypeDb) -> bool {
        match self {
            Self::BigInt
            | Self::Boolean
            | Self::Null
            | Self::Number
            | Self::String
            | Self::Symbol
            | Self::Undefined => true,
            Self::Literal(literal) => matches!(
                literal.literal(db),
                Literal::BigInt(_)
                    | Literal::Boolean(_)
                    | Literal::Number(_)
                    | Literal::String(_)
                    | Literal::Template(_)
            ),
            _ => false,
        }
    }

    /// Classifies values for analyzer inspection without traversing compound types.
    ///
    /// Property shapes and class instance annotations can describe primitives.
    /// Unlike expression-evaluation categories, their structure alone does not
    /// prove truthiness. The object that an object expression creates is always
    /// truthy. `None` means further traversal is needed.
    pub(crate) fn value_conditional_type_shallow(
        self,
        db: &'db dyn TypeDb,
    ) -> Option<ConditionalType> {
        match self {
            Self::Object(object) => Some(match object.kind(db) {
                ObjectKind::Expression => ConditionalType::Truthy,
                ObjectKind::Shape => ConditionalType::NonNullish,
            }),
            Self::InstanceOf(instance) => {
                let target = instance.ty(db);
                if target.is_builtin_object_class(db) {
                    Some(ConditionalType::Truthy)
                } else if matches!(
                    target.expand_canonical_global(db),
                    Self::Class(_) | Self::Interface(_) | Self::Object(_)
                ) {
                    Some(ConditionalType::NonNullish)
                } else {
                    None
                }
            }
            _ => self.conditional_type_shallow(db),
        }
    }

    pub fn conditional_type_shallow(self, db: &'db dyn TypeDb) -> Option<ConditionalType> {
        match self {
            Self::AnyKeyword
            | Self::Conditional
            | Self::NeverKeyword
            | Self::ThisKeyword
            | Self::Unknown
            | Self::UnknownKeyword => Some(ConditionalType::Anything),
            Self::BigInt | Self::Boolean | Self::Interface(_) | Self::Number | Self::String => {
                Some(ConditionalType::NonNullish)
            }
            Self::Class(_)
            | Self::Constructor(_)
            | Self::Function(_)
            | Self::Global
            | Self::Module(_)
            | Self::Namespace(_)
            | Self::Object(_)
            | Self::ObjectKeyword
            | Self::Symbol
            | Self::Tuple(_) => Some(ConditionalType::Truthy),
            Self::Literal(literal) => Some(match literal.literal(db) {
                Literal::BigInt(text) => match canonicalize_js_bigint_literal(text.text()) {
                    Some(text) if text == "0n" => ConditionalType::FalsyButNotNullish,
                    Some(_) => ConditionalType::Truthy,
                    None => ConditionalType::Anything,
                },
                Literal::Boolean(boolean) => {
                    if boolean.as_bool() {
                        ConditionalType::Truthy
                    } else {
                        ConditionalType::FalsyButNotNullish
                    }
                }
                Literal::Number(number) => match number.to_f64() {
                    Some(number) if number == 0. || number.is_nan() => {
                        ConditionalType::FalsyButNotNullish
                    }
                    Some(_) => ConditionalType::Truthy,
                    None => ConditionalType::Anything,
                },
                Literal::Object(_) | Literal::RegExp(_) => ConditionalType::Truthy,
                Literal::String(string) => {
                    if string.as_str().is_empty() {
                        ConditionalType::FalsyButNotNullish
                    } else {
                        ConditionalType::Truthy
                    }
                }
                Literal::Template(_) => ConditionalType::Anything,
            }),
            Self::Null | Self::Undefined | Self::VoidKeyword => Some(ConditionalType::Nullish),
            Self::Generic(_)
            | Self::GlobalType(_)
            | Self::GlobalLocal(_)
            | Self::Local(_)
            | Self::TypeOperator(_)
            | Self::IndexedAccess(_)
            | Self::MappedType(_)
            | Self::Extends(_)
            | Self::TypeofType(_)
            | Self::TypeofValue(_)
            | Self::InstanceOf(_)
            | Self::Intersection(_)
            | Self::MergedReference(_)
            | Self::TypeofExpression(_)
            | Self::Union(_) => None,
        }
    }

    pub fn should_flatten_instance(self, type_parameters: &[Self]) -> bool {
        match self {
            Self::AnyKeyword
            | Self::BigInt
            | Self::Boolean
            | Self::Conditional
            | Self::Global
            | Self::Literal(_)
            | Self::Module(_)
            | Self::Namespace(_)
            | Self::NeverKeyword
            | Self::Null
            | Self::Number
            | Self::ObjectKeyword
            | Self::String
            | Self::Symbol
            | Self::ThisKeyword
            | Self::Undefined
            | Self::Unknown
            | Self::UnknownKeyword
            | Self::VoidKeyword => true,
            Self::Constructor(_)
            | Self::Function(_)
            | Self::InstanceOf(_)
            | Self::Interface(_)
            | Self::Intersection(_)
            | Self::MappedType(_)
            | Self::Object(_)
            | Self::Tuple(_)
            | Self::Union(_)
            | Self::Extends(_) => type_parameters.is_empty(),
            Self::Class(_)
            | Self::Generic(_)
            | Self::GlobalType(_)
            | Self::GlobalLocal(_)
            | Self::Local(_)
            | Self::MergedReference(_)
            | Self::TypeOperator(_)
            | Self::IndexedAccess(_)
            | Self::TypeofExpression(_)
            | Self::TypeofType(_)
            | Self::TypeofValue(_) => false,
        }
    }

    pub fn is_promise_instance(self, db: &'db dyn TypeDb) -> bool {
        let Self::InstanceOf(instance) = self else {
            return false;
        };

        instance.ty(db).is_promise_class(db)
    }

    pub fn is_array_class(self, db: &'db dyn TypeDb) -> bool {
        self == Self::GlobalType(ARRAY_ID_GLOBAL_TYPE_ID)
            || self.is_builtin_class_named(db, "Array")
    }

    /// Returns whether this is the built-in `ReadonlyArray` interface, by its
    /// handle or by its data. An interface with the same name that a module
    /// declares doesn't count, because it has a scope and a generated global
    /// doesn't.
    pub fn is_readonly_array_interface(self, db: &'db dyn TypeDb) -> bool {
        self == Self::readonly_array_interface()
            || matches!(
                self.expand_canonical_global(db),
                Self::Interface(interface)
                    if interface.scope_id(db).is_none()
                        && interface.name(db).text() == "ReadonlyArray"
            )
    }

    pub fn is_promise_class(self, db: &'db dyn TypeDb) -> bool {
        self == Self::GlobalType(PROMISE_ID_GLOBAL_TYPE_ID)
            || self.is_builtin_class_named(db, "Promise")
    }

    /// Returns whether this is the handle of the built-in `PromiseLike`
    /// interface.
    ///
    /// Built-in declarations refer to `PromiseLike` through this handle, as in
    /// the return type of `AsyncDisposable[Symbol.asyncDispose]`.
    pub fn is_promise_like_interface(self) -> bool {
        self == Self::GlobalType(PROMISE_LIKE_ID_GLOBAL_TYPE_ID)
    }

    /// Recognizes built-in classes whose instances are non-primitive values.
    /// A user-defined class with the same name does not establish that fact.
    pub(crate) fn is_builtin_object_class(self, db: &'db dyn TypeDb) -> bool {
        match self {
            Self::GlobalType(id) => [
                ARRAY_ID_GLOBAL_TYPE_ID,
                PROMISE_ID_GLOBAL_TYPE_ID,
                DATE_ID_GLOBAL_TYPE_ID,
                ERROR_ID_GLOBAL_TYPE_ID,
                MAP_ID_GLOBAL_TYPE_ID,
                REG_EXP_ID_GLOBAL_TYPE_ID,
                SET_ID_GLOBAL_TYPE_ID,
                WEAK_MAP_ID_GLOBAL_TYPE_ID,
            ]
            .contains(&id),
            Self::Class(class) if class.is_builtin(db) => {
                class.name(db).as_ref().is_some_and(|name| {
                    matches!(
                        name.text(),
                        "Array"
                            | "Promise"
                            | "Date"
                            | "Error"
                            | "Map"
                            | "RegExp"
                            | "Set"
                            | "WeakMap"
                    )
                })
            }
            _ => false,
        }
    }

    fn is_builtin_class_named(self, db: &'db dyn TypeDb, expected_name: &str) -> bool {
        match self {
            Self::Class(class) if class.is_builtin(db) => class
                .name(db)
                .as_ref()
                .is_some_and(|name| name.text() == expected_name),
            _ => false,
        }
    }

    pub fn is_generic_reference(self, db: &'db dyn TypeDb) -> bool {
        match self {
            Self::Generic(_) => true,
            Self::InstanceOf(instance) => matches!(instance.ty(db), Self::Generic(_)),
            _ => false,
        }
    }

    pub fn callable_function(self, db: &'db dyn TypeDb) -> Option<InternedFunction<'db>> {
        match self {
            Self::Function(function) => Some(function),
            Self::InstanceOf(instance) => match instance.ty(db) {
                Self::Function(function) => Some(function),
                _ => None,
            },
            _ => None,
        }
    }

    // #endregion

    // #region Generic substitution

    /// Compares this type pattern with an actual argument type and returns the
    /// generic replacements needed to make the pattern match the actual type.
    ///
    /// For example, comparing the pattern `Promise<T>` with the actual type
    /// `Promise<string>` returns a replacement where `generic` is `T` and
    /// `replacement` is `string`.
    ///
    /// The walk is iterative and returns `None` if it cannot finish within a
    /// fixed number of steps. Types already being visited do not consume another
    /// step.
    pub fn collect_generic_replacements(
        self,
        db: &'db dyn TypeDb,
        actual: Self,
    ) -> Option<Vec<TypeSubstitution<'db>>> {
        let mut replacements = Vec::new();
        let mut stack = Vec::from([(self, actual)]);
        let mut seen = FxHashSet::default();
        let mut remaining_steps = MAX_GENERIC_REPLACEMENT_STEPS;

        while let Some((pattern, actual)) = stack.pop() {
            if !seen.insert((pattern, actual)) {
                continue;
            }
            if remaining_steps == 0 {
                return None;
            }
            remaining_steps -= 1;

            if pattern.is_generic_reference(db) {
                replacements.push(TypeSubstitution {
                    generic: pattern,
                    replacement: actual,
                });
                continue;
            }

            let (Self::InstanceOf(pattern), Self::InstanceOf(actual)) = (pattern, actual) else {
                continue;
            };

            for (pattern, actual) in pattern
                .type_parameters(db)
                .iter()
                .zip(actual.type_parameters(db))
                .rev()
            {
                stack.push((*pattern, *actual));
            }
            stack.push((pattern.ty(db), actual.ty(db)));
        }

        Some(replacements)
    }

    // #endregion

    // #region Structural mapping

    /// Extracts this type's immediate `TypeData` fields in reconstruction order.
    ///
    /// Extraction is not recursive. Given this declaration:
    ///
    /// ```ts
    /// declare function transform<T>(value: T): Promise<T>;
    /// ```
    ///
    /// the immediate slots are the declaration of `T`, the parameter type `T`,
    /// and the return type `Promise<T>`. The nested `T` inside `Promise<T>` is a
    /// slot of the `Promise<T>` value and is visited when that value is processed.
    pub(crate) fn type_slots(self, db: &'db dyn TypeDb) -> TypeDataSlots<'db> {
        TypeDataSlots::collect(db, self)
    }

    // #endregion

    // #region Structural construction

    /// Builds the smallest type that represents a list of union variants.
    ///
    /// Duplicate variants are removed. An empty list becomes `never`, and a
    /// single remaining variant is returned directly instead of wrapping it in
    /// a union.
    pub fn union_from_types(db: &'db dyn TypeDb, types: Vec<Self>) -> Self {
        UnionBuilder::new(db).add_all(types).build()
    }

    /// Builds the smallest type that represents a list of intersection variants.
    ///
    /// Nested intersections are flattened, duplicate variants are removed, an
    /// empty list becomes `never`, and a single remaining variant is returned
    /// directly instead of wrapping it in an intersection.
    pub fn intersection_from_types(db: &'db dyn TypeDb, types: Vec<Self>) -> Self {
        IntersectionBuilder::new(db).add_all(types).build()
    }

    pub fn object_from_members(db: &'db dyn TypeDb, members: Vec<TypeMember<'db>>) -> Self {
        crate::builders::object_from_members(db, members)
    }

    pub fn pick_members(
        db: &'db dyn TypeDb,
        members: Vec<TypeMember<'db>>,
        key_names: &[Text],
    ) -> Self {
        crate::builders::pick_members(db, members, key_names)
    }

    pub fn omit_members(
        db: &'db dyn TypeDb,
        members: Vec<TypeMember<'db>>,
        key_names: &[Text],
    ) -> Self {
        crate::builders::omit_members(db, members, key_names)
    }

    pub fn with_all_optional_members(db: &'db dyn TypeDb, members: Vec<TypeMember<'db>>) -> Self {
        crate::builders::with_all_optional_members(db, members)
    }

    pub fn with_all_required_members(db: &'db dyn TypeDb, members: Vec<TypeMember<'db>>) -> Self {
        crate::builders::with_all_required_members(db, members)
    }

    // #endregion

    // #region Built-in and instance construction

    /// Resolves a canonical global handle to its stored definition.
    ///
    /// Non-global types are returned unchanged. Nested canonical handles inside
    /// the definition remain unresolved.
    ///
    /// Operations that inspect a definition use this expansion. For example:
    ///
    /// ```ts
    /// Promise.resolve(1);
    /// ```
    ///
    /// Member lookup expands the canonical `Promise` handle to its class
    /// definition so that it can find the static `resolve` member. Only that
    /// lookup uses the expanded definition; the canonical handle remains
    /// unchanged elsewhere.
    #[inline]
    pub fn expand_canonical_global(self, db: &'db dyn TypeDb) -> Self {
        match self {
            Self::GlobalType(id) => crate::global_types(db).get(id),
            Self::GlobalLocal(_) => self.expand_global_local(db).expand_canonical_global(db),
            _ => self,
        }
    }

    /// Replaces a handle to a global's supporting type with its data.
    ///
    /// Other types are returned unchanged.
    #[inline]
    pub fn expand_global_local(self, db: &'db dyn TypeDb) -> Self {
        match self {
            Self::GlobalLocal(local) => expand_global_local_handle(db, local),
            _ => self,
        }
    }

    /// Resolves a canonical global handle unless doing so would discard an
    /// identity required by structural operations.
    ///
    /// Handles whose definitions are classes, interfaces, modules, namespaces,
    /// or objects remain canonical. Non-global types are returned unchanged,
    /// and nested canonical handles inside an expanded definition remain
    /// unresolved.
    ///
    /// For example:
    ///
    /// ```ts
    /// declare const promise: Promise<string>;
    /// const kind = typeof promise;
    /// ```
    ///
    /// The instance target of `promise` remains the canonical `Promise` handle
    /// so that callers can recognize the built-in `Promise` by comparing its
    /// ID. `kind` is represented by an internal global helper whose definition
    /// carries no identity that structural operations preserve, so the helper
    /// expands to the union of string literals that `typeof` can return.
    #[inline]
    pub fn expand_structural_global(self, db: &'db dyn TypeDb) -> Self {
        match self {
            Self::GlobalType(id) => self.expand_structural_global_handle(db, id),
            Self::GlobalLocal(_) => self.expand_global_local(db).expand_structural_global(db),
            _ => self,
        }
    }

    /// Expands the canonical global handle `self`, whose ID is `id`, as
    /// described by [`Self::expand_structural_global`].
    fn expand_structural_global_handle(self, db: &'db dyn TypeDb, id: GlobalTypeId) -> Self {
        match crate::global_types(db).get(id) {
            Self::Class(_)
            | Self::Interface(_)
            | Self::Module(_)
            | Self::Namespace(_)
            | Self::Object(_) => self,
            expanded @ (Self::Unknown
            | Self::Global
            | Self::GlobalType(_)
            | Self::GlobalLocal(_)
            | Self::BigInt
            | Self::Boolean
            | Self::Null
            | Self::Number
            | Self::String
            | Self::Symbol
            | Self::Undefined
            | Self::Conditional
            | Self::Constructor(_)
            | Self::Function(_)
            | Self::Tuple(_)
            | Self::Generic(_)
            | Self::Local(_)
            | Self::Intersection(_)
            | Self::Union(_)
            | Self::TypeOperator(_)
            | Self::IndexedAccess(_)
            | Self::MappedType(_)
            | Self::Extends(_)
            | Self::Literal(_)
            | Self::InstanceOf(_)
            | Self::MergedReference(_)
            | Self::TypeofExpression(_)
            | Self::TypeofType(_)
            | Self::TypeofValue(_)
            | Self::AnyKeyword
            | Self::NeverKeyword
            | Self::ObjectKeyword
            | Self::ThisKeyword
            | Self::UnknownKeyword
            | Self::VoidKeyword) => expanded,
        }
    }

    pub const fn array_class() -> Self {
        Self::GlobalType(ARRAY_ID_GLOBAL_TYPE_ID)
    }

    pub const fn async_disposable_interface() -> Self {
        Self::GlobalType(ASYNC_DISPOSABLE_ID_GLOBAL_TYPE_ID)
    }

    pub const fn boolean_class() -> Self {
        Self::GlobalType(BOOLEAN_ID_GLOBAL_TYPE_ID)
    }

    pub const fn date_class() -> Self {
        Self::GlobalType(DATE_ID_GLOBAL_TYPE_ID)
    }

    pub const fn disposable_interface() -> Self {
        Self::GlobalType(DISPOSABLE_ID_GLOBAL_TYPE_ID)
    }

    pub const fn error_class() -> Self {
        Self::GlobalType(ERROR_ID_GLOBAL_TYPE_ID)
    }

    pub const fn map_class() -> Self {
        Self::GlobalType(MAP_ID_GLOBAL_TYPE_ID)
    }

    pub const fn number_class() -> Self {
        Self::GlobalType(NUMBER_ID_GLOBAL_TYPE_ID)
    }

    pub const fn promise_class() -> Self {
        Self::GlobalType(PROMISE_ID_GLOBAL_TYPE_ID)
    }

    pub const fn readonly_array_interface() -> Self {
        Self::GlobalType(READONLY_ARRAY_ID_GLOBAL_TYPE_ID)
    }

    pub const fn regexp_class() -> Self {
        Self::GlobalType(REG_EXP_ID_GLOBAL_TYPE_ID)
    }

    pub const fn set_class() -> Self {
        Self::GlobalType(SET_ID_GLOBAL_TYPE_ID)
    }

    pub const fn string_class() -> Self {
        Self::GlobalType(STRING_ID_GLOBAL_TYPE_ID)
    }

    pub const fn symbol_class() -> Self {
        Self::GlobalType(SYMBOL_ID_GLOBAL_TYPE_ID)
    }

    pub const fn weak_map_class() -> Self {
        Self::GlobalType(WEAK_MAP_ID_GLOBAL_TYPE_ID)
    }

    pub fn instance_of(db: &'db dyn TypeDb, ty: Self, type_parameters: Box<[Self]>) -> Self {
        if type_parameters.is_empty() && matches!(ty, Self::InstanceOf(_) | Self::Union(_)) {
            return ty;
        }

        Self::InstanceOf(InternedTypeInstance::new(db, ty, type_parameters))
    }

    /// Returns this interface or class with `contributions` merged into it.
    ///
    /// Each contribution is an interface declaration that another module
    /// merges into this type through a module augmentation, a `declare
    /// global` block, or a declaration script. It is given as the module and
    /// local type of that declaration.
    ///
    /// The contributions become handles placed before the interface's
    /// `extends` clauses, or before the class's interface bases, in the
    /// given order. [`InternedInterface::contributions`] or
    /// [`InternedClass::contributions`] counts them. Their data stays in the
    /// module that declares them, so only a reader that resolves a handle
    /// resolves their members. When this type has type parameters, each
    /// handle is an instance with those type parameters as type arguments,
    /// so the contribution's own type parameters stand for this type's.
    /// Other types, and an empty `contributions`, are returned unchanged.
    pub fn with_contributions(
        self,
        db: &'db dyn TypeDb,
        contributions: &[(ModuleKey, LocalTypeId)],
    ) -> Self {
        if contributions.is_empty() {
            return self;
        }
        let handles = |type_parameters: &[Self]| {
            contributions
                .iter()
                .map(|(module, type_id)| {
                    let handle = Self::Local(LocalTypeHandle::new(db, *module, *type_id));
                    if type_parameters.is_empty() {
                        handle
                    } else {
                        Self::instance_of(db, handle, type_parameters.into())
                    }
                })
                .collect::<Vec<_>>()
        };
        match self {
            Self::Interface(interface) => {
                let type_parameters = interface.type_parameters(db);
                Self::Interface(InternedInterface::new(
                    db,
                    type_parameters.clone(),
                    handles(type_parameters)
                        .into_iter()
                        .chain(interface.extends(db).iter().copied())
                        .collect::<Box<_>>(),
                    interface.members(db).clone(),
                    interface.name(db).clone(),
                    interface.scope_id(db),
                    contributions.len() + interface.contributions(db),
                ))
            }
            Self::Class(class) => {
                let type_parameters = class.type_parameters(db);
                let ClassParents {
                    extends,
                    interface_bases,
                } = class.parents(db);
                Self::Class(InternedClass::new(
                    db,
                    type_parameters.clone(),
                    ClassParents {
                        extends: *extends,
                        interface_bases: handles(type_parameters)
                            .into_iter()
                            .chain(interface_bases.iter().copied())
                            .collect(),
                    },
                    class.implements(db).clone(),
                    class.members(db).clone(),
                    class.name(db).clone(),
                    class.is_builtin(db),
                    class.scope_id(db),
                    contributions.len() + class.contributions(db),
                ))
            }
            ty => ty,
        }
    }

    pub fn array_instance(db: &'db dyn TypeDb, type_parameters: Box<[Self]>) -> Self {
        Self::instance_of(db, Self::array_class(), type_parameters)
    }

    pub fn map_instance(db: &'db dyn TypeDb, type_parameters: Box<[Self]>) -> Self {
        Self::instance_of(db, Self::map_class(), type_parameters)
    }

    pub fn promise_instance(db: &'db dyn TypeDb, type_parameters: Box<[Self]>) -> Self {
        Self::instance_of(db, Self::promise_class(), type_parameters)
    }

    pub fn set_instance(db: &'db dyn TypeDb, type_parameters: Box<[Self]>) -> Self {
        Self::instance_of(db, Self::set_class(), type_parameters)
    }

    pub fn weak_map_instance(db: &'db dyn TypeDb, type_parameters: Box<[Self]>) -> Self {
        Self::instance_of(db, Self::weak_map_class(), type_parameters)
    }

    // #endregion

    // #region Raw type conversion

    pub fn from_raw_with_resolver(
        db: &'db dyn TypeDb,
        raw: &RawTypeData,
        is_builtin: bool,
        resolve_reference: &mut ReferenceResolver<'db, '_>,
    ) -> Self {
        Self::from_raw_with_member_resolver(db, raw, is_builtin, resolve_reference, None)
    }

    /// Converts `raw` like [`Self::from_raw_with_resolver`], but resolves the
    /// types of `raw`'s own members with `resolve_member` when one is given.
    pub fn from_raw_with_member_resolver(
        db: &'db dyn TypeDb,
        raw: &RawTypeData,
        is_builtin: bool,
        resolve_reference: &mut ReferenceResolver<'db, '_>,
        resolve_member: Option<&mut ReferenceResolver<'db, '_>>,
    ) -> Self {
        match raw {
            raw::TypeData::Unknown => Self::Unknown,
            raw::TypeData::Global => Self::Global,
            raw::TypeData::BigInt => Self::BigInt,
            raw::TypeData::Boolean => Self::Boolean,
            raw::TypeData::Null => Self::Null,
            raw::TypeData::Number => Self::Number,
            raw::TypeData::String => Self::String,
            raw::TypeData::Symbol => Self::Symbol,
            raw::TypeData::Undefined => Self::Undefined,
            raw::TypeData::Conditional => Self::Conditional,
            raw::TypeData::ImportNamespace(_) => Self::Unknown,
            raw::TypeData::Class(class) => {
                let raw::Class {
                    name,
                    type_parameters,
                    extends,
                    implements,
                    interface_bases,
                    members,
                    scope_id,
                } = class.as_ref();
                Self::Class(InternedClass::new(
                    db,
                    convert_references(db, type_parameters, resolve_reference),
                    ClassParents {
                        extends: extends.as_ref().map(&mut *resolve_reference),
                        interface_bases: convert_references(db, interface_bases, resolve_reference),
                    },
                    convert_references(db, implements, resolve_reference),
                    convert_type_members(db, members, resolve_reference, resolve_member),
                    name.clone(),
                    is_builtin,
                    *scope_id,
                    0,
                ))
            }
            raw::TypeData::Constructor(constructor) => Self::Constructor(InternedConstructor::new(
                db,
                convert_references(db, &constructor.type_parameters, resolve_reference),
                convert_constructor_parameters(db, &constructor.parameters, resolve_reference),
                constructor
                    .return_type
                    .as_ref()
                    .map(&mut *resolve_reference),
            )),
            raw::TypeData::Function(function) => Self::Function(InternedFunction::new(
                db,
                convert_references(db, &function.type_parameters, resolve_reference),
                convert_function_parameters(db, &function.parameters, resolve_reference),
                convert_return_type(db, &function.return_type, resolve_reference),
                function.is_async,
                function.name.clone(),
            )),
            raw::TypeData::Interface(interface) => Self::Interface(InternedInterface::new(
                db,
                convert_references(db, &interface.type_parameters, resolve_reference),
                convert_references(db, &interface.extends, resolve_reference),
                convert_type_members(db, &interface.members, resolve_reference, resolve_member),
                interface.name.clone(),
                interface.scope_id,
                0,
            )),
            raw::TypeData::Module(module) => Self::Module(InternedModule::new(
                db,
                convert_type_members(db, &module.members, resolve_reference, resolve_member),
                module.name.clone(),
            )),
            raw::TypeData::Namespace(namespace) => Self::Namespace(InternedNamespace::new(
                db,
                convert_type_members(db, &namespace.members, resolve_reference, resolve_member),
                namespace.path.clone(),
            )),
            raw::TypeData::Object(object) => Self::Object(InternedObject::new(
                db,
                object.prototype.as_ref().map(&mut *resolve_reference),
                convert_type_members(db, &object.members, resolve_reference, resolve_member),
                object.has_unknown_members,
                object.kind,
            )),
            raw::TypeData::Tuple(tuple) => Self::Tuple(InternedTuple::new(
                db,
                tuple
                    .elements()
                    .iter()
                    .map(|element| TupleElementType {
                        ty: resolve_reference(&element.ty),
                        name: element.name.clone(),
                        is_optional: element.is_optional,
                        is_rest: element.is_rest,
                    })
                    .collect::<Box<[_]>>(),
                tuple.is_inferred_array,
            )),
            raw::TypeData::Generic(generic) => Self::Generic(InternedGenericTypeParameter::new(
                db,
                generic.is_const,
                generic
                    .constraint
                    .is_known()
                    .then(|| resolve_reference(&generic.constraint)),
                generic
                    .default
                    .is_known()
                    .then(|| resolve_reference(&generic.default)),
                generic.name.clone(),
            )),
            raw::TypeData::Intersection(intersection) => Self::intersection_from_types(
                db,
                convert_references(db, intersection.types(), resolve_reference).into_vec(),
            ),
            raw::TypeData::Union(union) => Self::union_from_types(
                db,
                convert_references(db, union.types(), resolve_reference).into_vec(),
            ),
            raw::TypeData::TypeOperator(type_operator) => {
                Self::TypeOperator(InternedTypeOperatorType::new(
                    db,
                    resolve_reference(&type_operator.ty),
                    type_operator.operator,
                ))
            }
            raw::TypeData::IndexedAccess(access) => {
                Self::IndexedAccess(InternedIndexedAccessType::new(
                    db,
                    resolve_reference(&access.object),
                    resolve_reference(&access.index),
                ))
            }
            raw::TypeData::MappedType(mapped) => Self::MappedType(InternedMappedType::new(
                db,
                resolve_reference(&mapped.type_parameter),
                match &mapped.keys {
                    raw::MappedTypeKeys::Keyof(ty) => MappedTypeKeys::Keyof(resolve_reference(ty)),
                    raw::MappedTypeKeys::Type(ty) => MappedTypeKeys::Type(resolve_reference(ty)),
                },
                resolve_reference(&mapped.ty),
                mapped.readonly_modifier,
                mapped.optional_modifier,
            )),
            raw::TypeData::Extends(extends) => Self::Extends(InternedExtendsType::new(
                db,
                resolve_reference(&extends.check_type),
                resolve_reference(&extends.extends_type),
                resolve_reference(&extends.true_type),
                resolve_reference(&extends.false_type),
                convert_references(db, &extends.infer_types, resolve_reference),
                extends.distributive,
            )),
            raw::TypeData::Literal(literal) => Self::Literal(InternedLiteral::new(
                db,
                convert_literal(db, literal.as_ref(), resolve_reference),
            )),
            raw::TypeData::InstanceOf(instance) => Self::instance_of(
                db,
                resolve_reference(&instance.ty),
                convert_references(db, &instance.type_parameters, resolve_reference),
            ),
            raw::TypeData::Reference(reference) => resolve_reference(reference),
            raw::TypeData::MergedReference(reference) => {
                Self::MergedReference(InternedMergedReference::new(
                    db,
                    reference.ty.as_ref().map(&mut *resolve_reference),
                    reference.value_ty.as_ref().map(&mut *resolve_reference),
                    reference.namespace_ty.as_ref().map(&mut *resolve_reference),
                ))
            }
            raw::TypeData::TypeofExpression(expression) => {
                match convert_typeof_expression(db, expression.as_ref(), resolve_reference) {
                    Some(expression) => {
                        Self::TypeofExpression(InternedTypeofExpression::new(db, expression))
                    }
                    // Only the module's flow tells whether a path reaches the
                    // end of the function, so the end counts as reachable,
                    // and whether the function has a type predicate, so it
                    // has none.
                    None => match expression.as_ref() {
                        raw::TypeofExpression::InferredPredicate(_) => Self::Unknown,
                        _ => Self::Undefined,
                    },
                }
            }
            raw::TypeData::TypeofType(ty) => {
                Self::TypeofType(InternedTypeofType::new(db, resolve_reference(ty)))
            }
            raw::TypeData::TypeofValue(value) => Self::TypeofValue(InternedTypeofValue::new(
                db,
                resolve_reference(&value.ty),
                value.identifier.clone(),
                value.scope_id,
            )),
            raw::TypeData::AnyKeyword => Self::AnyKeyword,
            raw::TypeData::NeverKeyword => Self::NeverKeyword,
            raw::TypeData::ObjectKeyword => Self::ObjectKeyword,
            raw::TypeData::ThisKeyword => Self::ThisKeyword,
            raw::TypeData::UnknownKeyword => Self::UnknownKeyword,
            raw::TypeData::VoidKeyword => Self::VoidKeyword,
        }
    }

    // #endregion
}

/// Immediate type slots paired with the parent that produced them.
///
/// Slot order is the contract between extraction and reconstruction. Replacing
/// every slot and calling [`Self::rebuild`] writes the replacements into the
/// same type-valued fields while preserving names, modifiers, and other
/// non-type data from the parent.
#[derive(Debug)]
pub(crate) struct TypeDataSlots<'db> {
    parent: TypeData<'db>,
    slots: Vec<TypeData<'db>>,
}

/// Rebuilds the parent retained by one [`TypeDataSlots`] extraction.
///
/// The parent and slot count cannot be supplied independently, preventing
/// replacements extracted from one parent from being validated against another.
pub(crate) struct TypeDataSlotRebuilder<'db> {
    parent: TypeData<'db>,
    slots: Vec<TypeData<'db>>,
}

impl<'db> TypeDataSlots<'db> {
    fn new(parent: TypeData<'db>) -> Self {
        Self {
            parent,
            slots: Vec::new(),
        }
    }

    fn collect(db: &'db dyn TypeDb, parent: TypeData<'db>) -> Self {
        let mut result = Self::new(parent);
        match parent {
            TypeData::Class(class) => {
                let ClassParents {
                    extends,
                    interface_bases,
                } = class.parents(db);
                result.slots.extend_from_slice(class.type_parameters(db));
                result.slots.extend(*extends);
                result.slots.extend_from_slice(interface_bases);
                result.slots.extend_from_slice(class.implements(db));
                result.push_type_members_slots(class.members(db));
            }
            TypeData::Constructor(constructor) => {
                result
                    .slots
                    .extend_from_slice(constructor.type_parameters(db));
                for parameter in constructor.parameters(db) {
                    result.push_function_parameter_slots(&parameter.parameter);
                }
                result.slots.extend(constructor.return_type(db));
            }
            TypeData::Function(function) => {
                result.slots.extend_from_slice(function.type_parameters(db));
                for parameter in function.parameters(db) {
                    result.push_function_parameter_slots(parameter);
                }
                result.push_return_type_slot(function.return_type(db));
            }
            TypeData::Interface(interface) => {
                result
                    .slots
                    .extend_from_slice(interface.type_parameters(db));
                result.slots.extend_from_slice(interface.extends(db));
                result.push_type_members_slots(interface.members(db));
            }
            TypeData::Module(module) => result.push_type_members_slots(module.members(db)),
            TypeData::Namespace(namespace) => {
                result.push_type_members_slots(namespace.members(db));
            }
            TypeData::Object(object) => {
                result.slots.extend(object.prototype(db));
                result.push_type_members_slots(object.members(db));
            }
            TypeData::Tuple(tuple) => {
                result
                    .slots
                    .extend(tuple.elements(db).iter().map(|element| element.ty));
            }
            TypeData::Generic(generic) => {
                result.slots.extend(generic.constraint(db));
                result.slots.extend(generic.default(db));
            }
            TypeData::Intersection(intersection) => {
                result.slots.extend_from_slice(intersection.types(db));
            }
            TypeData::Union(union) => result.slots.extend_from_slice(union.types(db)),
            TypeData::TypeOperator(operator) => result.slots.push(operator.ty(db)),
            TypeData::IndexedAccess(access) => {
                result.slots.extend([access.object(db), access.index(db)])
            }
            // The type parameter comes first so root-body substitution can
            // skip the declared parameter like it does for other binders.
            TypeData::MappedType(mapped) => result.slots.extend([
                *mapped.type_parameter(db),
                mapped.keys(db).operand(),
                mapped.ty(db),
            ]),
            TypeData::Extends(extends) => {
                result.slots.extend([
                    extends.check_type(db),
                    extends.extends_type(db),
                    extends.true_type(db),
                    extends.false_type(db),
                ]);
                result.slots.extend_from_slice(extends.infer_types(db));
            }
            TypeData::Literal(literal) => {
                if let Literal::Object(members) = literal.literal(db) {
                    result.push_type_members_slots(members);
                }
            }
            TypeData::InstanceOf(instance) => {
                result.slots.push(instance.ty(db));
                result.slots.extend_from_slice(instance.type_parameters(db));
            }
            TypeData::MergedReference(reference) => {
                result.slots.extend(reference.ty(db));
                result.slots.extend(reference.value_ty(db));
                result.slots.extend(reference.namespace_ty(db));
            }
            TypeData::TypeofExpression(expression) => {
                result.push_typeof_expression_slots(expression.expression(db));
            }
            TypeData::TypeofType(ty) => result.slots.push(ty.ty(db)),
            TypeData::TypeofValue(value) => result.slots.push(value.ty(db)),
            _ => {}
        }
        result
    }

    pub(crate) fn len(&self) -> usize {
        self.slots.len()
    }

    pub(crate) fn iter(
        &self,
    ) -> impl ExactSizeIterator<Item = TypeData<'db>> + DoubleEndedIterator + '_ {
        self.slots.iter().copied()
    }

    pub(crate) fn into_rebuilder(self) -> TypeDataSlotRebuilder<'db> {
        TypeDataSlotRebuilder {
            parent: self.parent,
            slots: self.slots,
        }
    }

    /// Pattern bindings precede the parameter type during reconstruction.
    fn push_function_parameter_slots(&mut self, parameter: &FunctionParameter<'db>) {
        match parameter {
            FunctionParameter::Named(parameter) => self.slots.push(parameter.ty),
            FunctionParameter::Pattern(parameter) => {
                self.slots
                    .extend(parameter.bindings.iter().map(|binding| binding.ty));
                self.slots.push(parameter.ty);
            }
        }
    }

    fn push_return_type_slot(&mut self, return_type: &ReturnType<'db>) {
        self.slots.push(match return_type {
            ReturnType::Type(ty) => *ty,
            ReturnType::Predicate(predicate) => predicate.ty,
            ReturnType::Asserts(asserts) => asserts.ty,
        });
    }

    fn push_type_members_slots(&mut self, members: &[TypeMember<'db>]) {
        for member in members {
            self.push_type_member_slots(member);
        }
    }

    /// Computed and index keys precede the member type during reconstruction.
    fn push_type_member_slots(&mut self, member: &TypeMember<'db>) {
        match &member.kind {
            TypeMemberKind::ComputedValue(ty)
            | TypeMemberKind::ComputedStatic(ty)
            | TypeMemberKind::ComputedValueNamed(_, ty)
            | TypeMemberKind::ComputedStaticNamed(_, ty)
            | TypeMemberKind::ConstAssertedComputedValue(ty)
            | TypeMemberKind::ConstAssertedComputedStatic(ty)
            | TypeMemberKind::ConstAssertedComputedValueNamed(_, ty)
            | TypeMemberKind::ConstAssertedComputedStaticNamed(_, ty)
            | TypeMemberKind::ConstAssertedIndexSignature(ty)
            | TypeMemberKind::IndexSignature(ty) => self.slots.push(*ty),
            TypeMemberKind::CallSignature
            | TypeMemberKind::ConstAssertedCallSignature
            | TypeMemberKind::ConstAssertedConstructor
            | TypeMemberKind::ConstAssertedGetter(_)
            | TypeMemberKind::ConstAssertedNamed(_)
            | TypeMemberKind::ConstAssertedNamedOptional(_)
            | TypeMemberKind::ConstAssertedNamedStatic(_)
            | TypeMemberKind::Constructor
            | TypeMemberKind::Getter(_)
            | TypeMemberKind::Named(_)
            | TypeMemberKind::NamedOptional(_)
            | TypeMemberKind::NamedStatic(_)
            | TypeMemberKind::ReadonlyNamed(_)
            | TypeMemberKind::ReadonlyNamedOptional(_) => {}
        }
        self.slots.push(member.ty);
    }

    /// Expression slots follow source evaluation order.
    fn push_typeof_expression_slots(&mut self, expression: &TypeofExpression<'db>) {
        match expression {
            TypeofExpression::Addition(expression) => {
                self.slots.extend([expression.left, expression.right]);
            }
            TypeofExpression::Await(expression) => self.slots.push(expression.argument),
            TypeofExpression::BitwiseNot(expression) => self.slots.push(expression.argument),
            TypeofExpression::Call(expression) => {
                self.slots.push(expression.callee);
                self.push_call_argument_slots(&expression.arguments);
            }
            TypeofExpression::CallArgument(expression) => {
                self.slots.push(expression.callee);
                self.push_call_argument_slots(&expression.arguments);
            }
            TypeofExpression::Parameter(expression) => self.slots.push(expression.function),
            TypeofExpression::ComputedMember(expression) => {
                self.slots.extend([expression.object, expression.member]);
            }
            TypeofExpression::Conditional(expression) => {
                self.slots
                    .extend([expression.test, expression.consequent, expression.alternate]);
            }
            TypeofExpression::DefaultedParameter(expression) => {
                self.slots.extend([expression.ty, expression.default]);
            }
            TypeofExpression::Destructure(expression) => self.slots.push(expression.ty),
            TypeofExpression::Index(expression)
            | TypeofExpression::OptionalChainIndex(expression) => {
                self.slots.push(expression.object);
            }
            TypeofExpression::IterableValueOf(expression) => self.slots.push(expression.ty),
            TypeofExpression::LogicalAnd(expression) => {
                self.slots.extend([expression.left, expression.right]);
            }
            TypeofExpression::LogicalOr(expression) => {
                self.slots.extend([expression.left, expression.right]);
            }
            TypeofExpression::New(expression) => {
                self.slots.push(expression.callee);
                self.push_call_argument_slots(&expression.arguments);
            }
            TypeofExpression::NullishCoalescing(expression) => {
                self.slots.extend([expression.left, expression.right]);
            }
            TypeofExpression::StaticMember(expression)
            | TypeofExpression::OptionalChainStaticMember(expression) => {
                self.slots.push(expression.object);
            }
            TypeofExpression::Super(expression) | TypeofExpression::This(expression) => {
                self.slots.push(expression.parent);
            }
            TypeofExpression::Typeof(expression) => self.slots.push(expression.argument),
            TypeofExpression::UnaryMinus(expression) => self.slots.push(expression.argument),
            TypeofExpression::WidenedLiteral(expression) => self.slots.push(expression.value),
        }
    }

    fn push_call_argument_slots(&mut self, arguments: &[CallArgumentType<'db>]) {
        self.slots
            .extend(arguments.iter().map(|argument| match argument {
                CallArgumentType::Argument(ty) | CallArgumentType::Spread(ty) => *ty,
            }));
    }

    /// Rebuilds the parent with replacements in slot order.
    ///
    /// Returns [`TypeTransformResult::InvalidRebuild`] if the replacement count
    /// does not match the slot count.
    pub(crate) fn rebuild(
        self,
        db: &'db dyn TypeDb,
        replacements: Vec<TypeData<'db>>,
    ) -> TypeTransformResult<TypeData<'db>> {
        self.into_rebuilder().rebuild(db, replacements)
    }
}

impl<'db> IntoIterator for TypeDataSlots<'db> {
    type Item = TypeData<'db>;
    type IntoIter = std::vec::IntoIter<Self::Item>;

    fn into_iter(self) -> Self::IntoIter {
        self.slots.into_iter()
    }
}

impl<'db> TypeDataSlotRebuilder<'db> {
    pub(crate) fn len(&self) -> usize {
        self.slots.len()
    }

    /// Returns the slots extracted from the parent, in rebuild order.
    pub(crate) fn slots(&self) -> &[TypeData<'db>] {
        &self.slots
    }

    /// Rebuilds the parent like [`Self::rebuild`], but returns it unchanged
    /// when every replacement equals its original slot and rebuilding would
    /// not normalize it.
    pub(crate) fn rebuild_if_changed(
        self,
        db: &'db dyn TypeDb,
        replacements: Vec<TypeData<'db>>,
    ) -> TypeTransformResult<TypeData<'db>> {
        if replacements == self.slots && !self.rebuild_normalizes(db) {
            return TypeTransformResult::Transformed(self.parent);
        }
        self.rebuild(db, replacements)
    }

    /// Returns whether rebuilding the parent from its own slots can produce a
    /// different type.
    ///
    /// Rebuilding flattens and deduplicates unions and intersections,
    /// collapses an instance without type arguments whose target is an
    /// instance or a union, and collapses an indexed access with an unknown
    /// operand.
    fn rebuild_normalizes(&self, db: &'db dyn TypeDb) -> bool {
        match self.parent {
            TypeData::Union(_) | TypeData::Intersection(_) => true,
            TypeData::IndexedAccess(access) => {
                is_unknown_operand(db, access.object(db))
                    || is_unknown_operand(db, access.index(db))
            }
            TypeData::InstanceOf(instance) => {
                instance.type_parameters(db).is_empty()
                    && matches!(
                        instance.ty(db),
                        TypeData::InstanceOf(_) | TypeData::Union(_)
                    )
            }
            _ => false,
        }
    }

    pub(crate) fn rebuild(
        self,
        db: &'db dyn TypeDb,
        replacements: Vec<TypeData<'db>>,
    ) -> TypeTransformResult<TypeData<'db>> {
        TypeDataSlotReplacements::new(replacements, self.slots.len())
            .and_then(|replacements| replacements.rebuild(db, self.parent))
            .map_or(
                TypeTransformResult::InvalidRebuild,
                TypeTransformResult::Transformed,
            )
    }
}

/// Replacement types consumed while rebuilding a parent from its slots.
struct TypeDataSlotReplacements<'db> {
    replacements: std::vec::IntoIter<TypeData<'db>>,
}

impl<'db> TypeDataSlotReplacements<'db> {
    /// Returns `None` unless there is one replacement for every extracted slot.
    fn new(replacements: Vec<TypeData<'db>>, slot_count: usize) -> Option<Self> {
        (replacements.len() == slot_count).then(|| Self {
            replacements: replacements.into_iter(),
        })
    }

    fn rebuild(mut self, db: &'db dyn TypeDb, parent: TypeData<'db>) -> Option<TypeData<'db>> {
        let rebuilt = match parent {
            TypeData::Class(class) => TypeData::Class(InternedClass::new(
                db,
                self.take_types(class.type_parameters(db).len())?,
                {
                    let ClassParents {
                        extends,
                        interface_bases,
                    } = class.parents(db);
                    ClassParents {
                        extends: self.take_optional_type(*extends)?,
                        interface_bases: self.take_types(interface_bases.len())?,
                    }
                },
                self.take_types(class.implements(db).len())?,
                self.rebuild_type_members(class.members(db))?,
                class.name(db).clone(),
                class.is_builtin(db),
                class.scope_id(db),
                class.contributions(db),
            )),
            TypeData::Constructor(constructor) => TypeData::Constructor(InternedConstructor::new(
                db,
                self.take_types(constructor.type_parameters(db).len())?,
                constructor
                    .parameters(db)
                    .iter()
                    .map(|parameter| {
                        Some(ConstructorParameter {
                            parameter: self.rebuild_function_parameter(&parameter.parameter)?,
                            accessibility: parameter.accessibility,
                        })
                    })
                    .collect::<Option<Box<[_]>>>()?,
                self.take_optional_type(constructor.return_type(db))?,
            )),
            TypeData::Function(function) => TypeData::Function(InternedFunction::new(
                db,
                self.take_types(function.type_parameters(db).len())?,
                function
                    .parameters(db)
                    .iter()
                    .map(|parameter| self.rebuild_function_parameter(parameter))
                    .collect::<Option<Box<[_]>>>()?,
                self.rebuild_return_type(function.return_type(db))?,
                function.is_async(db),
                function.name(db).clone(),
            )),
            TypeData::Interface(interface) => TypeData::Interface(InternedInterface::new(
                db,
                self.take_types(interface.type_parameters(db).len())?,
                self.take_types(interface.extends(db).len())?,
                self.rebuild_type_members(interface.members(db))?,
                interface.name(db).clone(),
                interface.scope_id(db),
                interface.contributions(db),
            )),
            TypeData::Module(module) => TypeData::Module(InternedModule::new(
                db,
                self.rebuild_type_members(module.members(db))?,
                module.name(db).clone(),
            )),
            TypeData::Namespace(namespace) => TypeData::Namespace(InternedNamespace::new(
                db,
                self.rebuild_type_members(namespace.members(db))?,
                namespace.path(db).clone(),
            )),
            TypeData::Object(object) => TypeData::Object(InternedObject::new(
                db,
                self.take_optional_type(object.prototype(db))?,
                self.rebuild_type_members(object.members(db))?,
                object.has_unknown_members(db),
                object.kind(db),
            )),
            TypeData::Tuple(tuple) => TypeData::Tuple(InternedTuple::new(
                db,
                tuple
                    .elements(db)
                    .iter()
                    .map(|element| {
                        let mut element = element.clone();
                        element.ty = self.take_type()?;
                        Some(element)
                    })
                    .collect::<Option<Box<[_]>>>()?,
                tuple.is_inferred_array(db),
            )),
            TypeData::Generic(generic) => TypeData::Generic(InternedGenericTypeParameter::new(
                db,
                generic.is_const(db),
                self.take_optional_type(generic.constraint(db))?,
                self.take_optional_type(generic.default(db))?,
                generic.name(db).clone(),
            )),
            TypeData::Intersection(intersection) => TypeData::intersection_from_types(
                db,
                self.take_types(intersection.types(db).len())?.into_vec(),
            ),
            TypeData::Union(union) => {
                TypeData::union_from_types(db, self.take_types(union.types(db).len())?.into_vec())
            }
            TypeData::TypeOperator(operator) => TypeData::TypeOperator(
                InternedTypeOperatorType::new(db, self.take_type()?, operator.operator(db)),
            ),
            TypeData::IndexedAccess(_) => {
                let object = self.take_type()?;
                let index = self.take_type()?;
                // Retaining an unknown operand lets recursive aliases build
                // Unknown[K][K]... instead of reaching a repeated lookup state.
                if is_unknown_operand(db, object) || is_unknown_operand(db, index) {
                    TypeData::Unknown
                } else {
                    TypeData::IndexedAccess(InternedIndexedAccessType::new(db, object, index))
                }
            }
            TypeData::MappedType(mapped) => TypeData::MappedType(InternedMappedType::new(
                db,
                self.take_type()?,
                match mapped.keys(db) {
                    MappedTypeKeys::Keyof(_) => MappedTypeKeys::Keyof(self.take_type()?),
                    MappedTypeKeys::Type(_) => MappedTypeKeys::Type(self.take_type()?),
                },
                self.take_type()?,
                mapped.readonly_modifier(db),
                mapped.optional_modifier(db),
            )),
            TypeData::Extends(extends) => TypeData::Extends(InternedExtendsType::new(
                db,
                self.take_type()?,
                self.take_type()?,
                self.take_type()?,
                self.take_type()?,
                self.take_types(extends.infer_types(db).len())?,
                extends.distributive(db),
            )),
            TypeData::Literal(literal) => TypeData::Literal(InternedLiteral::new(
                db,
                match literal.literal(db) {
                    Literal::Object(members) => {
                        Literal::Object(self.rebuild_type_members(members)?)
                    }
                    literal @ (Literal::BigInt(_)
                    | Literal::Boolean(_)
                    | Literal::Number(_)
                    | Literal::RegExp(_)
                    | Literal::String(_)
                    | Literal::Template(_)) => literal.clone(),
                },
            )),
            TypeData::InstanceOf(instance) => TypeData::instance_of(
                db,
                self.take_type()?,
                self.take_types(instance.type_parameters(db).len())?,
            ),
            TypeData::MergedReference(reference) => {
                TypeData::MergedReference(InternedMergedReference::new(
                    db,
                    self.take_optional_type(reference.ty(db))?,
                    self.take_optional_type(reference.value_ty(db))?,
                    self.take_optional_type(reference.namespace_ty(db))?,
                ))
            }
            TypeData::TypeofExpression(expression) => {
                TypeData::TypeofExpression(InternedTypeofExpression::new(
                    db,
                    self.rebuild_typeof_expression(expression.expression(db))?,
                ))
            }
            TypeData::TypeofType(_) => {
                TypeData::TypeofType(InternedTypeofType::new(db, self.take_type()?))
            }
            TypeData::TypeofValue(value) => TypeData::TypeofValue(InternedTypeofValue::new(
                db,
                self.take_type()?,
                value.identifier(db).clone(),
                value.scope_id(db),
            )),
            _ => parent,
        };
        self.finish(rebuilt)
    }

    fn take_type(&mut self) -> Option<TypeData<'db>> {
        self.replacements.next()
    }

    fn take_types(&mut self, count: usize) -> Option<Box<[TypeData<'db>]>> {
        (0..count).map(|_| self.take_type()).collect()
    }

    fn take_optional_type(
        &mut self,
        original: Option<TypeData<'db>>,
    ) -> Option<Option<TypeData<'db>>> {
        if original.is_some() {
            Some(Some(self.take_type()?))
        } else {
            Some(None)
        }
    }

    fn rebuild_function_parameter(
        &mut self,
        parameter: &FunctionParameter<'db>,
    ) -> Option<FunctionParameter<'db>> {
        Some(match parameter {
            FunctionParameter::Named(parameter) => {
                FunctionParameter::Named(NamedFunctionParameter {
                    name: parameter.name.clone(),
                    ty: self.take_type()?,
                    is_optional: parameter.is_optional,
                    is_rest: parameter.is_rest,
                })
            }
            FunctionParameter::Pattern(parameter) => {
                FunctionParameter::Pattern(PatternFunctionParameter {
                    bindings: parameter
                        .bindings
                        .iter()
                        .map(|binding| {
                            Some(FunctionParameterBinding {
                                name: binding.name.clone(),
                                ty: self.take_type()?,
                            })
                        })
                        .collect::<Option<Box<[_]>>>()?,
                    ty: self.take_type()?,
                    is_optional: parameter.is_optional,
                    is_rest: parameter.is_rest,
                })
            }
        })
    }

    fn rebuild_return_type(&mut self, return_type: &ReturnType<'db>) -> Option<ReturnType<'db>> {
        Some(match return_type {
            ReturnType::Type(_) => ReturnType::Type(self.take_type()?),
            ReturnType::Predicate(predicate) => ReturnType::Predicate(PredicateReturnType {
                parameter_name: predicate.parameter_name.clone(),
                ty: self.take_type()?,
            }),
            ReturnType::Asserts(asserts) => ReturnType::Asserts(AssertsReturnType {
                parameter_name: asserts.parameter_name.clone(),
                ty: self.take_type()?,
            }),
        })
    }

    fn rebuild_type_members(
        &mut self,
        members: &[TypeMember<'db>],
    ) -> Option<Box<[TypeMember<'db>]>> {
        members
            .iter()
            .map(|member| {
                Some(TypeMember {
                    kind: self.rebuild_type_member_kind(&member.kind)?,
                    ty: self.take_type()?,
                })
            })
            .collect()
    }

    fn rebuild_type_member_kind(
        &mut self,
        kind: &TypeMemberKind<'db>,
    ) -> Option<TypeMemberKind<'db>> {
        Some(match kind {
            TypeMemberKind::CallSignature => TypeMemberKind::CallSignature,
            TypeMemberKind::ComputedStatic(_) => TypeMemberKind::ComputedStatic(self.take_type()?),
            TypeMemberKind::ComputedStaticNamed(name, _) => {
                TypeMemberKind::ComputedStaticNamed(name.clone(), self.take_type()?)
            }
            TypeMemberKind::ComputedValue(_) => TypeMemberKind::ComputedValue(self.take_type()?),
            TypeMemberKind::ComputedValueNamed(name, _) => {
                TypeMemberKind::ComputedValueNamed(name.clone(), self.take_type()?)
            }
            TypeMemberKind::ConstAssertedCallSignature => {
                TypeMemberKind::ConstAssertedCallSignature
            }
            TypeMemberKind::ConstAssertedComputedStatic(_) => {
                TypeMemberKind::ConstAssertedComputedStatic(self.take_type()?)
            }
            TypeMemberKind::ConstAssertedComputedStaticNamed(name, _) => {
                TypeMemberKind::ConstAssertedComputedStaticNamed(name.clone(), self.take_type()?)
            }
            TypeMemberKind::ConstAssertedComputedValue(_) => {
                TypeMemberKind::ConstAssertedComputedValue(self.take_type()?)
            }
            TypeMemberKind::ConstAssertedComputedValueNamed(name, _) => {
                TypeMemberKind::ConstAssertedComputedValueNamed(name.clone(), self.take_type()?)
            }
            TypeMemberKind::ConstAssertedConstructor => TypeMemberKind::ConstAssertedConstructor,
            TypeMemberKind::ConstAssertedGetter(name) => {
                TypeMemberKind::ConstAssertedGetter(name.clone())
            }
            TypeMemberKind::ConstAssertedIndexSignature(_) => {
                TypeMemberKind::ConstAssertedIndexSignature(self.take_type()?)
            }
            TypeMemberKind::ConstAssertedNamed(name) => {
                TypeMemberKind::ConstAssertedNamed(name.clone())
            }
            TypeMemberKind::ConstAssertedNamedOptional(name) => {
                TypeMemberKind::ConstAssertedNamedOptional(name.clone())
            }
            TypeMemberKind::ConstAssertedNamedStatic(name) => {
                TypeMemberKind::ConstAssertedNamedStatic(name.clone())
            }
            TypeMemberKind::Constructor => TypeMemberKind::Constructor,
            TypeMemberKind::Getter(name) => TypeMemberKind::Getter(name.clone()),
            TypeMemberKind::IndexSignature(_) => TypeMemberKind::IndexSignature(self.take_type()?),
            TypeMemberKind::Named(name) => TypeMemberKind::Named(name.clone()),
            TypeMemberKind::NamedOptional(name) => TypeMemberKind::NamedOptional(name.clone()),
            TypeMemberKind::NamedStatic(name) => TypeMemberKind::NamedStatic(name.clone()),
            TypeMemberKind::ReadonlyNamed(name) => TypeMemberKind::ReadonlyNamed(name.clone()),
            TypeMemberKind::ReadonlyNamedOptional(name) => {
                TypeMemberKind::ReadonlyNamedOptional(name.clone())
            }
        })
    }

    fn rebuild_typeof_expression(
        &mut self,
        expression: &TypeofExpression<'db>,
    ) -> Option<TypeofExpression<'db>> {
        Some(match expression {
            TypeofExpression::Addition(_) => TypeofExpression::Addition(TypeofAdditionExpression {
                left: self.take_type()?,
                right: self.take_type()?,
            }),
            TypeofExpression::Await(_) => TypeofExpression::Await(TypeofAwaitExpression {
                argument: self.take_type()?,
            }),
            TypeofExpression::BitwiseNot(_) => {
                TypeofExpression::BitwiseNot(TypeofBitwiseNotExpression {
                    argument: self.take_type()?,
                })
            }
            TypeofExpression::Call(expression) => TypeofExpression::Call(TypeofCallExpression {
                callee: self.take_type()?,
                arguments: self.rebuild_call_arguments(&expression.arguments)?,
            }),
            TypeofExpression::CallArgument(expression) => {
                TypeofExpression::CallArgument(TypeofCallArgumentExpression {
                    callee: self.take_type()?,
                    arguments: self.rebuild_call_arguments(&expression.arguments)?,
                    index: expression.index,
                    is_constructor: expression.is_constructor,
                })
            }
            TypeofExpression::Parameter(expression) => {
                TypeofExpression::Parameter(TypeofParameterExpression {
                    function: self.take_type()?,
                    index: expression.index,
                    has_initializer: expression.has_initializer,
                })
            }
            TypeofExpression::ComputedMember(expression) => {
                TypeofExpression::ComputedMember(TypeofComputedMemberExpression {
                    object: self.take_type()?,
                    member: self.take_type()?,
                    is_optional_chain: expression.is_optional_chain,
                })
            }
            TypeofExpression::Conditional(_) => {
                TypeofExpression::Conditional(TypeofConditionalExpression {
                    test: self.take_type()?,
                    consequent: self.take_type()?,
                    alternate: self.take_type()?,
                })
            }
            TypeofExpression::DefaultedParameter(_) => {
                TypeofExpression::DefaultedParameter(TypeofDefaultedParameterExpression {
                    ty: self.take_type()?,
                    default: self.take_type()?,
                })
            }
            TypeofExpression::Destructure(expression) => {
                TypeofExpression::Destructure(TypeofDestructureExpression {
                    ty: self.take_type()?,
                    destructure_field: expression.destructure_field.clone(),
                })
            }
            TypeofExpression::Index(expression) => TypeofExpression::Index(TypeofIndexExpression {
                object: self.take_type()?,
                index: expression.index,
            }),
            TypeofExpression::OptionalChainIndex(expression) => {
                TypeofExpression::OptionalChainIndex(TypeofIndexExpression {
                    object: self.take_type()?,
                    index: expression.index,
                })
            }
            TypeofExpression::IterableValueOf(_) => {
                TypeofExpression::IterableValueOf(TypeofIterableValueOfExpression {
                    ty: self.take_type()?,
                })
            }
            TypeofExpression::LogicalAnd(_) => {
                TypeofExpression::LogicalAnd(TypeofLogicalAndExpression {
                    left: self.take_type()?,
                    right: self.take_type()?,
                })
            }
            TypeofExpression::LogicalOr(_) => {
                TypeofExpression::LogicalOr(TypeofLogicalOrExpression {
                    left: self.take_type()?,
                    right: self.take_type()?,
                })
            }
            TypeofExpression::New(expression) => TypeofExpression::New(TypeofNewExpression {
                callee: self.take_type()?,
                arguments: self.rebuild_call_arguments(&expression.arguments)?,
            }),
            TypeofExpression::NullishCoalescing(_) => {
                TypeofExpression::NullishCoalescing(TypeofNullishCoalescingExpression {
                    left: self.take_type()?,
                    right: self.take_type()?,
                })
            }
            TypeofExpression::StaticMember(expression) => {
                TypeofExpression::StaticMember(TypeofStaticMemberExpression {
                    object: self.take_type()?,
                    member: expression.member.clone(),
                })
            }
            TypeofExpression::OptionalChainStaticMember(expression) => {
                TypeofExpression::OptionalChainStaticMember(TypeofStaticMemberExpression {
                    object: self.take_type()?,
                    member: expression.member.clone(),
                })
            }
            TypeofExpression::Super(_) => TypeofExpression::Super(TypeofThisOrSuperExpression {
                parent: self.take_type()?,
            }),
            TypeofExpression::This(_) => TypeofExpression::This(TypeofThisOrSuperExpression {
                parent: self.take_type()?,
            }),
            TypeofExpression::Typeof(_) => TypeofExpression::Typeof(TypeofTypeofExpression {
                argument: self.take_type()?,
            }),
            TypeofExpression::UnaryMinus(_) => {
                TypeofExpression::UnaryMinus(TypeofUnaryMinusExpression {
                    argument: self.take_type()?,
                })
            }
            TypeofExpression::WidenedLiteral(expression) => {
                TypeofExpression::WidenedLiteral(TypeofWidenedLiteralExpression {
                    value: self.take_type()?,
                    is_return_type: expression.is_return_type,
                })
            }
        })
    }

    fn rebuild_call_arguments(
        &mut self,
        arguments: &[CallArgumentType<'db>],
    ) -> Option<Box<[CallArgumentType<'db>]>> {
        arguments
            .iter()
            .map(|argument| {
                Some(match argument {
                    CallArgumentType::Argument(_) => CallArgumentType::Argument(self.take_type()?),
                    CallArgumentType::Spread(_) => CallArgumentType::Spread(self.take_type()?),
                })
            })
            .collect()
    }

    /// Returns `rebuilt` only if reconstruction consumed every replacement.
    fn finish(self, rebuilt: TypeData<'db>) -> Option<TypeData<'db>> {
        self.replacements.as_slice().is_empty().then_some(rebuilt)
    }
}

#[derive(Clone, Debug, Eq, Hash, PartialEq, salsa::SalsaValue)]
pub enum Literal<'db> {
    BigInt(Text),
    Boolean(BooleanLiteral),
    Number(NumberLiteral),
    Object(Box<[TypeMember<'db>]>),
    RegExp(RegexpLiteral),
    String(StringLiteral),
    Template(Text),
}

#[derive(Clone, Debug, Eq, Hash, PartialEq, salsa::SalsaValue)]
pub enum ReturnType<'db> {
    Type(TypeData<'db>),
    Predicate(PredicateReturnType<'db>),
    Asserts(AssertsReturnType<'db>),
}

#[derive(Clone, Debug, Eq, Hash, PartialEq, salsa::SalsaValue)]
pub struct PredicateReturnType<'db> {
    pub parameter_name: Text,
    pub ty: TypeData<'db>,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq, salsa::SalsaValue)]
pub struct AssertsReturnType<'db> {
    pub parameter_name: Text,
    pub ty: TypeData<'db>,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq, salsa::SalsaValue)]
pub struct ConstructorParameter<'db> {
    pub parameter: FunctionParameter<'db>,
    pub accessibility: Option<raw::TypeMemberAccessibility>,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq, salsa::SalsaValue)]
pub enum FunctionParameter<'db> {
    Named(NamedFunctionParameter<'db>),
    Pattern(PatternFunctionParameter<'db>),
}

impl<'db> FunctionParameter<'db> {
    pub fn ty(&self) -> TypeData<'db> {
        match self {
            Self::Named(parameter) => parameter.ty,
            Self::Pattern(parameter) => parameter.ty,
        }
    }

    pub fn is_optional(&self) -> bool {
        match self {
            Self::Named(parameter) => parameter.is_optional,
            Self::Pattern(parameter) => parameter.is_optional,
        }
    }

    pub fn is_rest(&self) -> bool {
        match self {
            Self::Named(parameter) => parameter.is_rest,
            Self::Pattern(parameter) => parameter.is_rest,
        }
    }

    /// Returns whether this is a `this` parameter, which occupies no argument
    /// position.
    pub fn is_this(&self) -> bool {
        match self {
            Self::Named(parameter) => parameter.name.text() == "this",
            Self::Pattern(_) => false,
        }
    }
}

#[derive(Clone, Debug, Eq, Hash, PartialEq, salsa::SalsaValue)]
pub struct NamedFunctionParameter<'db> {
    pub name: Text,
    pub ty: TypeData<'db>,
    pub is_optional: bool,
    pub is_rest: bool,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq, salsa::SalsaValue)]
pub struct PatternFunctionParameter<'db> {
    pub bindings: Box<[FunctionParameterBinding<'db>]>,
    pub ty: TypeData<'db>,
    pub is_optional: bool,
    pub is_rest: bool,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq, salsa::SalsaValue)]
pub struct FunctionParameterBinding<'db> {
    pub name: Text,
    pub ty: TypeData<'db>,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq, salsa::SalsaValue)]
pub struct TupleElementType<'db> {
    pub ty: TypeData<'db>,
    pub name: Option<Text>,
    pub is_optional: bool,
    pub is_rest: bool,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq, salsa::SalsaValue)]
pub struct TypeMember<'db> {
    pub kind: TypeMemberKind<'db>,
    pub ty: TypeData<'db>,
}

/// Returns whether a member name or string literal needs escape handling before
/// it can be compared or used as a key.
///
/// Names and string literals keep their source spelling. The key `"\u0041"` is
/// stored as written rather than as `A`, so it would compare unequal to the
/// property `A` that it names. Quotes and line breaks also need escaping before
/// a consumer can insert the name into a double-quoted literal.
pub(crate) fn requires_escape_handling(text: &str) -> bool {
    text.contains(['\\', '"', '\n', '\r'])
}

const CUSTOM_STRINGIFICATION_MEMBER_NAMES: [&str; 3] = ["toLocaleString", "toString", "valueOf"];

/// The key a member contributes to `keyof`, and to a mapped type over `keyof T`.
#[derive(Clone, Copy, Debug)]
pub(crate) enum ProjectedKey<'a> {
    /// The key is the string literal type of this name.
    Name(&'a Text),
    /// The member has no key, as with a call signature.
    NoKey,
    /// The member has a key that can't be written as a string literal type,
    /// such as a computed key, an index signature, or a numeric name.
    Unsupported,
}

impl TypeMember<'_> {
    pub(crate) fn name(&self) -> Option<Text> {
        self.kind.name()
    }

    /// Returns the key this member contributes to `keyof`, and to a mapped
    /// type over `keyof T`.
    ///
    /// Numeric names are unsupported because member names don't record
    /// whether a numeric key was quoted. The two spellings have different
    /// `keyof` types: `keyof { 1: x }` is `1`, while `keyof { "1": x }` is
    /// `"1"`. Names that need escape handling are unsupported too; see
    /// [`requires_escape_handling`].
    pub(crate) fn projected_key(&self) -> ProjectedKey<'_> {
        let name = match self.kind.property_name() {
            Some(name) => name,
            None if self.kind.is_call_signature() => return ProjectedKey::NoKey,
            None => return ProjectedKey::Unsupported,
        };
        if requires_escape_handling(name.text())
            || name
                .text()
                .starts_with(|c: char| c.is_ascii_digit() || matches!(c, '.' | '-' | '+'))
        {
            return ProjectedKey::Unsupported;
        }
        ProjectedKey::Name(name)
    }

    /// Returns whether this member declares one of JavaScript's object
    /// conversion hooks.
    ///
    /// Classification is name-based. It does not resolve the member type or
    /// require the member to be callable.
    pub(crate) fn is_custom_stringification_member(&self) -> bool {
        CUSTOM_STRINGIFICATION_MEMBER_NAMES
            .iter()
            .any(|name| self.kind.has_name(name))
    }
}

#[derive(Clone, Debug, Eq, Hash, PartialEq, salsa::SalsaValue)]
pub enum TypeMemberKind<'db> {
    CallSignature,
    ComputedValue(TypeData<'db>),
    ComputedStatic(TypeData<'db>),
    ComputedValueNamed(Text, TypeData<'db>),
    ComputedStaticNamed(Text, TypeData<'db>),
    ConstAssertedCallSignature,
    ConstAssertedComputedValue(TypeData<'db>),
    ConstAssertedComputedStatic(TypeData<'db>),
    ConstAssertedComputedValueNamed(Text, TypeData<'db>),
    ConstAssertedComputedStaticNamed(Text, TypeData<'db>),
    ConstAssertedConstructor,
    ConstAssertedGetter(Text),
    ConstAssertedIndexSignature(TypeData<'db>),
    ConstAssertedNamed(Text),
    ConstAssertedNamedOptional(Text),
    ConstAssertedNamedStatic(Text),
    Constructor,
    Getter(Text),
    IndexSignature(TypeData<'db>),
    Named(Text),
    NamedOptional(Text),
    NamedStatic(Text),
    /// A [`Self::Named`] property declared `readonly`, or made readonly by a
    /// mapped type such as `Readonly<T>`. See
    /// [`crate::TypeMemberKind::ReadonlyNamed`].
    ReadonlyNamed(Text),
    /// A [`Self::NamedOptional`] property declared `readonly`, or made
    /// readonly by a mapped type such as `Readonly<T>`.
    ReadonlyNamedOptional(Text),
}

impl<'db> TypeMemberKind<'db> {
    pub fn has_name(&self, name: &str) -> bool {
        match self {
            Self::Constructor | Self::ConstAssertedConstructor => name == "constructor",
            Self::Getter(own_name)
            | Self::ConstAssertedGetter(own_name)
            | Self::ComputedValueNamed(own_name, _)
            | Self::ComputedStaticNamed(own_name, _)
            | Self::ConstAssertedComputedValueNamed(own_name, _)
            | Self::ConstAssertedComputedStaticNamed(own_name, _)
            | Self::Named(own_name)
            | Self::ConstAssertedNamed(own_name)
            | Self::NamedOptional(own_name)
            | Self::ConstAssertedNamedOptional(own_name)
            | Self::NamedStatic(own_name)
            | Self::ConstAssertedNamedStatic(own_name)
            | Self::ReadonlyNamed(own_name)
            | Self::ReadonlyNamedOptional(own_name) => own_name.text() == name,
            Self::CallSignature
            | Self::ComputedValue(_)
            | Self::ComputedStatic(_)
            | Self::ConstAssertedCallSignature
            | Self::ConstAssertedComputedValue(_)
            | Self::ConstAssertedComputedStatic(_)
            | Self::ConstAssertedIndexSignature(_)
            | Self::IndexSignature(_) => false,
        }
    }

    pub fn index_signature_type(&self) -> Option<TypeData<'db>> {
        match self {
            Self::IndexSignature(ty) | Self::ConstAssertedIndexSignature(ty) => Some(*ty),
            _ => None,
        }
    }

    pub fn is_static(&self) -> bool {
        matches!(
            self,
            Self::Constructor
                | Self::ConstAssertedConstructor
                | Self::ComputedStatic(_)
                | Self::ComputedStaticNamed(_, _)
                | Self::ConstAssertedComputedStatic(_)
                | Self::ConstAssertedComputedStaticNamed(_, _)
                | Self::NamedStatic(_)
                | Self::ConstAssertedNamedStatic(_)
        )
    }

    pub fn is_constructor(&self) -> bool {
        matches!(self, Self::Constructor | Self::ConstAssertedConstructor)
    }

    pub fn is_optional(&self) -> bool {
        matches!(
            self,
            Self::NamedOptional(_)
                | Self::ConstAssertedNamedOptional(_)
                | Self::ReadonlyNamedOptional(_)
        )
    }

    /// Returns whether this member is a property that can't be assigned
    /// through its type: one declared `readonly` or made readonly by a mapped
    /// type such as `Readonly<T>`, or a property of an object literal under an
    /// `as const` assertion, including one with a computed key.
    ///
    /// A getter is never readonly, because Biome doesn't collect setters.
    pub fn is_readonly(&self) -> bool {
        matches!(
            self,
            Self::ReadonlyNamed(_)
                | Self::ReadonlyNamedOptional(_)
                | Self::ConstAssertedComputedValue(_)
                | Self::ConstAssertedComputedStatic(_)
                | Self::ConstAssertedComputedValueNamed(_, _)
                | Self::ConstAssertedComputedStaticNamed(_, _)
                | Self::ConstAssertedIndexSignature(_)
                | Self::ConstAssertedNamed(_)
                | Self::ConstAssertedNamedOptional(_)
                | Self::ConstAssertedNamedStatic(_)
        )
    }

    pub fn is_const_asserted(&self) -> bool {
        matches!(
            self,
            Self::ConstAssertedCallSignature
                | Self::ConstAssertedComputedValue(_)
                | Self::ConstAssertedComputedStatic(_)
                | Self::ConstAssertedComputedValueNamed(_, _)
                | Self::ConstAssertedComputedStaticNamed(_, _)
                | Self::ConstAssertedConstructor
                | Self::ConstAssertedGetter(_)
                | Self::ConstAssertedIndexSignature(_)
                | Self::ConstAssertedNamed(_)
                | Self::ConstAssertedNamedOptional(_)
                | Self::ConstAssertedNamedStatic(_)
        )
    }

    pub fn with_optional(self) -> Self {
        match self {
            Self::Named(name) => Self::NamedOptional(name),
            Self::ConstAssertedNamed(name) => Self::ConstAssertedNamedOptional(name),
            Self::ReadonlyNamed(name) => Self::ReadonlyNamedOptional(name),
            other => other,
        }
    }

    pub fn without_optional(self) -> Self {
        match self {
            Self::NamedOptional(name) => Self::Named(name),
            Self::ConstAssertedNamedOptional(name) => Self::ConstAssertedNamed(name),
            Self::ReadonlyNamedOptional(name) => Self::ReadonlyNamed(name),
            other => other,
        }
    }

    /// Marks a named instance property as readonly and returns other kinds
    /// unchanged. See [`crate::TypeMemberKind::with_readonly`].
    pub fn with_readonly(self) -> Self {
        match self {
            Self::Named(name) => Self::ReadonlyNamed(name),
            Self::NamedOptional(name) => Self::ReadonlyNamedOptional(name),
            other => other,
        }
    }

    /// Makes a named instance property mutable, the opposite of
    /// [`Self::with_readonly`]: a `readonly` or `as const` property becomes a
    /// plain one. Other members are returned unchanged.
    pub fn without_readonly(self) -> Self {
        match self {
            Self::ReadonlyNamed(name) | Self::ConstAssertedNamed(name) => Self::Named(name),
            Self::ReadonlyNamedOptional(name) | Self::ConstAssertedNamedOptional(name) => {
                Self::NamedOptional(name)
            }
            Self::ConstAssertedComputedValueNamed(name, key) => Self::ComputedValueNamed(name, key),
            other => other,
        }
    }

    pub fn is_call_signature(&self) -> bool {
        matches!(self, Self::CallSignature | Self::ConstAssertedCallSignature)
    }

    pub fn name(&self) -> Option<Text> {
        match self {
            Self::CallSignature
            | Self::ComputedValue(_)
            | Self::ComputedStatic(_)
            | Self::ConstAssertedCallSignature
            | Self::ConstAssertedComputedValue(_)
            | Self::ConstAssertedComputedStatic(_)
            | Self::ConstAssertedIndexSignature(_)
            | Self::IndexSignature(_) => None,
            Self::ConstAssertedConstructor | Self::Constructor => {
                Some(Text::new_static("constructor"))
            }
            Self::ConstAssertedGetter(name)
            | Self::ConstAssertedComputedValueNamed(name, _)
            | Self::ConstAssertedComputedStaticNamed(name, _)
            | Self::ConstAssertedNamed(name)
            | Self::ConstAssertedNamedOptional(name)
            | Self::ConstAssertedNamedStatic(name)
            | Self::Getter(name)
            | Self::ComputedValueNamed(name, _)
            | Self::ComputedStaticNamed(name, _)
            | Self::Named(name)
            | Self::NamedOptional(name)
            | Self::NamedStatic(name)
            | Self::ReadonlyNamed(name)
            | Self::ReadonlyNamedOptional(name) => Some(name.clone()),
        }
    }

    /// Returns the name of an instance property or getter, including optional
    /// and readonly properties and those of an `as const` object. These are
    /// the members that `keyof` lists and that `"name" in value` tests.
    ///
    /// Static members, constructors, signatures, and members with computed
    /// keys return `None`, even when they have a name.
    pub fn property_name(&self) -> Option<&Text> {
        match self {
            Self::Getter(name)
            | Self::ConstAssertedGetter(name)
            | Self::Named(name)
            | Self::ConstAssertedNamed(name)
            | Self::NamedOptional(name)
            | Self::ConstAssertedNamedOptional(name)
            | Self::ReadonlyNamed(name)
            | Self::ReadonlyNamedOptional(name) => Some(name),
            Self::CallSignature
            | Self::ComputedValue(_)
            | Self::ComputedStatic(_)
            | Self::ComputedValueNamed(_, _)
            | Self::ComputedStaticNamed(_, _)
            | Self::ConstAssertedCallSignature
            | Self::ConstAssertedComputedValue(_)
            | Self::ConstAssertedComputedStatic(_)
            | Self::ConstAssertedComputedValueNamed(_, _)
            | Self::ConstAssertedComputedStaticNamed(_, _)
            | Self::ConstAssertedConstructor
            | Self::ConstAssertedIndexSignature(_)
            | Self::ConstAssertedNamedStatic(_)
            | Self::Constructor
            | Self::IndexSignature(_)
            | Self::NamedStatic(_) => None,
        }
    }

    pub fn computed_name(&self) -> Option<&str> {
        match self {
            Self::ComputedStaticNamed(name, _)
            | Self::ConstAssertedComputedStaticNamed(name, _)
            | Self::ComputedValueNamed(name, _)
            | Self::ConstAssertedComputedValueNamed(name, _) => Some(name.text()),
            _ => None,
        }
    }

    pub fn computed_value_type(&self) -> Option<TypeData<'db>> {
        match self {
            Self::ComputedValue(ty)
            | Self::ComputedStatic(ty)
            | Self::ComputedValueNamed(_, ty)
            | Self::ComputedStaticNamed(_, ty)
            | Self::ConstAssertedComputedValue(ty)
            | Self::ConstAssertedComputedStatic(ty)
            | Self::ConstAssertedComputedStaticNamed(_, ty)
            | Self::ConstAssertedComputedValueNamed(_, ty) => Some(*ty),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Eq, Hash, PartialEq, salsa::SalsaValue)]
pub enum TypeofExpression<'db> {
    Addition(TypeofAdditionExpression<'db>),
    Await(TypeofAwaitExpression<'db>),
    BitwiseNot(TypeofBitwiseNotExpression<'db>),
    Call(TypeofCallExpression<'db>),
    CallArgument(TypeofCallArgumentExpression<'db>),
    ComputedMember(TypeofComputedMemberExpression<'db>),
    Conditional(TypeofConditionalExpression<'db>),
    DefaultedParameter(TypeofDefaultedParameterExpression<'db>),
    Destructure(TypeofDestructureExpression<'db>),
    Index(TypeofIndexExpression<'db>),
    OptionalChainIndex(TypeofIndexExpression<'db>),
    IterableValueOf(TypeofIterableValueOfExpression<'db>),
    LogicalAnd(TypeofLogicalAndExpression<'db>),
    LogicalOr(TypeofLogicalOrExpression<'db>),
    New(TypeofNewExpression<'db>),
    NullishCoalescing(TypeofNullishCoalescingExpression<'db>),
    Parameter(TypeofParameterExpression<'db>),
    StaticMember(TypeofStaticMemberExpression<'db>),
    OptionalChainStaticMember(TypeofStaticMemberExpression<'db>),
    Super(TypeofThisOrSuperExpression<'db>),
    This(TypeofThisOrSuperExpression<'db>),
    Typeof(TypeofTypeofExpression<'db>),
    UnaryMinus(TypeofUnaryMinusExpression<'db>),
    WidenedLiteral(TypeofWidenedLiteralExpression<'db>),
}

#[derive(Clone, Debug, Eq, Hash, PartialEq, salsa::SalsaValue)]
pub struct TypeofAdditionExpression<'db> {
    pub left: TypeData<'db>,
    pub right: TypeData<'db>,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq, salsa::SalsaValue)]
pub struct TypeofAwaitExpression<'db> {
    pub argument: TypeData<'db>,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq, salsa::SalsaValue)]
pub struct TypeofBitwiseNotExpression<'db> {
    pub argument: TypeData<'db>,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq, salsa::SalsaValue)]
pub struct TypeofCallExpression<'db> {
    pub callee: TypeData<'db>,
    pub arguments: Box<[CallArgumentType<'db>]>,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq, salsa::SalsaValue)]
pub struct TypeofCallArgumentExpression<'db> {
    pub callee: TypeData<'db>,
    pub arguments: Box<[CallArgumentType<'db>]>,
    pub index: u16,
    pub is_constructor: bool,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq, salsa::SalsaValue)]
pub struct TypeofParameterExpression<'db> {
    pub function: TypeData<'db>,
    pub index: u16,
    pub has_initializer: bool,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq, salsa::SalsaValue)]
pub struct TypeofDefaultedParameterExpression<'db> {
    pub ty: TypeData<'db>,
    pub default: TypeData<'db>,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq, salsa::SalsaValue)]
pub struct TypeofConditionalExpression<'db> {
    pub test: TypeData<'db>,
    pub consequent: TypeData<'db>,
    pub alternate: TypeData<'db>,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq, salsa::SalsaValue)]
pub struct TypeofDestructureExpression<'db> {
    pub ty: TypeData<'db>,
    pub destructure_field: raw::DestructureField,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq, salsa::SalsaValue)]
pub struct TypeofIterableValueOfExpression<'db> {
    pub ty: TypeData<'db>,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq, salsa::SalsaValue)]
pub struct TypeofLogicalAndExpression<'db> {
    pub left: TypeData<'db>,
    pub right: TypeData<'db>,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq, salsa::SalsaValue)]
pub struct TypeofLogicalOrExpression<'db> {
    pub left: TypeData<'db>,
    pub right: TypeData<'db>,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq, salsa::SalsaValue)]
pub struct TypeofNewExpression<'db> {
    pub callee: TypeData<'db>,
    pub arguments: Box<[CallArgumentType<'db>]>,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq, salsa::SalsaValue)]
pub enum CallArgumentType<'db> {
    Argument(TypeData<'db>),
    Spread(TypeData<'db>),
}

#[derive(Clone, Debug, Eq, Hash, PartialEq, salsa::SalsaValue)]
pub struct TypeofComputedMemberExpression<'db> {
    pub object: TypeData<'db>,
    pub member: TypeData<'db>,
    pub is_optional_chain: bool,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq, salsa::SalsaValue)]
pub struct TypeofIndexExpression<'db> {
    pub object: TypeData<'db>,
    pub index: usize,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq, salsa::SalsaValue)]
pub struct TypeofNullishCoalescingExpression<'db> {
    pub left: TypeData<'db>,
    pub right: TypeData<'db>,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq, salsa::SalsaValue)]
pub struct TypeofStaticMemberExpression<'db> {
    pub object: TypeData<'db>,
    pub member: Text,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq, salsa::SalsaValue)]
pub struct TypeofThisOrSuperExpression<'db> {
    pub parent: TypeData<'db>,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq, salsa::SalsaValue)]
pub struct TypeofTypeofExpression<'db> {
    pub argument: TypeData<'db>,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq, salsa::SalsaValue)]
pub struct TypeofUnaryMinusExpression<'db> {
    pub argument: TypeData<'db>,
}

/// The inferred counterpart of
/// [`raw::TypeofWidenedLiteralExpression`](crate::TypeofWidenedLiteralExpression).
#[derive(Clone, Debug, Eq, Hash, PartialEq, salsa::SalsaValue)]
pub struct TypeofWidenedLiteralExpression<'db> {
    pub value: TypeData<'db>,
    pub is_return_type: bool,
}

#[salsa::interned]
#[derive(Debug)]
pub struct InternedFunction<'db> {
    pub type_parameters: Box<[TypeData<'db>]>,
    pub parameters: Box<[FunctionParameter<'db>]>,
    pub return_type: ReturnType<'db>,
    #[returns(copy)]
    pub is_async: bool,
    pub name: Option<Text>,
}

impl<'db> InternedFunction<'db> {
    pub(crate) fn intersection_with(self, db: &'db dyn TypeDb, other: Self) -> Self {
        let return_type = match (self.return_type(db), other.return_type(db)) {
            (ReturnType::Type(left), ReturnType::Type(right)) => {
                ReturnType::Type(TypeData::union_from_types(db, Vec::from([*left, *right])))
            }
            _ => ReturnType::Type(TypeData::Boolean),
        };

        Self::new(db, Box::default(), Box::default(), return_type, false, None)
    }

    pub fn returns_promise(self, db: &'db dyn TypeDb) -> bool {
        match self.return_type(db) {
            ReturnType::Type(ty) => ty.is_promise_instance(db),
            ReturnType::Predicate(_) | ReturnType::Asserts(_) => false,
        }
    }
}

#[salsa::interned]
#[derive(Debug)]
pub struct InternedClass<'db> {
    pub type_parameters: Box<[TypeData<'db>]>,
    pub parents: ClassParents<'db>,
    pub implements: Box<[TypeData<'db>]>,
    pub members: Box<[TypeMember<'db>]>,
    pub name: Option<Text>,
    #[returns(copy)]
    pub is_builtin: bool,
    /// The scope that the class opens, or `None` for a class without one.
    /// Two classes with the same contents and different scopes are different
    /// values. See [`crate::type_data::Class::scope_id`].
    #[returns(copy)]
    pub scope_id: Option<ScopeId>,
    /// Counts the leading [`ClassParents::interface_bases`] that are
    /// contributions. A contribution is a handle to an interface that a
    /// module augmentation, a `declare global` block, or a declaration
    /// script in another module merges into this class. TypeScript counts
    /// their members as the class's own, so member lookup searches them
    /// before the parent class and merges their method overloads with the
    /// class's. Every other reader treats them as interface bases.
    #[returns(copy)]
    pub contributions: usize,
}

/// The types that a class inherits from: its parent class and the bases of
/// the interfaces merged into it.
///
/// The parents are grouped so that every reader destructures this struct and
/// handles each kind of parent. A reader that ignores the interface bases of
/// a class reports the members the class inherits from them as missing.
#[derive(Clone, Debug, Default, Eq, Hash, PartialEq, salsa::SalsaValue)]
pub struct ClassParents<'db> {
    /// The parent class, as `C` in `class N extends C {}`. It is a value. The
    /// instances of the class inherit the members of its instances, and the
    /// class inherits its static members.
    pub extends: Option<TypeData<'db>>,
    /// The instance types that the `extends` clauses of the interfaces merged
    /// into the class name, as `A` for `interface N extends A {}` next to
    /// `class N {}`, which give only instance-side members. See
    /// [`crate::type_data::Class::interface_bases`]. The first
    /// [`InternedClass::contributions`] of them are the interfaces that other
    /// modules merge into the class.
    pub interface_bases: Box<[TypeData<'db>]>,
}

#[salsa::interned]
#[derive(Debug)]
pub struct InternedConstructor<'db> {
    pub type_parameters: Box<[TypeData<'db>]>,
    pub parameters: Box<[ConstructorParameter<'db>]>,
    #[returns(copy)]
    pub return_type: Option<TypeData<'db>>,
}

impl<'db> InternedConstructor<'db> {
    pub fn accepts_argument_count(self, db: &'db dyn TypeDb, argument_count: usize) -> bool {
        let parameters = self.parameters(db);
        let required_count = parameters
            .iter()
            .filter(|parameter| {
                !parameter.parameter.is_optional() && !parameter.parameter.is_rest()
            })
            .count();
        let has_rest = parameters
            .iter()
            .any(|parameter| parameter.parameter.is_rest());

        required_count <= argument_count && (has_rest || argument_count <= parameters.len())
    }
}

#[salsa::interned]
#[derive(Debug)]
pub struct InternedInterface<'db> {
    pub type_parameters: Box<[TypeData<'db>]>,
    pub extends: Box<[TypeData<'db>]>,
    pub members: Box<[TypeMember<'db>]>,
    pub name: Text,
    /// The scope that the interface opens, or `None` for an interface without
    /// one. Two interfaces with the same contents and different scopes are
    /// different values. See [`crate::type_data::Interface::scope_id`].
    #[returns(copy)]
    pub scope_id: Option<ScopeId>,
    /// Counts the leading [`Self::extends`] entries that are contributions.
    /// A contribution is a handle to an interface that a module
    /// augmentation, a `declare global` block, or a declaration script in
    /// another module merges into this interface. TypeScript counts their
    /// members as the interface's own, so member lookup merges their method
    /// overloads with the interface's. Every other reader treats them as
    /// `extends` clauses.
    #[returns(copy)]
    pub contributions: usize,
}

#[salsa::interned]
#[derive(Debug)]
pub struct InternedObject<'db> {
    #[returns(copy)]
    pub prototype: Option<TypeData<'db>>,
    pub members: Box<[TypeMember<'db>]>,

    /// Whether the object may carry members beyond those in `members`.
    ///
    /// See [`crate::type_data::Object::has_unknown_members`].
    #[returns(copy)]
    pub has_unknown_members: bool,

    /// See [`crate::type_data::Object::kind`].
    #[returns(copy)]
    pub kind: ObjectKind,
}

#[salsa::interned]
#[derive(Debug)]
pub struct InternedUnion<'db> {
    pub types: Box<[TypeData<'db>]>,
}

#[salsa::interned]
#[derive(Debug)]
pub struct InternedIntersection<'db> {
    pub types: Box<[TypeData<'db>]>,
}

#[salsa::interned]
#[derive(Debug)]
pub struct InternedTuple<'db> {
    pub elements: Box<[TupleElementType<'db>]>,
    /// Whether these elements describe an ordinary mutable array expression.
    /// See [`raw::Tuple::is_inferred_array`] for examples.
    #[returns(copy)]
    pub is_inferred_array: bool,
}

#[salsa::interned]
#[derive(Debug)]
pub struct InternedModule<'db> {
    pub members: Box<[TypeMember<'db>]>,
    pub name: Text,
}

#[salsa::interned]
#[derive(Debug)]
pub struct InternedNamespace<'db> {
    pub members: Box<[TypeMember<'db>]>,
    pub path: raw::Path,
}

#[salsa::interned]
#[derive(Debug)]
pub struct InternedLiteral<'db> {
    pub literal: Literal<'db>,
}

#[salsa::interned]
#[derive(Debug)]
pub struct InternedTypeInstance<'db> {
    #[returns(copy)]
    pub ty: TypeData<'db>,
    pub type_parameters: Box<[TypeData<'db>]>,
}

#[salsa::interned]
#[derive(Debug)]
pub struct InternedMergedReference<'db> {
    #[returns(copy)]
    pub ty: Option<TypeData<'db>>,
    #[returns(copy)]
    pub value_ty: Option<TypeData<'db>>,
    #[returns(copy)]
    pub namespace_ty: Option<TypeData<'db>>,
}

impl<'db> InternedMergedReference<'db> {
    /// Returns the types stored in this merged reference.
    ///
    /// Missing parts are skipped. The order is type, value, then namespace.
    pub fn targets(self, db: &'db dyn TypeDb) -> impl Iterator<Item = TypeData<'db>> {
        // Preserve the raw merged-reference order: type, value, then namespace.
        // If future lookups need a narrower target set, this is the single place to change it.
        [self.ty(db), self.value_ty(db), self.namespace_ty(db)]
            .into_iter()
            .flatten()
    }
}

#[salsa::interned]
#[derive(Debug)]
pub struct InternedGenericTypeParameter<'db> {
    #[returns(copy)]
    pub is_const: bool,
    #[returns(copy)]
    pub constraint: Option<TypeData<'db>>,
    #[returns(copy)]
    pub default: Option<TypeData<'db>>,
    pub name: Text,
}

#[salsa::interned]
#[derive(Debug)]
pub struct LocalTypeHandle<'db> {
    #[returns(copy)]
    pub module: ModuleKey,
    #[returns(copy)]
    pub type_id: LocalTypeId,
}

#[salsa::interned]
#[derive(Debug)]
pub struct InternedTypeOperatorType<'db> {
    #[returns(copy)]
    pub ty: TypeData<'db>,
    #[returns(copy)]
    pub operator: raw::TypeOperator,
}

/// The object and index types of a TypeScript indexed access, stored in the
/// database. See [`raw::IndexedAccessType`] for an example of the two operands.
#[salsa::interned]
#[derive(Debug)]
pub struct InternedIndexedAccessType<'db> {
    #[returns(copy)]
    pub object: TypeData<'db>,
    #[returns(copy)]
    pub index: TypeData<'db>,
}

/// The operands of a TypeScript conditional type, stored in the database. See
/// [`raw::ExtendsType`] for an example.
#[salsa::interned]
#[derive(Debug)]
pub struct InternedExtendsType<'db> {
    #[returns(copy)]
    pub check_type: TypeData<'db>,
    #[returns(copy)]
    pub extends_type: TypeData<'db>,
    #[returns(copy)]
    pub true_type: TypeData<'db>,
    #[returns(copy)]
    pub false_type: TypeData<'db>,
    /// Generics declared by `infer` inside `extends_type`.
    #[returns(ref)]
    pub infer_types: Box<[TypeData<'db>]>,
    /// Whether the check type was a bare type parameter when declared.
    #[returns(copy)]
    pub distributive: bool,
}

impl<'db> InternedIndexedAccessType<'db> {
    /// Evaluates `T[keyof T]` to the types of `T`'s properties.
    ///
    /// Returns `None` for other indexed accesses, and when `T` has members other
    /// than required properties, because those would contribute types that this
    /// evaluation does not model.
    ///
    /// ```ts
    /// interface WeakKeyTypes { object: object; symbol: symbol }
    /// type WeakKey = WeakKeyTypes[keyof WeakKeyTypes]; // object | symbol
    /// ```
    pub fn keyof_property_types(self, db: &'db dyn TypeDb) -> Option<Box<[TypeData<'db>]>> {
        let object = self.object(db);
        let TypeData::TypeOperator(operator) = self.index(db) else {
            return None;
        };
        if operator.operator(db) != raw::TypeOperator::Keyof || operator.ty(db) != object {
            return None;
        }
        let target = match object {
            TypeData::InstanceOf(instance) if instance.type_parameters(db).is_empty() => {
                instance.ty(db)
            }
            object => object,
        };
        let members = match target.expand_canonical_global(db) {
            TypeData::Interface(interface) if interface.extends(db).is_empty() => {
                interface.members(db).as_ref()
            }
            TypeData::Object(object) => object.members(db).as_ref(),
            _ => return None,
        };
        members
            .iter()
            .map(|member| {
                matches!(
                    member.kind,
                    TypeMemberKind::Named(_) | TypeMemberKind::ReadonlyNamed(_)
                )
                .then_some(member.ty)
            })
            .collect()
    }
}

/// The parts of a TypeScript mapped type, stored in the database. See
/// [`raw::MappedType`] for an example of the parts.
#[salsa::interned]
#[derive(Debug)]
pub struct InternedMappedType<'db> {
    #[returns(ref)]
    pub type_parameter: TypeData<'db>,
    #[returns(copy)]
    pub keys: MappedTypeKeys<'db>,
    #[returns(copy)]
    pub ty: TypeData<'db>,
    #[returns(copy)]
    pub readonly_modifier: Option<raw::MappedTypeModifier>,
    #[returns(copy)]
    pub optional_modifier: Option<raw::MappedTypeModifier>,
}

/// The keys iterated by a mapped type. See [`raw::MappedTypeKeys`] for why
/// `Keyof` stores the operand of `keyof` rather than the keys.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, salsa::SalsaValue)]
pub enum MappedTypeKeys<'db> {
    Keyof(TypeData<'db>),
    Type(TypeData<'db>),
}

impl<'db> MappedTypeKeys<'db> {
    /// Returns the stored type: the operand `T` for `keyof T`, or the key type
    /// itself otherwise.
    pub fn operand(self) -> TypeData<'db> {
        match self {
            Self::Keyof(ty) | Self::Type(ty) => ty,
        }
    }

    /// Returns whether these keys cannot be enumerated whatever substitutions
    /// are applied first.
    ///
    /// Indexing with a literal, as in `[K in T[0]]` or `[K in keyof T["key"]]`,
    /// normalizes to unknown, so the mapped type cannot be evaluated.
    pub fn are_never_enumerable(self, db: &'db dyn TypeDb) -> bool {
        matches!(
            self.operand(),
            TypeData::IndexedAccess(access) if access.index(db).is_never_supported_index()
        )
    }
}

#[salsa::interned]
#[derive(Debug)]
pub struct InternedTypeofExpression<'db> {
    pub expression: TypeofExpression<'db>,
}

#[salsa::interned]
#[derive(Debug)]
pub struct InternedTypeofType<'db> {
    #[returns(copy)]
    pub ty: TypeData<'db>,
}

#[salsa::interned]
#[derive(Debug)]
pub struct InternedTypeofValue<'db> {
    #[returns(copy)]
    pub ty: TypeData<'db>,
    pub identifier: Text,
    #[returns(copy)]
    pub scope_id: Option<ScopeId>,
}

fn convert_references<'db>(
    db: &'db dyn TypeDb,
    references: &[raw::TypeReference],
    resolve_reference: &mut ReferenceResolver<'db, '_>,
) -> Box<[TypeData<'db>]> {
    let _ = db;
    references.iter().map(resolve_reference).collect()
}

fn convert_type_members<'db>(
    db: &'db dyn TypeDb,
    members: &[raw::TypeMember],
    resolve_reference: &mut ReferenceResolver<'db, '_>,
    mut resolve_member: Option<&mut ReferenceResolver<'db, '_>>,
) -> Box<[TypeMember<'db>]> {
    members
        .iter()
        .map(|member| TypeMember {
            kind: convert_type_member_kind(db, &member.kind, resolve_reference),
            ty: match resolve_member.as_deref_mut() {
                Some(resolve_member) => resolve_member(&member.ty),
                None => resolve_reference(&member.ty),
            },
        })
        .collect()
}

fn convert_type_member_kind<'db>(
    db: &'db dyn TypeDb,
    kind: &raw::TypeMemberKind,
    resolve_reference: &mut ReferenceResolver<'db, '_>,
) -> TypeMemberKind<'db> {
    let _ = db;
    match kind {
        raw::TypeMemberKind::CallSignature => TypeMemberKind::CallSignature,
        raw::TypeMemberKind::ComputedStatic(ty) => {
            let resolved = resolve_reference(ty);
            well_known_symbol_name(resolved)
                .map_or(TypeMemberKind::ComputedStatic(resolved), |name| {
                    TypeMemberKind::ComputedStaticNamed(name, resolved)
                })
        }
        raw::TypeMemberKind::ComputedValue(ty) => {
            let resolved = resolve_reference(ty);
            well_known_symbol_name(resolved)
                .map_or(TypeMemberKind::ComputedValue(resolved), |name| {
                    TypeMemberKind::ComputedValueNamed(name, resolved)
                })
        }
        raw::TypeMemberKind::ConstAssertedCallSignature => {
            TypeMemberKind::ConstAssertedCallSignature
        }
        raw::TypeMemberKind::ConstAssertedComputedStatic(ty) => {
            let resolved = resolve_reference(ty);
            well_known_symbol_name(resolved).map_or(
                TypeMemberKind::ConstAssertedComputedStatic(resolved),
                |name| TypeMemberKind::ConstAssertedComputedStaticNamed(name, resolved),
            )
        }
        raw::TypeMemberKind::ConstAssertedComputedValue(ty) => {
            let resolved = resolve_reference(ty);
            well_known_symbol_name(resolved).map_or(
                TypeMemberKind::ConstAssertedComputedValue(resolved),
                |name| TypeMemberKind::ConstAssertedComputedValueNamed(name, resolved),
            )
        }
        raw::TypeMemberKind::ConstAssertedConstructor => TypeMemberKind::ConstAssertedConstructor,
        raw::TypeMemberKind::ConstAssertedGetter(name) => {
            TypeMemberKind::ConstAssertedGetter(name.clone())
        }
        raw::TypeMemberKind::ConstAssertedIndexSignature(ty) => {
            TypeMemberKind::ConstAssertedIndexSignature(resolve_reference(ty))
        }
        raw::TypeMemberKind::ConstAssertedNamed(name) => {
            TypeMemberKind::ConstAssertedNamed(name.clone())
        }
        raw::TypeMemberKind::ConstAssertedNamedOptional(name) => {
            TypeMemberKind::ConstAssertedNamedOptional(name.clone())
        }
        raw::TypeMemberKind::ConstAssertedNamedStatic(name) => {
            TypeMemberKind::ConstAssertedNamedStatic(name.clone())
        }
        raw::TypeMemberKind::Constructor => TypeMemberKind::Constructor,
        raw::TypeMemberKind::Getter(name) => TypeMemberKind::Getter(name.clone()),
        raw::TypeMemberKind::IndexSignature(ty) => {
            TypeMemberKind::IndexSignature(resolve_reference(ty))
        }
        raw::TypeMemberKind::Named(name) => TypeMemberKind::Named(name.clone()),
        raw::TypeMemberKind::NamedOptional(name) => TypeMemberKind::NamedOptional(name.clone()),
        raw::TypeMemberKind::NamedStatic(name) => TypeMemberKind::NamedStatic(name.clone()),
        raw::TypeMemberKind::ReadonlyNamed(name) => TypeMemberKind::ReadonlyNamed(name.clone()),
        raw::TypeMemberKind::ReadonlyNamedOptional(name) => {
            TypeMemberKind::ReadonlyNamedOptional(name.clone())
        }
    }
}

fn convert_constructor_parameters<'db>(
    db: &'db dyn TypeDb,
    parameters: &[raw::ConstructorParameter],
    resolve_reference: &mut ReferenceResolver<'db, '_>,
) -> Box<[ConstructorParameter<'db>]> {
    parameters
        .iter()
        .map(|parameter| ConstructorParameter {
            parameter: convert_function_parameter(db, &parameter.parameter, resolve_reference),
            accessibility: parameter.accessibility,
        })
        .collect()
}

fn convert_function_parameters<'db>(
    db: &'db dyn TypeDb,
    parameters: &[raw::FunctionParameter],
    resolve_reference: &mut ReferenceResolver<'db, '_>,
) -> Box<[FunctionParameter<'db>]> {
    parameters
        .iter()
        .map(|parameter| convert_function_parameter(db, parameter, resolve_reference))
        .collect()
}

fn convert_function_parameter<'db>(
    db: &'db dyn TypeDb,
    parameter: &raw::FunctionParameter,
    resolve_reference: &mut ReferenceResolver<'db, '_>,
) -> FunctionParameter<'db> {
    let _ = db;
    match parameter {
        raw::FunctionParameter::Named(named) => FunctionParameter::Named(NamedFunctionParameter {
            name: named.name.clone(),
            ty: resolve_reference(&named.ty),
            is_optional: named.is_optional,
            is_rest: named.is_rest,
        }),
        raw::FunctionParameter::Pattern(pattern) => {
            FunctionParameter::Pattern(PatternFunctionParameter {
                bindings: pattern
                    .bindings
                    .iter()
                    .map(|binding| FunctionParameterBinding {
                        name: binding.name.clone(),
                        ty: resolve_reference(&binding.ty),
                    })
                    .collect(),
                ty: resolve_reference(&pattern.ty),
                is_optional: pattern.is_optional,
                is_rest: pattern.is_rest,
            })
        }
    }
}

fn convert_return_type<'db>(
    db: &'db dyn TypeDb,
    return_type: &raw::ReturnType,
    resolve_reference: &mut ReferenceResolver<'db, '_>,
) -> ReturnType<'db> {
    let _ = db;
    match return_type {
        raw::ReturnType::Type(ty) => ReturnType::Type(resolve_reference(ty)),
        raw::ReturnType::Predicate(predicate) => ReturnType::Predicate(PredicateReturnType {
            parameter_name: predicate.parameter_name.clone(),
            ty: resolve_reference(&predicate.ty),
        }),
        raw::ReturnType::Asserts(asserts) => ReturnType::Asserts(AssertsReturnType {
            parameter_name: asserts.parameter_name.clone(),
            ty: resolve_reference(&asserts.ty),
        }),
        raw::ReturnType::InferredPredicate(predicate) => {
            match resolve_reference(&predicate.target) {
                TypeData::Unknown => ReturnType::Type(resolve_reference(&predicate.ty)),
                target => ReturnType::Predicate(PredicateReturnType {
                    parameter_name: predicate.parameter_name.clone(),
                    ty: target,
                }),
            }
        }
    }
}

fn convert_literal<'db>(
    db: &'db dyn TypeDb,
    literal: &raw::Literal,
    resolve_reference: &mut ReferenceResolver<'db, '_>,
) -> Literal<'db> {
    match literal {
        raw::Literal::BigInt(text) => Literal::BigInt(text.clone()),
        raw::Literal::Boolean(boolean) => Literal::Boolean(boolean.clone()),
        raw::Literal::Number(number) => Literal::Number(number.clone()),
        raw::Literal::Object(object) => Literal::Object(convert_type_members(
            db,
            object.members(),
            resolve_reference,
            None,
        )),
        raw::Literal::RegExp(regexp) => Literal::RegExp(regexp.clone()),
        raw::Literal::String(string) => Literal::String(string.clone()),
        raw::Literal::Template(text) => Literal::Template(text.clone()),
    }
}

/// Converts a raw expression to its inferred form, or returns `None` for a
/// [`raw::TypeofImplicitReturnExpression`] or a
/// [`raw::TypeofInferredPredicateExpression`], which have no inferred form.
fn convert_typeof_expression<'db>(
    db: &'db dyn TypeDb,
    expression: &raw::TypeofExpression,
    resolve_reference: &mut ReferenceResolver<'db, '_>,
) -> Option<TypeofExpression<'db>> {
    let _ = db;
    let expression = match expression {
        raw::TypeofExpression::Addition(expression) => {
            TypeofExpression::Addition(TypeofAdditionExpression {
                left: resolve_reference(&expression.left),
                right: resolve_reference(&expression.right),
            })
        }
        raw::TypeofExpression::Await(expression) => {
            TypeofExpression::Await(TypeofAwaitExpression {
                argument: resolve_reference(&expression.argument),
            })
        }
        raw::TypeofExpression::BitwiseNot(expression) => {
            TypeofExpression::BitwiseNot(TypeofBitwiseNotExpression {
                argument: resolve_reference(&expression.argument),
            })
        }
        raw::TypeofExpression::Call(expression) => TypeofExpression::Call(TypeofCallExpression {
            callee: resolve_reference(&expression.callee),
            arguments: convert_call_arguments(db, &expression.arguments, resolve_reference),
        }),
        raw::TypeofExpression::CallArgument(expression) => {
            TypeofExpression::CallArgument(TypeofCallArgumentExpression {
                callee: resolve_reference(&expression.callee),
                arguments: convert_call_arguments(db, &expression.arguments, resolve_reference),
                index: expression.index,
                is_constructor: expression.is_constructor,
            })
        }
        raw::TypeofExpression::Parameter(expression) => {
            TypeofExpression::Parameter(TypeofParameterExpression {
                function: resolve_reference(&expression.function),
                index: expression.index,
                has_initializer: expression.has_initializer,
            })
        }
        raw::TypeofExpression::ComputedMember(expression) => {
            TypeofExpression::ComputedMember(TypeofComputedMemberExpression {
                object: resolve_reference(&expression.object),
                member: resolve_reference(&expression.member),
                is_optional_chain: expression.is_optional_chain,
            })
        }
        raw::TypeofExpression::Conditional(expression) => {
            TypeofExpression::Conditional(TypeofConditionalExpression {
                test: resolve_reference(&expression.test),
                consequent: resolve_reference(&expression.consequent),
                alternate: resolve_reference(&expression.alternate),
            })
        }
        raw::TypeofExpression::DefaultedParameter(expression) => {
            TypeofExpression::DefaultedParameter(TypeofDefaultedParameterExpression {
                ty: resolve_reference(&expression.ty),
                default: resolve_reference(&expression.default),
            })
        }
        raw::TypeofExpression::Destructure(expression) => {
            TypeofExpression::Destructure(TypeofDestructureExpression {
                ty: resolve_reference(&expression.ty),
                destructure_field: expression.destructure_field.clone(),
            })
        }
        raw::TypeofExpression::Index(expression) => {
            TypeofExpression::Index(TypeofIndexExpression {
                object: resolve_reference(&expression.object),
                index: expression.index,
            })
        }
        raw::TypeofExpression::OptionalChainIndex(expression) => {
            TypeofExpression::OptionalChainIndex(TypeofIndexExpression {
                object: resolve_reference(&expression.object),
                index: expression.index,
            })
        }
        raw::TypeofExpression::IterableValueOf(expression) => {
            TypeofExpression::IterableValueOf(TypeofIterableValueOfExpression {
                ty: resolve_reference(&expression.ty),
            })
        }
        raw::TypeofExpression::LogicalAnd(expression) => {
            TypeofExpression::LogicalAnd(TypeofLogicalAndExpression {
                left: resolve_reference(&expression.left),
                right: resolve_reference(&expression.right),
            })
        }
        raw::TypeofExpression::LogicalOr(expression) => {
            TypeofExpression::LogicalOr(TypeofLogicalOrExpression {
                left: resolve_reference(&expression.left),
                right: resolve_reference(&expression.right),
            })
        }
        raw::TypeofExpression::New(expression) => TypeofExpression::New(TypeofNewExpression {
            callee: resolve_reference(&expression.callee),
            arguments: convert_call_arguments(db, &expression.arguments, resolve_reference),
        }),
        raw::TypeofExpression::NullishCoalescing(expression) => {
            TypeofExpression::NullishCoalescing(TypeofNullishCoalescingExpression {
                left: resolve_reference(&expression.left),
                right: resolve_reference(&expression.right),
            })
        }
        raw::TypeofExpression::StaticMember(expression) => {
            TypeofExpression::StaticMember(TypeofStaticMemberExpression {
                object: resolve_reference(&expression.object),
                member: expression.member.clone(),
            })
        }
        raw::TypeofExpression::OptionalChainStaticMember(expression) => {
            TypeofExpression::OptionalChainStaticMember(TypeofStaticMemberExpression {
                object: resolve_reference(&expression.object),
                member: expression.member.clone(),
            })
        }
        raw::TypeofExpression::Super(expression) => {
            TypeofExpression::Super(TypeofThisOrSuperExpression {
                parent: resolve_reference(&expression.parent),
            })
        }
        raw::TypeofExpression::This(expression) => {
            TypeofExpression::This(TypeofThisOrSuperExpression {
                parent: resolve_reference(&expression.parent),
            })
        }
        raw::TypeofExpression::Typeof(expression) => {
            TypeofExpression::Typeof(TypeofTypeofExpression {
                argument: resolve_reference(&expression.argument),
            })
        }
        raw::TypeofExpression::UnaryMinus(expression) => {
            TypeofExpression::UnaryMinus(TypeofUnaryMinusExpression {
                argument: resolve_reference(&expression.argument),
            })
        }
        raw::TypeofExpression::WidenedLiteral(expression) => {
            TypeofExpression::WidenedLiteral(TypeofWidenedLiteralExpression {
                value: resolve_reference(&expression.value),
                is_return_type: expression.is_return_type,
            })
        }
        raw::TypeofExpression::ImplicitReturn(_) | raw::TypeofExpression::InferredPredicate(_) => {
            return None;
        }
    };
    Some(expression)
}

fn convert_call_arguments<'db>(
    db: &'db dyn TypeDb,
    arguments: &[raw::CallArgumentType],
    resolve_reference: &mut ReferenceResolver<'db, '_>,
) -> Box<[CallArgumentType<'db>]> {
    let _ = db;
    arguments
        .iter()
        .map(|argument| match argument {
            raw::CallArgumentType::Argument(ty) => {
                CallArgumentType::Argument(resolve_reference(ty))
            }
            raw::CallArgumentType::Spread(ty) => CallArgumentType::Spread(resolve_reference(ty)),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::type_transform::{
        MAX_TYPE_SUBSTITUTION_STEPS, TypeDataTransformer, TypeSubstituter,
    };
    use salsa::plumbing::FromId;

    #[salsa::db]
    #[derive(Default)]
    struct TestDb {
        storage: salsa::Storage<Self>,
    }

    #[salsa::db]
    impl salsa::Database for TestDb {}

    #[salsa::db]
    impl biome_db::Db for TestDb {
        fn parsed_source_for_path(&self, _path: &camino::Utf8Path) -> Option<biome_db::Source> {
            None
        }
    }

    #[salsa::db]
    impl TypeDb for TestDb {}

    #[test]
    fn slot_replacements_require_exact_and_complete_consumption() {
        assert!(TypeDataSlotReplacements::new(Vec::new(), 1).is_none());

        let replacements = TypeDataSlotReplacements::new(vec![TypeData::String], 1).unwrap();
        assert_eq!(replacements.finish(TypeData::Number), None);

        let mut replacements = TypeDataSlotReplacements::new(vec![TypeData::String], 1).unwrap();
        assert_eq!(replacements.take_type(), Some(TypeData::String));
        assert_eq!(
            replacements.finish(TypeData::Number),
            Some(TypeData::Number)
        );
    }

    #[derive(Default)]
    struct Sentinels(usize);

    impl Sentinels {
        fn next<'db>(&mut self) -> TypeData<'db> {
            let ty = [
                TypeData::Global,
                TypeData::BigInt,
                TypeData::Boolean,
                TypeData::Null,
                TypeData::Number,
                TypeData::String,
                TypeData::Symbol,
                TypeData::Undefined,
                TypeData::Conditional,
                TypeData::AnyKeyword,
                TypeData::NeverKeyword,
                TypeData::ObjectKeyword,
                TypeData::ThisKeyword,
                TypeData::UnknownKeyword,
                TypeData::VoidKeyword,
                TypeData::Unknown,
            ][self.0];
            self.0 += 1;
            ty
        }
    }

    fn text(value: &'static str) -> Text {
        Text::new_static(value)
    }

    fn boxed<T, const N: usize>(values: [T; N]) -> Box<[T]> {
        Box::new(values)
    }

    fn named_parameter<'db>(sentinels: &mut Sentinels) -> FunctionParameter<'db> {
        FunctionParameter::Named(NamedFunctionParameter {
            name: text("named"),
            ty: sentinels.next(),
            is_optional: false,
            is_rest: false,
        })
    }

    fn pattern_parameter<'db>(sentinels: &mut Sentinels) -> FunctionParameter<'db> {
        FunctionParameter::Pattern(PatternFunctionParameter {
            bindings: [FunctionParameterBinding {
                name: text("binding"),
                ty: sentinels.next(),
            }]
            .into(),
            ty: sentinels.next(),
            is_optional: true,
            is_rest: true,
        })
    }

    fn named_member<'db>(sentinels: &mut Sentinels) -> TypeMember<'db> {
        TypeMember {
            kind: TypeMemberKind::Named(text("member")),
            ty: sentinels.next(),
        }
    }

    fn child_bearing_members<'db>(sentinels: &mut Sentinels) -> Box<[TypeMember<'db>]> {
        [
            TypeMemberKind::ComputedValue(sentinels.next()),
            TypeMemberKind::ComputedValueNamed(text("computed"), sentinels.next()),
            TypeMemberKind::ConstAssertedComputedValue(sentinels.next()),
            TypeMemberKind::ConstAssertedComputedValueNamed(
                text("constComputed"),
                sentinels.next(),
            ),
            TypeMemberKind::ConstAssertedIndexSignature(sentinels.next()),
            TypeMemberKind::IndexSignature(sentinels.next()),
        ]
        .into_iter()
        .map(|kind| TypeMember {
            kind,
            ty: sentinels.next(),
        })
        .collect()
    }

    fn typeof_type<'db>(db: &'db TestDb, expression: TypeofExpression<'db>) -> TypeData<'db> {
        TypeData::TypeofExpression(InternedTypeofExpression::new(db, expression))
    }

    fn assert_identity<'db>(db: &'db TestDb, build: impl FnOnce(&mut Sentinels) -> TypeData<'db>) {
        let ty = build(&mut Sentinels::default());
        let slots = ty.type_slots(db);
        let slot_types: Vec<_> = slots.iter().collect();
        assert!(!slot_types.is_empty());
        assert_eq!(slots.len(), slots.iter().len());
        assert_eq!(
            slot_types.iter().copied().collect::<FxHashSet<_>>().len(),
            slot_types.len(),
            "test shape must use distinct type slots"
        );

        assert_eq!(
            slots.rebuild(db, slot_types.clone()),
            TypeTransformResult::Transformed(ty)
        );
        assert_eq!(
            ty.type_slots(db)
                .rebuild(db, slot_types[..slot_types.len() - 1].to_vec()),
            TypeTransformResult::InvalidRebuild
        );
        let mut extra_slots = slot_types;
        extra_slots.push(TypeData::Unknown);
        assert_eq!(
            ty.type_slots(db).rebuild(db, extra_slots),
            TypeTransformResult::InvalidRebuild
        );
    }

    #[test]
    fn type_substituter_reports_step_limit_exceeded() {
        let db = TestDb::default();
        let ty = TypeData::TypeOperator(InternedTypeOperatorType::new(
            &db,
            TypeData::String,
            raw::TypeOperator::Keyof,
        ));
        let mut transformer = TypeDataTransformer::new(1);
        let mut substituter = TypeSubstituter::new(&[TypeSubstitution {
            generic: TypeData::Number,
            replacement: TypeData::Boolean,
        }]);

        assert_eq!(
            substituter.substitute(&mut transformer, &db, ty),
            TypeTransformResult::LimitExceeded
        );
    }

    fn typeof_chain<'db>(
        db: &'db TestDb,
        distinct_types: usize,
        leaf: TypeData<'db>,
    ) -> TypeData<'db> {
        assert!(distinct_types > 0);
        (1..distinct_types).fold(leaf, |ty, _| {
            TypeData::TypeofType(InternedTypeofType::new(db, ty))
        })
    }

    fn generic<'db>(db: &'db TestDb) -> TypeData<'db> {
        TypeData::Generic(InternedGenericTypeParameter::new(
            db,
            false,
            None,
            None,
            text("T"),
        ))
    }

    #[test]
    fn substitution_descends_into_empty_generic_instance() {
        let db = TestDb::default();
        let generic = generic(&db);
        let reference = TypeData::instance_of(&db, generic, Box::default());

        assert_eq!(
            reference.substitute_type(
                &db,
                TypeSubstitution {
                    generic,
                    replacement: TypeData::String,
                },
            ),
            TypeTransformResult::Transformed(TypeData::instance_of(
                &db,
                TypeData::String,
                Box::default(),
            ))
        );
    }

    #[test]
    fn substitution_preserves_unmatched_generic_declaration_identity() {
        let db = TestDb::default();
        let generic_t = generic(&db);
        let reference_t = TypeData::instance_of(&db, generic_t, Box::default());
        let generic_u = TypeData::Generic(InternedGenericTypeParameter::new(
            &db,
            false,
            None,
            Some(reference_t),
            text("U"),
        ));
        let reference_u = TypeData::instance_of(&db, generic_u, Box::default());

        assert_eq!(
            reference_u.substitute_type(
                &db,
                TypeSubstitution {
                    generic: generic_t,
                    replacement: TypeData::String,
                },
            ),
            TypeTransformResult::Transformed(reference_u)
        );
        assert_eq!(
            reference_u.substitute_type(
                &db,
                TypeSubstitution {
                    generic: generic_u,
                    replacement: TypeData::Number,
                },
            ),
            TypeTransformResult::Transformed(TypeData::instance_of(
                &db,
                TypeData::Number,
                Box::default(),
            ))
        );
    }

    #[test]
    fn substitution_reports_direct_step_boundaries() {
        let db = TestDb::default();
        let generic = generic(&db);
        let substitution = TypeSubstitution {
            generic,
            replacement: TypeData::String,
        };

        for distinct_types in [1023, 1024, 1025] {
            let result =
                typeof_chain(&db, distinct_types, generic).substitute_type(&db, substitution);
            if distinct_types <= MAX_TYPE_SUBSTITUTION_STEPS {
                assert!(result.is_transformed(), "distinct types {distinct_types}");
            } else {
                assert_eq!(
                    result,
                    TypeTransformResult::LimitExceeded,
                    "distinct types {distinct_types}"
                );
            }
        }
    }

    #[test]
    fn root_body_substitution_reports_direct_step_boundaries() {
        let db = TestDb::default();
        let generic = generic(&db);
        let substitution = TypeSubstitution {
            generic,
            replacement: TypeData::String,
        };

        for distinct_types in [1023, 1024, 1025] {
            let function = TypeData::Function(InternedFunction::new(
                &db,
                boxed([generic]),
                Box::default(),
                ReturnType::Type(typeof_chain(&db, distinct_types, generic)),
                false,
                None,
            ));
            let result = function.substitute_type_in_root_body(&db, substitution);
            if distinct_types <= MAX_TYPE_SUBSTITUTION_STEPS {
                assert!(result.is_transformed(), "distinct types {distinct_types}");
            } else {
                assert_eq!(
                    result,
                    TypeTransformResult::LimitExceeded,
                    "distinct types {distinct_types}"
                );
            }
        }
    }

    #[test]
    fn root_body_substitution_shares_one_budget_across_children() {
        let db = TestDb::default();
        let generic = generic(&db);
        let substitution = TypeSubstitution {
            generic,
            replacement: TypeData::String,
        };
        let parameter = |name, ty| {
            FunctionParameter::Named(NamedFunctionParameter {
                name: text(name),
                ty,
                is_optional: false,
                is_rest: false,
            })
        };
        let function = TypeData::Function(InternedFunction::new(
            &db,
            boxed([generic]),
            Vec::from([
                parameter("first", typeof_chain(&db, 600, generic)),
                parameter("second", typeof_chain(&db, 600, generic)),
            ])
            .into_boxed_slice(),
            ReturnType::Type(generic),
            false,
            None,
        ));

        assert_eq!(
            function.substitute_type_in_root_body(&db, substitution),
            TypeTransformResult::LimitExceeded
        );
    }

    #[test]
    fn root_body_substitution_preserves_the_root_binder() {
        let db = TestDb::default();
        let generic = generic(&db);
        let function = TypeData::Function(InternedFunction::new(
            &db,
            boxed([generic]),
            boxed([FunctionParameter::Named(NamedFunctionParameter {
                name: text("value"),
                ty: generic,
                is_optional: false,
                is_rest: false,
            })]),
            ReturnType::Type(generic),
            false,
            None,
        ));
        let TypeTransformResult::Transformed(substituted) = function.substitute_type_in_root_body(
            &db,
            TypeSubstitution {
                generic,
                replacement: TypeData::String,
            },
        ) else {
            panic!("root body substitution must complete");
        };
        let TypeData::Function(substituted) = substituted else {
            panic!("expected a function");
        };

        assert_eq!(substituted.type_parameters(&db).as_ref(), &[generic]);
        assert_eq!(substituted.parameters(&db)[0].ty(), TypeData::String);
        assert_eq!(
            substituted.return_type(&db),
            &ReturnType::Type(TypeData::String)
        );
    }

    #[test]
    fn substitution_reuses_an_active_type_after_budget_is_consumed() {
        let db = TestDb::default();
        // IDs 0..1022 build the path. The next interned value receives ID 1023,
        // which closes the final child back to the root.
        let root_reference = InternedTypeofType::from_id(unsafe { salsa::Id::from_index(1023) });
        let child = (0..MAX_TYPE_SUBSTITUTION_STEPS - 1)
            .fold(TypeData::TypeofType(root_reference), |ty, _| {
                TypeData::TypeofType(InternedTypeofType::new(&db, ty))
            });
        let root = TypeData::TypeofType(InternedTypeofType::new(&db, child));

        assert_eq!(
            root.substitute_type(
                &db,
                TypeSubstitution {
                    generic: TypeData::Number,
                    replacement: TypeData::String,
                }
            ),
            TypeTransformResult::Transformed(root)
        );
    }

    #[test]
    fn generic_replacement_collection_reuses_active_types_at_the_limit() {
        let db = TestDb::default();
        let generic = TypeData::Generic(InternedGenericTypeParameter::new(
            &db,
            false,
            None,
            None,
            text("T"),
        ));
        let pattern = (0..MAX_GENERIC_REPLACEMENT_STEPS - 3).fold(generic, |ty, _| {
            TypeData::instance_of(&db, TypeData::ObjectKeyword, boxed([ty]))
        });
        let actual = (0..MAX_GENERIC_REPLACEMENT_STEPS - 3).fold(TypeData::String, |ty, _| {
            TypeData::instance_of(&db, TypeData::ObjectKeyword, boxed([ty]))
        });
        let pattern =
            TypeData::instance_of(&db, TypeData::ObjectKeyword, boxed([pattern, pattern]));
        let actual = TypeData::instance_of(&db, TypeData::ObjectKeyword, boxed([actual, actual]));

        let replacements = pattern
            .collect_generic_replacements(&db, actual)
            .expect("an active type must be reused after the budget is consumed");

        assert_eq!(replacements.len(), 1);
        assert_eq!(replacements[0].replacement, TypeData::String);
    }

    #[test]
    fn type_slots_round_trip_all_types_with_slots() {
        let db = TestDb::default();

        assert_identity(&db, |s| {
            TypeData::Class(InternedClass::new(
                &db,
                boxed([s.next()]),
                ClassParents {
                    extends: Some(s.next()),
                    interface_bases: boxed([s.next(), s.next()]),
                },
                boxed([s.next()]),
                boxed([named_member(s)]),
                Some(text("Class")),
                false,
                None,
                0,
            ))
        });
        assert_identity(&db, |s| {
            TypeData::Constructor(InternedConstructor::new(
                &db,
                boxed([s.next()]),
                boxed([ConstructorParameter {
                    parameter: named_parameter(s),
                    accessibility: None,
                }]),
                Some(s.next()),
            ))
        });
        assert_identity(&db, |s| {
            TypeData::Function(InternedFunction::new(
                &db,
                boxed([s.next()]),
                boxed([named_parameter(s), pattern_parameter(s)]),
                ReturnType::Type(s.next()),
                false,
                Some(text("function")),
            ))
        });
        assert_identity(&db, |s| {
            TypeData::Function(InternedFunction::new(
                &db,
                Box::default(),
                Box::default(),
                ReturnType::Predicate(PredicateReturnType {
                    parameter_name: text("value"),
                    ty: s.next(),
                }),
                false,
                None,
            ))
        });
        assert_identity(&db, |s| {
            TypeData::Function(InternedFunction::new(
                &db,
                Box::default(),
                Box::default(),
                ReturnType::Asserts(AssertsReturnType {
                    parameter_name: text("value"),
                    ty: s.next(),
                }),
                false,
                None,
            ))
        });
        assert_identity(&db, |s| {
            TypeData::Interface(InternedInterface::new(
                &db,
                boxed([s.next()]),
                boxed([s.next()]),
                boxed([named_member(s)]),
                text("Interface"),
                None,
                0,
            ))
        });
        assert_identity(&db, |s| {
            TypeData::Module(InternedModule::new(
                &db,
                child_bearing_members(s),
                text("module"),
            ))
        });
        assert_identity(&db, |s| {
            TypeData::Namespace(InternedNamespace::new(
                &db,
                boxed([named_member(s)]),
                raw::Path::from(text("namespace")),
            ))
        });
        assert_identity(&db, |s| {
            TypeData::Object(InternedObject::new(
                &db,
                Some(s.next()),
                boxed([named_member(s)]),
                false,
                ObjectKind::Shape,
            ))
        });
        assert_identity(&db, |s| {
            TypeData::Object(InternedObject::new(
                &db,
                Some(s.next()),
                boxed([named_member(s)]),
                true,
                ObjectKind::Expression,
            ))
        });
        assert_identity(&db, |s| {
            TypeData::Tuple(InternedTuple::new(
                &db,
                boxed([
                    TupleElementType {
                        ty: s.next(),
                        name: Some(text("first")),
                        is_optional: false,
                        is_rest: false,
                    },
                    TupleElementType {
                        ty: s.next(),
                        name: None,
                        is_optional: true,
                        is_rest: true,
                    },
                ]),
                true,
            ))
        });
        for is_const in [false, true] {
            assert_identity(&db, |s| {
                TypeData::Generic(InternedGenericTypeParameter::new(
                    &db,
                    is_const,
                    Some(s.next()),
                    Some(s.next()),
                    text("T"),
                ))
            });
        }
        assert_identity(&db, |s| {
            TypeData::Intersection(InternedIntersection::new(&db, boxed([s.next(), s.next()])))
        });
        assert_identity(&db, |s| {
            TypeData::Union(InternedUnion::new(&db, boxed([s.next(), s.next()])))
        });
        assert_identity(&db, |s| {
            TypeData::TypeOperator(InternedTypeOperatorType::new(
                &db,
                s.next(),
                raw::TypeOperator::Readonly,
            ))
        });
        assert_identity(&db, |s| {
            TypeData::IndexedAccess(InternedIndexedAccessType::new(&db, s.next(), s.next()))
        });
        assert_identity(&db, |s| {
            TypeData::Extends(InternedExtendsType::new(
                &db,
                s.next(),
                s.next(),
                s.next(),
                s.next(),
                Box::<[_]>::from([s.next(), s.next()]),
                true,
            ))
        });
        assert_identity(&db, |s| {
            TypeData::Literal(InternedLiteral::new(
                &db,
                Literal::Object([named_member(s)].into()),
            ))
        });
        assert_identity(&db, |s| {
            TypeData::InstanceOf(InternedTypeInstance::new(
                &db,
                s.next(),
                boxed([s.next(), s.next()]),
            ))
        });
        assert_identity(&db, |s| {
            TypeData::MergedReference(InternedMergedReference::new(
                &db,
                Some(s.next()),
                Some(s.next()),
                Some(s.next()),
            ))
        });

        assert_identity(&db, |s| {
            typeof_type(
                &db,
                TypeofExpression::Addition(TypeofAdditionExpression {
                    left: s.next(),
                    right: s.next(),
                }),
            )
        });
        assert_identity(&db, |s| {
            typeof_type(
                &db,
                TypeofExpression::Await(TypeofAwaitExpression { argument: s.next() }),
            )
        });
        assert_identity(&db, |s| {
            typeof_type(
                &db,
                TypeofExpression::DefaultedParameter(TypeofDefaultedParameterExpression {
                    ty: s.next(),
                    default: s.next(),
                }),
            )
        });
        assert_identity(&db, |s| {
            typeof_type(
                &db,
                TypeofExpression::BitwiseNot(TypeofBitwiseNotExpression { argument: s.next() }),
            )
        });
        assert_identity(&db, |s| {
            typeof_type(
                &db,
                TypeofExpression::Call(TypeofCallExpression {
                    callee: s.next(),
                    arguments: [
                        CallArgumentType::Argument(s.next()),
                        CallArgumentType::Spread(s.next()),
                    ]
                    .into(),
                }),
            )
        });
        assert_identity(&db, |s| {
            typeof_type(
                &db,
                TypeofExpression::CallArgument(TypeofCallArgumentExpression {
                    callee: s.next(),
                    arguments: [
                        CallArgumentType::Argument(s.next()),
                        CallArgumentType::Spread(s.next()),
                    ]
                    .into(),
                    index: 0,
                    is_constructor: false,
                }),
            )
        });
        assert_identity(&db, |s| {
            typeof_type(
                &db,
                TypeofExpression::Parameter(TypeofParameterExpression {
                    function: s.next(),
                    index: 1,
                    has_initializer: true,
                }),
            )
        });
        assert_identity(&db, |s| {
            typeof_type(
                &db,
                TypeofExpression::Conditional(TypeofConditionalExpression {
                    test: s.next(),
                    consequent: s.next(),
                    alternate: s.next(),
                }),
            )
        });
        assert_identity(&db, |s| {
            typeof_type(
                &db,
                TypeofExpression::Destructure(TypeofDestructureExpression {
                    ty: s.next(),
                    destructure_field: raw::DestructureField::Index {
                        index: 0,
                        has_initializer: true,
                    },
                }),
            )
        });
        assert_identity(&db, |s| {
            typeof_type(
                &db,
                TypeofExpression::Index(TypeofIndexExpression {
                    object: s.next(),
                    index: 1,
                }),
            )
        });
        assert_identity(&db, |s| {
            typeof_type(
                &db,
                TypeofExpression::OptionalChainIndex(TypeofIndexExpression {
                    object: s.next(),
                    index: 1,
                }),
            )
        });
        assert_identity(&db, |s| {
            typeof_type(
                &db,
                TypeofExpression::IterableValueOf(TypeofIterableValueOfExpression { ty: s.next() }),
            )
        });
        assert_identity(&db, |s| {
            typeof_type(
                &db,
                TypeofExpression::LogicalAnd(TypeofLogicalAndExpression {
                    left: s.next(),
                    right: s.next(),
                }),
            )
        });
        assert_identity(&db, |s| {
            typeof_type(
                &db,
                TypeofExpression::LogicalOr(TypeofLogicalOrExpression {
                    left: s.next(),
                    right: s.next(),
                }),
            )
        });
        assert_identity(&db, |s| {
            typeof_type(
                &db,
                TypeofExpression::New(TypeofNewExpression {
                    callee: s.next(),
                    arguments: [
                        CallArgumentType::Argument(s.next()),
                        CallArgumentType::Spread(s.next()),
                    ]
                    .into(),
                }),
            )
        });
        assert_identity(&db, |s| {
            typeof_type(
                &db,
                TypeofExpression::NullishCoalescing(TypeofNullishCoalescingExpression {
                    left: s.next(),
                    right: s.next(),
                }),
            )
        });
        assert_identity(&db, |s| {
            typeof_type(
                &db,
                TypeofExpression::StaticMember(TypeofStaticMemberExpression {
                    object: s.next(),
                    member: text("member"),
                }),
            )
        });
        assert_identity(&db, |s| {
            typeof_type(
                &db,
                TypeofExpression::OptionalChainStaticMember(TypeofStaticMemberExpression {
                    object: s.next(),
                    member: text("member"),
                }),
            )
        });
        assert_identity(&db, |s| {
            typeof_type(
                &db,
                TypeofExpression::Super(TypeofThisOrSuperExpression { parent: s.next() }),
            )
        });
        assert_identity(&db, |s| {
            typeof_type(
                &db,
                TypeofExpression::This(TypeofThisOrSuperExpression { parent: s.next() }),
            )
        });
        assert_identity(&db, |s| {
            typeof_type(
                &db,
                TypeofExpression::Typeof(TypeofTypeofExpression { argument: s.next() }),
            )
        });
        assert_identity(&db, |s| {
            typeof_type(
                &db,
                TypeofExpression::UnaryMinus(TypeofUnaryMinusExpression { argument: s.next() }),
            )
        });
        assert_identity(&db, |s| {
            typeof_type(
                &db,
                TypeofExpression::WidenedLiteral(TypeofWidenedLiteralExpression {
                    value: s.next(),
                    is_return_type: true,
                }),
            )
        });

        assert_identity(&db, |s| {
            TypeData::TypeofType(InternedTypeofType::new(&db, s.next()))
        });
        assert_identity(&db, |s| {
            TypeData::TypeofValue(InternedTypeofValue::new(&db, s.next(), text("value"), None))
        });
    }
}
