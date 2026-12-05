//! Data structures for tracking type information across JS/TS files and scopes.
//!
//! Note that while our type inference is based on TypeScript and aims to be
//! compatible with TypeScript's types, we apply the same inference to
//! JavaScript files as well.
//!
//! This can be used by type-informed lint rules such as `noFloatingPromises`.
//!
//! The type information is instantiated and updated inside the Workspace
//! Server.

pub mod literal;

use std::fmt::{self, Debug, Formatter, Result as FormatResult};
use std::str::FromStr;
use std::sync::Arc;

use biome_rowan::{Text, TextRange};

use crate::{
    globals::{GLOBAL_NUMBER_KEYWORD_ID, GLOBAL_STRING_KEYWORD_ID, GLOBAL_UNKNOWN_ID},
    globals_ids::{GlobalTypeId, global_type_name},
    literal::RegexpLiteral,
    type_data::literal::{BooleanLiteral, NumberLiteral, StringLiteral},
};

const UNKNOWN_REFERENCE: TypeReference = TypeReference::Resolved(GLOBAL_UNKNOWN_ID);
pub(super) const UNKNOWN_DATA: TypeData = TypeData::Reference(UNKNOWN_REFERENCE);

/// Type identifier referencing the type in a resolver's `types` vector.
///
/// Note that separate modules typically use separate resolvers. Because of
/// this, type IDs are only unique within a single module/resolver.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct TypeId(u32);

/// Identity of a type referenced from the collector's raw type table.
#[derive(Clone, Copy, Eq, Hash, PartialEq)]
pub enum RawTypeId {
    Local(TypeId),
    Global(GlobalTypeId),
}

impl Debug for RawTypeId {
    fn fmt(&self, f: &mut Formatter<'_>) -> FormatResult {
        match self {
            Self::Global(id) => match global_type_name(id.as_type_id()) {
                Some(name) => f.write_str(name),
                None => write!(f, "Global {:?}", id.as_type_id()),
            },
            Self::Local(id) => write!(f, "Local {id:?}"),
        }
    }
}

pub type ResolvedTypeId = RawTypeId;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum TypeResolverLevel {
    Global,
    Thin,
    Import,
    Full,
}

impl RawTypeId {
    pub const fn new(level: TypeResolverLevel, id: TypeId) -> Self {
        match level {
            TypeResolverLevel::Global => Self::Global(GlobalTypeId::new(id)),
            TypeResolverLevel::Thin => Self::Local(id),
            TypeResolverLevel::Import | TypeResolverLevel::Full => {
                debug_assert!(false, "raw type IDs require global or thin resolution");
                Self::Local(id)
            }
        }
    }

    pub const fn level(self) -> TypeResolverLevel {
        match self {
            Self::Local(_) => TypeResolverLevel::Thin,
            Self::Global(_) => TypeResolverLevel::Global,
        }
    }

    pub const fn id(self) -> TypeId {
        match self {
            Self::Local(id) => id,
            Self::Global(id) => id.as_type_id(),
        }
    }

    pub const fn index(self) -> usize {
        match self {
            Self::Local(id) => id.index(),
            Self::Global(id) => id.index(),
        }
    }

    pub const fn is_unknown(self) -> bool {
        matches!(self, Self::Global(id) if id.index() == GLOBAL_UNKNOWN_ID.index())
    }
}

impl TypeId {
    pub const fn new(index: usize) -> Self {
        debug_assert!(index <= u32::MAX as usize, "type index exceeds u32::MAX");
        Self(index as u32)
    }

    pub const fn index(self) -> usize {
        self.0 as usize
    }
}

/// Type data as stored within a [`TypeStore`](crate::TypeStore).
///
/// Consumers of `TypedService` receive [`InferredType`](crate::InferredType)
/// instead of this collector representation.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub enum TypeData {
    /// The type is unknown because inference couldn't determine a type.
    ///
    /// This is different from `UnknownKeyword`, because an explicit `unknown`
    /// should not be counted as a failure of the inference.
    Unknown,

    /// Special type referencing the global scope, which can be explicitly
    /// referenced using `window` or `globalThis`.
    Global,

    // Primitives
    BigInt,
    Boolean,
    Null,
    Number,
    String,
    Symbol,
    Undefined,

    /// Special type that is used for indicating an expression or return value
    /// is interpreted as a conditional, where the condition is decided upon the
    /// truthiness of the value.
    ///
    /// An example is the return value of the callback to `Array#filter()`.
    Conditional,

    /// Special type used to represent a module for which an ad-hoc namespace is
    /// created through `import * as namespace` syntax.
    ImportNamespace(TypeId),

    // Complex types
    Class(Box<Class>),
    Constructor(Box<Constructor>),
    Function(Box<Function>),
    Interface(Box<Interface>),
    Module(Box<Module>),
    Namespace(Box<Namespace>),
    Object(Box<Object>),
    Tuple(Box<Tuple>),

    // Definition of a generic type argument.
    Generic(Box<GenericTypeParameter>),

    // Compound types
    Intersection(Box<Intersection>),
    Union(Box<Union>),

    /// Type derived from another through a built-in operator.
    TypeOperator(Box<TypeOperatorType>),

    /// A type such as `T[K]`, kept unevaluated until `T` and `K` can be resolved.
    IndexedAccess(Box<IndexedAccessType>),

    /// A type such as `{ [K in keyof T]: T[K] }`, kept unevaluated until its
    /// keys can be resolved.
    MappedType(Box<MappedType>),

    /// A conditional type such as `T extends U ? X : Y`, kept unevaluated until
    /// its operands can be resolved.
    Extends(Box<ExtendsType>),

    /// Literal value used as a type.
    Literal(Box<Literal>),

    /// Instance of another type.
    InstanceOf(Box<TypeInstance>),

    /// Reference to another type.
    Reference(TypeReference),

    /// This one is nasty: TypeScript allows types, namespaces and values to
    /// exist with the same name within the same scope. This results in _merged_
    /// references that can reference each simultaneously. Merged references can
    /// be tracked across modules, because a single imported symbol can import
    /// all merged references under a single name.
    ///
    /// See also:
    /// https://www.typescriptlang.org/docs/handbook/declaration-merging.html
    MergedReference(Box<MergedReference>),

    /// Reference to the type of a JavaScript expression.
    TypeofExpression(Box<TypeofExpression>),

    /// Reference to another type through the `typeof` operator.
    TypeofType(Box<TypeReference>),

    /// Reference to the type of a named JavaScript value.
    TypeofValue(Box<TypeofValue>),

    /// The `any` keyword.
    ///
    /// This variant may also be used if the `any` keyword is implied.
    /// For instance, in `catch (e) {}`, `e` is implied to be `any` or
    /// `unknown`, depending on the TypeScript configuration.
    AnyKeyword,

    /// The `never` keyword.
    ///
    /// Note that unlike TypeScript itself, we never use `never` as a fallback
    /// for when inference determines that a type can have no values. Instead,
    /// we will infer [`TypeData::Unknown`] in such a case, erring on the side of
    /// caution that the lack of possible values may be a failure of our own
    /// inference.
    NeverKeyword,

    /// The `object` keyword.
    ObjectKeyword,

    /// The `this` keyword.
    ThisKeyword,

    /// The `unknown` keyword.
    ///
    /// This variant may also be used if the `unknown` keyword is implied.
    /// For instance, in `catch (e) {}`, `e` is implied to be `unknown` or
    /// `any`, depending on the TypeScript configuration.
    UnknownKeyword,

    /// The `void` keyword.
    VoidKeyword,
}

impl Default for TypeData {
    fn default() -> Self {
        Self::unknown()
    }
}

impl From<Class> for TypeData {
    fn from(value: Class) -> Self {
        Self::Class(Box::new(value))
    }
}

impl From<Constructor> for TypeData {
    fn from(value: Constructor) -> Self {
        Self::Constructor(Box::new(value))
    }
}

impl From<Function> for TypeData {
    fn from(value: Function) -> Self {
        Self::Function(Box::new(value))
    }
}

impl From<GenericTypeParameter> for TypeData {
    fn from(value: GenericTypeParameter) -> Self {
        Self::Generic(Box::new(value))
    }
}

impl From<Interface> for TypeData {
    fn from(value: Interface) -> Self {
        Self::Interface(Box::new(value))
    }
}

impl From<Literal> for TypeData {
    fn from(value: Literal) -> Self {
        Self::Literal(Box::new(value))
    }
}

impl From<MergedReference> for TypeData {
    fn from(value: MergedReference) -> Self {
        Self::MergedReference(Box::new(value))
    }
}

impl From<Object> for TypeData {
    fn from(value: Object) -> Self {
        Self::Object(Box::new(value))
    }
}

impl From<Module> for TypeData {
    fn from(value: Module) -> Self {
        Self::Module(Box::new(value))
    }
}

impl From<Namespace> for TypeData {
    fn from(value: Namespace) -> Self {
        Self::Namespace(Box::new(value))
    }
}

impl From<Tuple> for TypeData {
    fn from(value: Tuple) -> Self {
        Self::Tuple(Box::new(value))
    }
}

impl From<TypeofExpression> for TypeData {
    fn from(value: TypeofExpression) -> Self {
        Self::TypeofExpression(Box::new(value))
    }
}

impl From<TypeofValue> for TypeData {
    fn from(value: TypeofValue) -> Self {
        Self::TypeofValue(Box::new(value))
    }
}

impl TypeData {
    pub fn array_of(scope_id: ScopeId, ty: TypeReference) -> Self {
        Self::instance_of(TypeReference::from(
            TypeReferenceQualifier::from_path(scope_id, Text::new_static("Array"))
                .with_type_parameters([ty]),
        ))
    }

    pub fn as_class(&self) -> Option<&Class> {
        match self {
            Self::Class(class) => Some(class.as_ref()),
            _ => None,
        }
    }

    pub fn as_function(&self) -> Option<&Function> {
        match self {
            Self::Function(function) => Some(function.as_ref()),
            _ => None,
        }
    }

    pub fn as_object(&self) -> Option<&Object> {
        match self {
            Self::Object(object) => Some(object.as_ref()),
            _ => None,
        }
    }

    pub fn boolean() -> Self {
        Self::Boolean
    }

    #[inline]
    pub fn instance_of(instance: impl Into<TypeInstance>) -> Self {
        Self::InstanceOf(Box::new(instance.into()))
    }

    /// Returns whether the given type has been inferred.
    ///
    /// A type is considered inferred if it is anything except `Self::Unknown`,
    /// an unknown reference, or an unresolved typeof expression. Unresolved
    /// typeof expressions represent type computations (e.g., return types of
    /// cross-module function calls) that could not be flattened, so their
    /// actual type is unknown.
    pub fn is_inferred(&self) -> bool {
        match self {
            Self::Reference(TypeReference::Resolved(resolved)) => *resolved != GLOBAL_UNKNOWN_ID,
            Self::Unknown => false,
            Self::TypeofExpression(_) => false,
            _ => true,
        }
    }

    /// Returns whether the given type is a primitive type.
    pub fn is_primitive(&self) -> bool {
        match self {
            Self::BigInt
            | Self::Boolean
            | Self::Null
            | Self::Number
            | Self::String
            | Self::Symbol
            | Self::Undefined => true,
            Self::Literal(literal) => literal.is_primitive(),
            _ => false,
        }
    }

    pub fn merged_reference(
        ty: Option<impl Into<TypeReference>>,
        value_ty: Option<impl Into<TypeReference>>,
        namespace_ty: Option<impl Into<TypeReference>>,
    ) -> Self {
        Self::MergedReference(Box::new(MergedReference {
            ty: ty.map(Into::into),
            value_ty: value_ty.map(Into::into),
            namespace_ty: namespace_ty.map(Into::into),
        }))
    }

    pub fn own_members(&self) -> impl Iterator<Item = &TypeMember> {
        let members: &[TypeMember] = match self {
            Self::Class(value) => &value.members,
            Self::Interface(value) => &value.members,
            Self::Literal(value) => match value.as_ref() {
                Literal::Object(value) => value.members(),
                _ => &[],
            },
            Self::Module(value) => &value.members,
            Self::Namespace(value) => &value.members,
            Self::Object(value) => &value.members,
            _ => &[],
        };
        members.iter()
    }

    #[inline]
    pub fn number() -> Self {
        Self::Reference(TypeReference::Resolved(GLOBAL_NUMBER_KEYWORD_ID))
    }

    pub fn reference(reference: impl Into<TypeReference>) -> Self {
        Self::Reference(reference.into())
    }

    /// Returns whether the given `instance` wrapper should be stripped from
    /// this type.
    ///
    /// [`TypeData::InstanceOf`] exists primarily in order to distinguish
    /// classes from their instances. When referencing members of a class, you
    /// will access its static members, whereas when you reference members of an
    /// instance of a class, you will access its non-static members.
    ///
    /// Unfortunately, before resolving has taken place, we can't know whether a
    /// given symbol refers to a class or any other type, so we need to
    /// defensively wrap all references with [`TypeData::InstanceOf`] in places
    /// where an instance is expected. For most types however, this is overkill,
    /// and we should strip these wrappers again to ease analysis elsewhere.
    ///
    /// Then there is a second use for [`TypeData::InstanceOf`], which is to
    /// assign concrete types to generic type parameters. For some types,
    /// flattening instances makes sense _unless one of the generics is set_.
    pub fn should_flatten_instance(&self, instance: &TypeInstance) -> bool {
        match self {
            Self::AnyKeyword
            | Self::BigInt
            | Self::Boolean
            | Self::Conditional
            | Self::Global
            | Self::ImportNamespace(_)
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
            | Self::Union(_) => instance.type_parameters.is_empty(),
            Self::Class(_)
            | Self::Generic(_)
            | Self::MergedReference(_)
            // For references, we don't know. If a reference was pointing to a
            // class, stripping the instance would change its meaning.
            | Self::Reference(_)
            | Self::TypeOperator(_)
            | Self::IndexedAccess(_)
            | Self::Extends(_)
            | Self::TypeofExpression(_)
            | Self::TypeofType(_)
            | Self::TypeofValue(_) => false,
        }
    }

    #[inline]
    pub fn string() -> Self {
        Self::Reference(TypeReference::Resolved(GLOBAL_STRING_KEYWORD_ID))
    }

    pub fn type_parameters(&self) -> Option<&[TypeReference]> {
        match self {
            Self::Class(class) => Some(&class.type_parameters),
            Self::Function(function) => Some(&function.type_parameters),
            Self::InstanceOf(type_instance) => Some(&type_instance.type_parameters),
            Self::Interface(interface) => Some(&interface.type_parameters),
            _ => None,
        }
    }

    #[inline]
    pub const fn unknown() -> Self {
        UNKNOWN_DATA
    }
}

/// A class definition.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct Class {
    /// Name of the class, if specified in the definition.
    pub name: Option<Text>,

    /// The class's type parameters.
    pub type_parameters: Box<[TypeReference]>,

    /// Type of another class being extended by this one.
    pub extends: Option<TypeReference>,

    /// Interfaces being implemented by this class.
    pub implements: Box<[TypeReference]>,

    /// The types named in the `extends` clauses of the interfaces merged into
    /// the class, in source order, as `A` for `interface N extends A {}` next
    /// to `class N {}`. TypeScript merges a class with the interfaces of its
    /// name in its scope.
    ///
    /// These are instance types, as in any `extends` clause of an interface.
    /// [`Self::extends`] differs because it names the parent class as a value.
    /// The instances of the class inherit the members of these types, and
    /// `instanceof` counts the class as derived from them. The members that
    /// the interfaces declare follow the class's own in [`Self::members`].
    pub interface_bases: Box<[TypeReference]>,

    /// Class members.
    pub members: Box<[TypeMember]>,

    /// The scope that the class declaration or expression opens, or `None`
    /// for a class without one, such as a generated global.
    ///
    /// Two classes with the same contents and different scopes are different
    /// types, so `instanceof` tells apart `class K { k = 1 }` in two
    /// namespaces of one module. Raw types are deduplicated by content, so
    /// without the scope those classes would be one type. One declaration
    /// gives one type wherever it is collected, because its scope is the same.
    pub scope_id: Option<ScopeId>,
}

/// A constructor definition.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct Constructor {
    /// Generic type parameters used in the call signature.
    pub type_parameters: Box<[TypeReference]>,

    /// Call parameter of the constructor.
    pub parameters: Box<[ConstructorParameter]>,

    /// Return type when the constructor is called.
    pub return_type: Option<TypeReference>,
}

/// A constructor parameter.
#[derive(Clone, Debug, Default, Eq, Hash, PartialEq)]
pub struct ConstructorParameter {
    pub parameter: FunctionParameter,

    /// Optional visibility, if the parameter declares a class field.
    pub accessibility: Option<TypeMemberAccessibility>,
}

/// Tracks two types that are associated with the same name.
///
/// TypeScript allows types and values to exist with the same name within the
/// same scope. Such duality can even be tracked across modules, because a
/// single imported symbol can import both the value and the type meaning
/// associated with a single name.
///
/// Ultimately, both references are _types_, since those are what's being
/// tracked by the type system. But one is the type associated with a given
/// name, while the other is the type of the value associated with the same
/// name.
///
/// With a dual reference, which type gets used depends entirely on context.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct MergedReference {
    pub ty: Option<TypeReference>,
    pub value_ty: Option<TypeReference>,
    pub namespace_ty: Option<TypeReference>,
}

impl MergedReference {
    /// Maps the references using the given `mapper` function.
    ///
    /// Returns a [`TypeData::MergedReference`] if multiple mapped references
    /// remain, and a regular [`TypeData::Reference`] if only a single reference
    /// remains.
    ///
    /// Returns `None` if all references are mapped to `None`.
    pub fn map_references(
        &self,
        mapper: impl Fn(&TypeReference) -> Option<TypeReference>,
    ) -> Option<TypeData> {
        let ty = self.ty.as_ref().and_then(&mapper);
        let value_ty = self.value_ty.as_ref().and_then(&mapper);
        let namespace_ty = self.namespace_ty.as_ref().and_then(&mapper);
        match (ty, value_ty, namespace_ty) {
            (None, None, None) => None,
            (Some(reference), None, None)
            | (None, Some(reference), None)
            | (None, None, Some(reference)) => Some(TypeData::Reference(reference)),
            (ty, value_ty, namespace_ty) => Some(TypeData::from(Self {
                ty,
                value_ty,
                namespace_ty,
            })),
        }
    }
}

/// A function definition.
#[derive(Clone, Debug, Default, Eq, Hash, PartialEq)]
pub struct Function {
    /// Whether the function has an `async` specifier or not.
    pub is_async: bool,

    /// Generic type parameters defined in the function signature.
    pub type_parameters: Box<[TypeReference]>,

    /// Name of the function, if specified in the definition.
    pub name: Option<Text>,

    /// Call parameters of the function.
    pub parameters: Box<[FunctionParameter]>,

    /// The function's return type.
    pub return_type: ReturnType,
}

impl Function {
    pub fn with_return_type(self, ty: TypeReference) -> Self {
        Self {
            return_type: ReturnType::Type(ty),
            ..self
        }
    }

    /// Returns whether a parameter of the function has a literal type, such
    /// as `"a"`, `1`, `true`, `null`, or a template literal type without
    /// substitutions, which makes TypeScript try the signature before the
    /// other overloads of a call. `data` returns the data that a reference to
    /// the module's own table stands for.
    pub fn is_specialized<'a>(
        &self,
        data: impl Fn(&TypeReference) -> Option<&'a TypeData>,
    ) -> bool {
        self.parameters
            .iter()
            .any(|parameter| match data(parameter.ty()) {
                Some(TypeData::Null) => true,
                Some(TypeData::Literal(literal)) => match literal.as_ref() {
                    Literal::BigInt(_)
                    | Literal::Boolean(_)
                    | Literal::Number(_)
                    | Literal::String(_) => true,
                    Literal::Template(text) => !text.contains("${"),
                    Literal::Object(_) | Literal::RegExp(_) => false,
                },
                _ => false,
            })
    }
}

/// Definition of a function argument.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub enum FunctionParameter {
    Named(NamedFunctionParameter),
    Pattern(PatternFunctionParameter),
}

impl Default for FunctionParameter {
    fn default() -> Self {
        Self::Pattern(PatternFunctionParameter {
            ty: TypeReference::unknown(),
            bindings: [].into(),
            is_optional: false,
            is_rest: false,
        })
    }
}

impl FunctionParameter {
    /// Returns the type of the binding named `name`, or unknown when this
    /// parameter does not declare it.
    pub fn binding_type(&self, name: &Text) -> TypeReference {
        match self {
            Self::Named(named) => named.ty.clone(),
            Self::Pattern(pattern) => pattern
                .bindings
                .iter()
                .find_map(|binding| (binding.name == *name).then(|| binding.ty.clone()))
                .unwrap_or_default(),
        }
    }

    pub fn ty(&self) -> &TypeReference {
        match self {
            Self::Named(named) => &named.ty,
            Self::Pattern(pattern) => &pattern.ty,
        }
    }

    pub fn is_optional(&self) -> bool {
        match self {
            Self::Named(named) => named.is_optional,
            Self::Pattern(pattern) => pattern.is_optional,
        }
    }

    pub fn is_rest(&self) -> bool {
        match self {
            Self::Named(named) => named.is_rest,
            Self::Pattern(pattern) => pattern.is_rest,
        }
    }
}

/// A plain function parameter where the name of the parameter is also the name
/// of the binding.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct NamedFunctionParameter {
    /// Name of the parameter.
    pub name: Text,

    /// Type of the parameter.
    pub ty: TypeReference,

    /// Whether the parameter is optional or not.
    pub is_optional: bool,

    /// Whether this is a rest parameter (`...`) or not.
    pub is_rest: bool,
}

/// A function parameter that is bound to either one or more positional
/// parameters, and which may or may not be destructured into multiple bindings.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct PatternFunctionParameter {
    /// Bindings created for the parameter within the function body.
    pub bindings: Box<[FunctionParameterBinding]>,

    /// Type of the parameter.
    pub ty: TypeReference,

    /// Whether the parameter is optional or not.
    pub is_optional: bool,

    /// Whether this is a rest parameter (`...`) or not.
    pub is_rest: bool,
}

/// An individual binding created from a function parameter.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct FunctionParameterBinding {
    pub name: Text,
    pub ty: TypeReference,
}

/// Definition of a generic type parameter.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct GenericTypeParameter {
    /// Whether inline call arguments use const-like inference for this parameter.
    pub is_const: bool,
    /// Name of the type parameter.
    pub name: Text,

    /// Optional constraint of the parameter.
    pub constraint: TypeReference,

    /// Default to use if the parameter is unknown.
    pub default: TypeReference,
}

/// An interface definition.
#[derive(Clone, Hash, Eq, PartialEq)]
pub struct Interface {
    /// Name of the interface.
    pub name: Text,

    /// The interface's type parameters.
    pub type_parameters: Box<[TypeReference]>,

    /// Types being extended by this interface.
    pub extends: Box<[TypeReference]>,

    /// Interface members.
    pub members: Box<[TypeMember]>,

    /// The scope that the interface declaration opens, or `None` for an
    /// interface without one, such as a generated global. It tells apart
    /// interfaces with the same contents, as [`Class::scope_id`] does for
    /// classes.
    pub scope_id: Option<ScopeId>,
}

impl Debug for Interface {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Interface")
            .field("name", &self.name)
            .field("type_parameters", &self.type_parameters)
            .field("extends", &self.extends)
            .finish()
    }
}

/// The intersection between other types.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct Intersection(pub(super) Box<[TypeReference]>);

impl Intersection {
    pub fn types(&self) -> &[TypeReference] {
        &self.0
    }
}

/// Literal value used as a type.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub enum Literal {
    BigInt(Text),
    Boolean(BooleanLiteral),
    Number(NumberLiteral),
    Object(ObjectLiteral),
    RegExp(RegexpLiteral),
    String(StringLiteral),
    Template(Text), // TODO: Custom impl of PartialEq for template literals
}

impl Literal {
    /// Returns whether the literal is a primitive type.
    pub fn is_primitive(&self) -> bool {
        matches!(
            self,
            Self::BigInt(_)
                | Self::Boolean(_)
                | Self::Number(_)
                | Self::String(_)
                | Self::Template(_)
        )
    }
}

/// A module definition.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct Module {
    pub name: Text,
    pub members: Box<[TypeMember]>,
}

/// A namespace definition.
#[derive(Clone, Eq, Hash, PartialEq)]
pub struct Namespace {
    pub path: Path,
    pub members: Box<[TypeMember]>,

    /// The scope that declares the outermost namespace around this one, or
    /// the scope that declares this one when no namespace encloses it. `None`
    /// when Biome has no scopes for the declaration.
    ///
    /// Together with [`Self::enclosing`], it tells namespaces with the same
    /// path apart the way TypeScript does. Namespaces of one name merge when
    /// the same namespace or scope declares them. So `namespace M {}` twice in
    /// one module is one type that holds the members of both, while
    /// `namespace A { namespace N {} }` and `namespace B { namespace N {} }`
    /// are two.
    pub scope_id: Option<ScopeId>,

    /// The names of the namespaces around this one, outermost first, as
    /// `["A"]` for `N` in `namespace A { namespace N {} }`.
    pub enclosing: Box<[Text]>,
}

impl Debug for Namespace {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Namespace")
            .field("path", &self.path)
            .field("members", &self.members)
            .finish()
    }
}

/// An object definition.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct Object {
    /// Optional prototype of the object.
    ///
    /// The type that would be returned by `Object.getPrototypeOf()` or the
    /// legacy `object.__proto__`.
    pub prototype: Option<TypeReference>,

    /// The object's own members.
    pub members: Box<[TypeMember]>,

    /// Whether the object may carry members beyond those in `members`.
    ///
    /// Object expressions can contain parts that inference cannot expand into
    /// individual members, such as a spread of another value. `members` then
    /// lists only what could be modelled, and the absence of a name is no proof
    /// that the object lacks it. Consumers that draw conclusions from a missing
    /// member must treat such an object as inconclusive.
    pub has_unknown_members: bool,

    /// Whether the type describes the object that an object expression
    /// creates, or any value with the object's members.
    pub kind: ObjectKind,
}

/// What the values of an [`Object`] type are known to be.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum ObjectKind {
    /// Any value that has the object's members, as a type literal such as
    /// `{ length: number }` describes. Primitives such as `0` or `""` can
    /// satisfy a shape, so its values are not always truthy.
    Shape,
    /// The object that an object expression such as `{ length: 0 }` creates.
    /// It is never a primitive, so it is always truthy.
    Expression,
}

/// Object literal used as a type.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct ObjectLiteral(pub(super) Box<[TypeMember]>);

impl ObjectLiteral {
    pub fn into_members(self) -> Box<[TypeMember]> {
        self.0
    }

    pub fn members(&self) -> &[TypeMember] {
        &self.0
    }
}

/// Path used to identify a type.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub enum Path {
    /// Path consisting of a single identifier.
    Identifier(Text),

    /// Qualified path of identifiers, such as `foo.bar`.
    Qualified(Box<[Text]>),
}

impl From<Text> for Path {
    fn from(identifier: Text) -> Self {
        Self::Identifier(identifier)
    }
}

impl Path {
    /// Creates a new path from its path in reverse order.
    ///
    /// For example, if you wish to create the path for `foo.bar`, the parts
    /// should be `["bar", "foo"]`. This is an optimisation used during local
    /// inference from the CST.TokenText
    pub fn from_reversed_parts(mut parts: Vec<Text>) -> Self {
        match parts.len() {
            0 => Self::Identifier(Text::new_static("")),
            1 => Self::Identifier(parts.remove(0)),
            _ => {
                parts.reverse();
                Self::Qualified(parts.into())
            }
        }
    }

    #[inline]
    pub fn identifier(&self) -> Option<&Text> {
        match self {
            Self::Identifier(identifier) => Some(identifier),
            _ => None,
        }
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    #[inline]
    pub fn is_identifier(&self, ident: &str) -> bool {
        match self {
            Self::Identifier(identifier) => identifier.text() == ident,
            _ => false,
        }
    }

    #[inline]
    pub fn iter(&self) -> impl Iterator<Item = &Text> {
        PathIterator {
            path: self,
            index: 0,
        }
    }

    #[inline]
    pub fn len(&self) -> usize {
        match self {
            Self::Identifier(_) => 1,
            Self::Qualified(identifiers) => identifiers.len(),
        }
    }
}

struct PathIterator<'a> {
    path: &'a Path,
    index: usize,
}

impl<'a> Iterator for PathIterator<'a> {
    type Item = &'a Text;

    fn next(&mut self) -> Option<Self::Item> {
        match self.path {
            Path::Identifier(identifier) => (self.index == 0).then(|| {
                self.index = 1;
                identifier
            }),
            Path::Qualified(identifiers) => identifiers.get(self.index).inspect(|_| {
                self.index += 1;
            }),
        }
    }
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub enum ReturnType {
    Type(TypeReference),
    Predicate(Box<PredicateReturnType>),
    Asserts(Box<AssertsReturnType>),
    InferredPredicate(Box<InferredPredicateReturnType>),
}

impl Default for ReturnType {
    fn default() -> Self {
        Self::Type(UNKNOWN_REFERENCE)
    }
}

impl ReturnType {
    /// Returns the type that the function returns, or `None` when it returns
    /// a type predicate or an assertion. For a function whose type predicate
    /// inference decides ([`Self::InferredPredicate`]), returns the type of
    /// the value that its body returns, which is its return type when it has
    /// no type predicate.
    pub fn as_type(&self) -> Option<&TypeReference> {
        match self {
            Self::Type(ty) => Some(ty),
            Self::InferredPredicate(predicate) => Some(&predicate.ty),
            Self::Predicate(_) | Self::Asserts(_) => None,
        }
    }
}

/// Defines the function to which it applies to be a predicate that tests
/// whether one of its arguments is of a given type.
///
/// Predicate functions return `boolean` at runtime.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct PredicateReturnType {
    pub parameter_name: Text,
    pub ty: TypeReference,
}

/// Defines the function to which it applies to be an assertion that asserts
/// one of its arguments to be of a given type.
///
/// Assertion functions throw at runtime if the type assertion fails.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct AssertsReturnType {
    pub parameter_name: Text,
    pub ty: TypeReference,
}

/// The return type of a function without a return type annotation whose body
/// returns a single boolean test of a parameter, as in
/// `(v: unknown) => typeof v === "string"`, for which TypeScript may infer a
/// type predicate, here `v is string`.
///
/// Only the module's flow tells whether the function has one, so the
/// conversion to the inferred representation gives a type predicate about
/// `parameter_name` when `target` resolves to a type, and the plain return
/// type `ty` when it resolves to `Unknown`.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct InferredPredicateReturnType {
    /// The name of the parameter that the type predicate would test.
    pub parameter_name: Text,
    /// A reference to a [`TypeofInferredPredicateExpression`] of the function.
    pub target: TypeReference,
    /// The type of the values that the body returns, as for a function
    /// without a type predicate.
    pub ty: TypeReference,
}

/// Tuple type.
///
/// Tuples in TypeScript are created using `Array`s of a fixed size.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct Tuple {
    pub(super) elements: Box<[TupleElementType]>,
    /// Whether the elements describe an ordinary mutable array expression.
    ///
    /// For example, `mutable` sets this flag, while `fixed` does not:
    ///
    /// ```ts
    /// const mutable = ["A", "B"];
    /// const fixed = ["A", "B"] as const;
    /// ```
    ///
    /// The initial values of `mutable` do not describe every value it can hold.
    /// A tuple annotation such as `["A", "B"]` also leaves this flag unset.
    pub is_inferred_array: bool,
}

impl Tuple {
    pub fn elements(&self) -> &[TupleElementType] {
        &self.elements
    }

    /// Returns the element at the given index.
    pub fn get_element(&self, index: usize) -> Option<&TupleElementType> {
        self.elements
            .get(index)
            .or_else(|| self.elements.last().filter(|last| last.is_rest))
    }

    /// Returns a new tuple starting at the given index.
    pub fn slice_from(&self, index: usize) -> Self {
        Self {
            elements: self
                .elements
                .iter()
                .skip(index)
                .map(|element| TupleElementType {
                    ty: element.ty.clone(),
                    name: element.name.clone(),
                    ..*element
                })
                .collect(),
            is_inferred_array: self.is_inferred_array,
        }
    }
}

/// An individual element within a tuple.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct TupleElementType {
    /// Type of the element.
    pub ty: TypeReference,

    /// Name of the element, if it has one.
    pub name: Option<Text>,

    /// Whether this element is optional or not.
    pub is_optional: bool,

    /// Whether this is a rest element (`...`) or not.
    pub is_rest: bool,
}

/// Members of a definition, such as an object, namespace or module.
#[derive(Clone, Eq, Hash, PartialEq)]
pub struct TypeMember {
    pub kind: TypeMemberKind,
    pub ty: TypeReference,
}

impl Debug for TypeMember {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> FormatResult {
        let mut debug_struct = formatter.debug_struct("TypeMember");
        debug_struct
            .field("kind", &self.kind.without_const_asserted())
            .field("ty", &self.ty);
        if self.is_const_asserted() {
            debug_struct.field("is_const_asserted", &true);
        }
        debug_struct.finish()
    }
}

impl TypeMember {
    /// Returns whether this member is optional.
    #[inline]
    pub fn is_optional(&self) -> bool {
        self.kind.is_optional()
    }

    /// Returns whether this member carries `as const` provenance.
    #[inline]
    pub fn is_const_asserted(&self) -> bool {
        self.kind.is_const_asserted()
    }

    /// Returns whether this member is a property declared `readonly` or a
    /// property of an object literal under an `as const` assertion. See
    /// [`TypeMemberKind::is_readonly`].
    #[inline]
    pub fn is_readonly(&self) -> bool {
        self.kind.is_readonly()
    }

    pub fn has_name(&self, name: &str) -> bool {
        self.kind.has_name(name)
    }

    #[inline]
    pub fn is_constructor(&self) -> bool {
        self.kind.is_constructor()
    }

    pub fn is_index_signature_with_ty(&self, predicate: impl Fn(&TypeReference) -> bool) -> bool {
        match &self.kind {
            TypeMemberKind::IndexSignature(index_signature_type)
            | TypeMemberKind::ConstAssertedIndexSignature(index_signature_type) => {
                predicate(index_signature_type)
            }
            _ => false,
        }
    }

    /// Returns whether this member is keyed by a type reference matching
    /// `predicate`, whether the key is spelled as an index signature or as a
    /// computed value.
    pub fn is_keyed_member_with_ty(&self, predicate: impl Fn(&TypeReference) -> bool) -> bool {
        match &self.kind {
            TypeMemberKind::IndexSignature(key_type)
            | TypeMemberKind::ConstAssertedIndexSignature(key_type)
            | TypeMemberKind::ComputedStatic(key_type)
            | TypeMemberKind::ConstAssertedComputedStatic(key_type)
            | TypeMemberKind::ComputedValue(key_type)
            | TypeMemberKind::ConstAssertedComputedValue(key_type) => predicate(key_type),
            _ => false,
        }
    }

    #[inline]
    pub fn is_getter(&self) -> bool {
        self.kind.is_getter()
    }

    #[inline]
    pub fn is_static(&self) -> bool {
        self.kind.is_static()
    }

    pub fn name(&self) -> Option<Text> {
        self.kind.name()
    }
}

/// Kind of a [`TypeMember`], with an optional name.
// TODO: Include setters.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub enum TypeMemberKind {
    CallSignature,
    /// A member keyed by a computed value, such as `[Symbol.dispose]`. The reference is the key's
    /// type. Currently produced by the generated global types; local inference of source objects
    /// still spells computed keys as [`Self::IndexSignature`], so the two spellings coexist and
    /// [`TypeMember::is_keyed_member_with_ty`] accepts either.
    ComputedValue(TypeReference),
    ComputedStatic(TypeReference),
    ConstAssertedCallSignature,
    /// A [`Self::ComputedValue`] carried through an `as const` assertion.
    ConstAssertedComputedValue(TypeReference),
    ConstAssertedComputedStatic(TypeReference),
    ConstAssertedConstructor,
    ConstAssertedGetter(Text),
    ConstAssertedIndexSignature(TypeReference),
    ConstAssertedNamed(Text),
    ConstAssertedNamedOptional(Text),
    ConstAssertedNamedStatic(Text),
    Constructor,
    Getter(Text),
    IndexSignature(TypeReference),
    Named(Text),
    NamedOptional(Text),
    NamedStatic(Text),
    /// A [`Self::Named`] property declared `readonly`, as `v` in
    /// `{ readonly v: string }`, in a class field, or in a constructor
    /// parameter property. A `static readonly` field stays
    /// [`Self::NamedStatic`].
    ReadonlyNamed(Text),
    /// A [`Self::NamedOptional`] property declared `readonly`.
    ReadonlyNamedOptional(Text),
}

impl TypeMemberKind {
    pub fn has_name(&self, name: &str) -> bool {
        match self {
            Self::CallSignature
            | Self::ConstAssertedCallSignature
            | Self::ComputedStatic(_)
            | Self::ConstAssertedComputedStatic(_)
            | Self::ComputedValue(_)
            | Self::ConstAssertedComputedValue(_)
            | Self::IndexSignature(_)
            | Self::ConstAssertedIndexSignature(_) => false,
            Self::Constructor | Self::ConstAssertedConstructor => name == "constructor",
            Self::Getter(own_name)
            | Self::ConstAssertedGetter(own_name)
            | Self::Named(own_name)
            | Self::ConstAssertedNamed(own_name)
            | Self::NamedOptional(own_name)
            | Self::ConstAssertedNamedOptional(own_name)
            | Self::NamedStatic(own_name)
            | Self::ConstAssertedNamedStatic(own_name)
            | Self::ReadonlyNamed(own_name)
            | Self::ReadonlyNamedOptional(own_name) => *own_name == name,
        }
    }

    /// Returns whether this member kind represents an optional member.
    #[inline]
    pub fn is_optional(&self) -> bool {
        matches!(
            self,
            Self::NamedOptional(_)
                | Self::ConstAssertedNamedOptional(_)
                | Self::ReadonlyNamedOptional(_)
        )
    }

    /// Returns whether this member is a property that can't be assigned
    /// through its type: one declared `readonly`, or a property of an object
    /// literal under an `as const` assertion, including one with a computed
    /// key.
    ///
    /// A getter is never readonly here. Setters aren't collected, so a getter
    /// with a setter looks the same as one without.
    #[inline]
    pub fn is_readonly(&self) -> bool {
        matches!(
            self,
            Self::ReadonlyNamed(_)
                | Self::ReadonlyNamedOptional(_)
                | Self::ConstAssertedComputedValue(_)
                | Self::ConstAssertedComputedStatic(_)
                | Self::ConstAssertedIndexSignature(_)
                | Self::ConstAssertedNamed(_)
                | Self::ConstAssertedNamedOptional(_)
                | Self::ConstAssertedNamedStatic(_)
        )
    }

    #[inline]
    pub fn is_call_signature(&self) -> bool {
        matches!(self, Self::CallSignature | Self::ConstAssertedCallSignature)
    }

    #[inline]
    pub fn is_constructor(&self) -> bool {
        matches!(self, Self::Constructor | Self::ConstAssertedConstructor)
    }

    #[inline]
    pub fn is_getter(&self) -> bool {
        matches!(self, Self::Getter(_) | Self::ConstAssertedGetter(_))
    }

    #[inline]
    pub fn is_static(&self) -> bool {
        matches!(
            self,
            Self::Constructor
                | Self::ConstAssertedConstructor
                | Self::ComputedStatic(_)
                | Self::ConstAssertedComputedStatic(_)
                | Self::NamedStatic(_)
                | Self::ConstAssertedNamedStatic(_)
        )
    }

    #[inline]
    pub fn is_const_asserted(&self) -> bool {
        matches!(
            self,
            Self::ConstAssertedCallSignature
                | Self::ConstAssertedComputedValue(_)
                | Self::ConstAssertedComputedStatic(_)
                | Self::ConstAssertedConstructor
                | Self::ConstAssertedGetter(_)
                | Self::ConstAssertedIndexSignature(_)
                | Self::ConstAssertedNamed(_)
                | Self::ConstAssertedNamedOptional(_)
                | Self::ConstAssertedNamedStatic(_)
        )
    }

    /// Marks the member kind with `as const` provenance without growing `TypeMember`.
    pub fn with_const_asserted(self) -> Self {
        match self {
            Self::CallSignature | Self::ConstAssertedCallSignature => {
                Self::ConstAssertedCallSignature
            }
            Self::ComputedStatic(key_type) | Self::ConstAssertedComputedStatic(key_type) => {
                Self::ConstAssertedComputedStatic(key_type)
            }
            Self::ComputedValue(key_type) | Self::ConstAssertedComputedValue(key_type) => {
                Self::ConstAssertedComputedValue(key_type)
            }
            Self::Constructor | Self::ConstAssertedConstructor => Self::ConstAssertedConstructor,
            Self::Getter(name) | Self::ConstAssertedGetter(name) => Self::ConstAssertedGetter(name),
            Self::IndexSignature(index_signature_type)
            | Self::ConstAssertedIndexSignature(index_signature_type) => {
                Self::ConstAssertedIndexSignature(index_signature_type)
            }
            Self::Named(name) | Self::ConstAssertedNamed(name) | Self::ReadonlyNamed(name) => {
                Self::ConstAssertedNamed(name)
            }
            Self::NamedOptional(name)
            | Self::ConstAssertedNamedOptional(name)
            | Self::ReadonlyNamedOptional(name) => Self::ConstAssertedNamedOptional(name),
            Self::NamedStatic(name) | Self::ConstAssertedNamedStatic(name) => {
                Self::ConstAssertedNamedStatic(name)
            }
        }
    }

    /// Returns the structural member kind without `as const` provenance.
    pub fn without_const_asserted(&self) -> Self {
        match self {
            Self::ConstAssertedCallSignature => Self::CallSignature,
            Self::ConstAssertedComputedStatic(key_type) => Self::ComputedStatic(key_type.clone()),
            Self::ConstAssertedComputedValue(key_type) => Self::ComputedValue(key_type.clone()),
            Self::ConstAssertedConstructor => Self::Constructor,
            Self::ConstAssertedGetter(name) => Self::Getter(name.clone()),
            Self::ConstAssertedIndexSignature(index_signature_type) => {
                Self::IndexSignature(index_signature_type.clone())
            }
            Self::ConstAssertedNamed(name) => Self::Named(name.clone()),
            Self::ConstAssertedNamedOptional(name) => Self::NamedOptional(name.clone()),
            Self::ConstAssertedNamedStatic(name) => Self::NamedStatic(name.clone()),
            other => other.clone(),
        }
    }

    /// Makes named properties optional while preserving `as const` provenance
    /// and `readonly`.
    pub fn with_optional(self) -> Self {
        match self {
            Self::Named(name) => Self::NamedOptional(name),
            Self::ConstAssertedNamed(name) => Self::ConstAssertedNamedOptional(name),
            Self::ReadonlyNamed(name) => Self::ReadonlyNamedOptional(name),
            other => other,
        }
    }

    /// Makes optional named properties required while preserving `as const`
    /// provenance and `readonly`.
    pub fn without_optional(self) -> Self {
        match self {
            Self::NamedOptional(name) => Self::Named(name),
            Self::ConstAssertedNamedOptional(name) => Self::ConstAssertedNamed(name),
            Self::ReadonlyNamedOptional(name) => Self::ReadonlyNamed(name),
            other => other,
        }
    }

    /// Marks a named instance property as declared `readonly` and returns
    /// other kinds unchanged.
    ///
    /// Static members aren't marked because property lookups don't read them.
    /// Getters aren't marked because Biome doesn't collect setters, so it never
    /// treats a getter as readonly. A member under an `as const` assertion is
    /// readonly already.
    pub fn with_readonly(self) -> Self {
        match self {
            Self::Named(name) => Self::ReadonlyNamed(name),
            Self::NamedOptional(name) => Self::ReadonlyNamedOptional(name),
            other => other,
        }
    }

    pub fn name(&self) -> Option<Text> {
        match self {
            Self::CallSignature
            | Self::ConstAssertedCallSignature
            | Self::ComputedStatic(_)
            | Self::ConstAssertedComputedStatic(_)
            | Self::ComputedValue(_)
            | Self::ConstAssertedComputedValue(_)
            | Self::IndexSignature(_)
            | Self::ConstAssertedIndexSignature(_) => None,
            Self::Constructor | Self::ConstAssertedConstructor => {
                Some(Text::new_static("constructor"))
            }
            Self::Getter(name)
            | Self::ConstAssertedGetter(name)
            | Self::Named(name)
            | Self::ConstAssertedNamed(name)
            | Self::NamedOptional(name)
            | Self::ConstAssertedNamedOptional(name)
            | Self::NamedStatic(name)
            | Self::ConstAssertedNamedStatic(name)
            | Self::ReadonlyNamed(name)
            | Self::ReadonlyNamedOptional(name) => Some(name.clone()),
        }
    }
}

/// Instance of another type.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct TypeInstance {
    /// The type being instantiated.
    pub ty: TypeReference,

    /// Generic type parameters that should be passed onto the type being
    /// instantiated.
    pub type_parameters: Box<[TypeReference]>,
}

impl From<TypeReference> for TypeInstance {
    fn from(ty: TypeReference) -> Self {
        Self {
            ty,
            type_parameters: [].into(),
        }
    }
}

impl TypeInstance {
    pub fn has_known_type_parameters(&self) -> bool {
        self.type_parameters.iter().any(TypeReference::is_known)
    }
}

/// Reference to the type of a JavaScript expression.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub enum TypeofExpression {
    Addition(TypeofAdditionExpression),
    Await(TypeofAwaitExpression),
    BitwiseNot(TypeofBitwiseNotExpression),
    Call(TypeofCallExpression),
    CallArgument(TypeofCallArgumentExpression),
    ComputedMember(TypeofComputedMemberExpression),
    Conditional(TypeofConditionalExpression),
    DefaultedParameter(TypeofDefaultedParameterExpression),
    Destructure(TypeofDestructureExpression),
    Index(TypeofIndexExpression),
    OptionalChainIndex(TypeofIndexExpression),
    ImplicitReturn(TypeofImplicitReturnExpression),
    InferredPredicate(TypeofInferredPredicateExpression),
    IterableValueOf(TypeofIterableValueOfExpression),
    LogicalAnd(TypeofLogicalAndExpression),
    LogicalOr(TypeofLogicalOrExpression),
    New(TypeofNewExpression),
    NullishCoalescing(TypeofNullishCoalescingExpression),
    Parameter(TypeofParameterExpression),
    StaticMember(TypeofStaticMemberExpression),
    OptionalChainStaticMember(TypeofStaticMemberExpression),
    Super(TypeofThisOrSuperExpression),
    This(TypeofThisOrSuperExpression),
    Typeof(TypeofTypeofExpression),
    UnaryMinus(TypeofUnaryMinusExpression),
    WidenedLiteral(TypeofWidenedLiteralExpression),
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct TypeofAdditionExpression {
    pub left: TypeReference,
    pub right: TypeReference,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct TypeofAwaitExpression {
    pub argument: TypeReference,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct TypeofBitwiseNotExpression {
    pub argument: TypeReference,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct TypeofCallExpression {
    pub callee: TypeReference,
    pub arguments: Box<[CallArgumentType]>,
}

/// Type expected for the argument at `index` of a call or `new` expression,
/// according to the signature selected for `callee` and `arguments`.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct TypeofCallArgumentExpression {
    pub callee: TypeReference,

    /// Source arguments of the call. The slot at `index` is unknown so the
    /// expression does not depend on that argument's own type.
    pub arguments: Box<[CallArgumentType]>,

    /// Source index of the argument, before spreads are expanded.
    pub index: u16,

    pub is_constructor: bool,
}

/// The `undefined` that a function without a return type annotation returns
/// when a path reaches the end of its body, or `never` when no path does.
///
/// The collector adds it to the union of the values that a function's
/// `return` statements give, when one of them has a value and the body may
/// complete, as far as its syntax shows. Only the function's control flow
/// tells whether a path reaches the end, as in
/// `function f() { if (c) return 1; fail(); }`, which returns `number` when
/// `fail` never returns and `1 | undefined` otherwise.
///
/// Resolution without the module's flow gives `undefined`, which is never
/// narrower than TypeScript's type.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct TypeofImplicitReturnExpression {
    /// The trimmed range of the function, method, or accessor whose body ends.
    pub function: TextRange,
    /// Whether a `return` statement of the function has no value. That
    /// `return` already adds `undefined` to the union, so resolution gives
    /// `undefined` without deciding whether a path reaches the end.
    pub has_bare_return: bool,
}

/// The target of the type predicate that TypeScript infers from the body of a
/// function without a return type annotation (see
/// [`InferredPredicateReturnType`]), or `Unknown` when it infers none.
///
/// Resolution without the module's flow gives `Unknown`, so the function
/// returns its plain return type, which is never narrower than TypeScript's.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct TypeofInferredPredicateExpression {
    /// The trimmed range of the function or method.
    pub function: TextRange,
}

/// Type of the parameter at `index` of a callable type, not counting a
/// `this` parameter.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct TypeofParameterExpression {
    pub function: TypeReference,
    pub index: u16,
    pub has_initializer: bool,
}

/// Type of a parameter that has a default value, inside its function. The
/// default replaces a missing argument, so the type is `ty`, the declared type
/// of the parameter, without `undefined`. The type of `default` only decides
/// whether `undefined` is removed: it stays when the default may be
/// `undefined` itself.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct TypeofDefaultedParameterExpression {
    pub ty: TypeReference,
    pub default: TypeReference,
}

/// Represents the type of a ternary expression.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct TypeofConditionalExpression {
    pub test: TypeReference,
    pub consequent: TypeReference,
    pub alternate: TypeReference,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct TypeofDestructureExpression {
    /// The type being destructured.
    pub ty: TypeReference,

    /// The field being destructured.
    pub destructure_field: DestructureField,
}

/// `has_initializer` on `Index` and `Name` is set when the binding has a
/// default value, which replaces a destructured `undefined`.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub enum DestructureField {
    Index { index: usize, has_initializer: bool },
    Name { name: Text, has_initializer: bool },
    RestExcept(Box<[Text]>),
    RestFrom(usize),
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct TypeofIterableValueOfExpression {
    /// The type being iterated over.
    pub ty: TypeReference,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct TypeofLogicalAndExpression {
    pub left: TypeReference,
    pub right: TypeReference,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct TypeofLogicalOrExpression {
    pub left: TypeReference,
    pub right: TypeReference,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct TypeofNewExpression {
    pub callee: TypeReference,
    pub arguments: Box<[CallArgumentType]>,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub enum CallArgumentType {
    Argument(TypeReference),
    Spread(TypeReference),
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct TypeofComputedMemberExpression {
    pub object: TypeReference,
    pub member: TypeReference,
    pub is_optional_chain: bool,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct TypeofIndexExpression {
    pub object: TypeReference,
    pub index: usize,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct TypeofNullishCoalescingExpression {
    pub left: TypeReference,
    pub right: TypeReference,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct TypeofStaticMemberExpression {
    pub object: TypeReference,
    pub member: Text,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct TypeofThisOrSuperExpression {
    /// Type from which the `this` or `super` expression should be resolved.
    pub parent: TypeReference,
}

/// Type of expressions using the `typeof` operator.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct TypeofTypeofExpression {
    /// Reference to the type of the expression from which a string
    /// representation should be created.
    pub argument: TypeReference,
}

/// Reference to the type of a named JavaScript value.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct TypeofValue {
    /// Identifier of the type being referenced.
    ///
    /// We explicitly do not allow full expressions to be used as values,
    /// meaning our inference needs to break down expressions into parts before
    /// deciding the values to reference. See [TypeofExpression] for that.
    pub identifier: Text,

    /// The resolved type.
    pub ty: TypeReference,

    /// ID of the scope from which the value is being referenced.
    pub scope_id: Option<ScopeId>,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct TypeofUnaryMinusExpression {
    /// Whether the operand syntax is a number or bigint literal.
    pub is_literal_argument: bool,
    pub argument: TypeReference,
}

/// The type that a mutable location takes from the value that initializes
/// it: the type of `value` with its fresh literal types widened to their
/// primitive types, as in TypeScript.
///
/// A fresh literal type is the type of a literal expression, such as `1` or
/// `"a"`. A conditional or logical expression, and a `const` declared
/// without a type annotation, pass on the fresh literal types of their
/// values. A literal type that an annotation or `as const` declares is not
/// fresh, so it stays:
///
/// ```ts
/// declare const flag: boolean;
/// declare const declared: "a";
/// let n = 1; // number
/// let s = flag ? declared : "b"; // "a" | string
/// ```
///
/// The collector uses this for `let` and `var` variables, class fields that
/// aren't `readonly`, parameters with a default value, and elements of array
/// expressions that a destructuring pattern takes apart, when they have no
/// type annotation, and for the return type inferred from a function's body.
/// Properties of object expressions and elements of other array expressions
/// are widened where their containing type is resolved instead, because a
/// call needs their literal types to select an overload.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct TypeofWidenedLiteralExpression {
    /// The type of the value.
    pub value: TypeReference,

    /// Whether `value` is the type of the values that a function's body
    /// returns, which TypeScript widens only when it is a single literal
    /// type: `1` becomes `number`, while `"a" | "b"` stays.
    pub is_return_type: bool,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct TypeOperatorType {
    pub operator: TypeOperator,
    pub ty: TypeReference,
}

/// Stores the two types used by a TypeScript indexed access.
///
/// In this example, `object` refers to `typeof values` and `index` refers to
/// `number`. Both are kept as references until inference can resolve them:
///
/// ```ts
/// const values = ["A", "B", "C"] as const;
/// type Letter = (typeof values)[number];
/// ```
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct IndexedAccessType {
    pub object: TypeReference,
    pub index: TypeReference,
}

/// Stores the parts of a TypeScript mapped type.
///
/// In this example, `type_parameter` refers to `K`, `keys` refers to the
/// operand of `keyof T`, `ty` refers to `T[K]`, and the optional modifier
/// records the `?`:
///
/// ```ts
/// type Optional<T> = { [K in keyof T]?: T[K] };
/// ```
///
/// Mapped types with an `as` clause are collected as unknown.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct MappedType {
    /// The type parameter declared between the brackets.
    pub type_parameter: TypeReference,

    /// The keys the type parameter iterates over.
    pub keys: MappedTypeKeys,

    /// The type of every property. Unknown if the annotation is missing.
    pub ty: TypeReference,

    pub readonly_modifier: Option<MappedTypeModifier>,

    pub optional_modifier: Option<MappedTypeModifier>,
}

/// The keys iterated by a [`MappedType`].
///
/// For `{ [K in keyof T]: ... }`, [`Self::Keyof`] stores `T`, not the keys of
/// `T`. Evaluation computes the keys from the members of `T` and also needs
/// those members for two other reasons:
///
/// - `T[K]` evaluates to the type of the member named by each key.
/// - A property is optional when the member of `T` is optional.
///
/// In this example, `Copy` evaluates to `{ a: number; b?: string | undefined }`.
/// The keys `"a" | "b"` alone wouldn't tell evaluation that `b` is optional or
/// what type `Source[K]` has for each key:
///
/// ```ts
/// type Source = { a: number; b?: string };
/// type Copy = { [K in keyof Source]: Source[K] };
/// ```
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub enum MappedTypeKeys {
    /// The keys of `T` in `{ [K in keyof T]: ... }`. Stores `T`.
    Keyof(TypeReference),

    /// Any other key type, as in `{ [K in "a" | "b"]: ... }`. Stores the key
    /// type itself.
    Type(TypeReference),
}

impl MappedTypeKeys {
    /// Returns the stored type: the operand `T` for `keyof T`, or the key type
    /// itself otherwise.
    pub fn operand(&self) -> &TypeReference {
        match self {
            Self::Keyof(ty) | Self::Type(ty) => ty,
        }
    }
}

/// Whether a mapped type adds (`+?`, `?`) or removes (`-?`) a modifier.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum MappedTypeModifier {
    Add,
    Remove,
}

/// Stores the operands of a TypeScript conditional type.
///
/// In this example, `check_type` refers to `T`, `extends_type` refers to
/// `Promise<infer U>`, `true_type` refers to `U`, and `false_type` refers to
/// `T`. `infer_types` holds the generic declared by `infer U`:
///
/// ```ts
/// type Unwrap<T> = T extends Promise<infer U> ? U : T;
/// ```
///
/// The conditional is `distributive` because its check type is a bare type
/// parameter. Instantiating `Unwrap<Promise<string> | number>` evaluates the
/// conditional once for each union member, producing `string | number`.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct ExtendsType {
    pub check_type: TypeReference,
    pub extends_type: TypeReference,
    pub true_type: TypeReference,
    pub false_type: TypeReference,
    /// Generics declared by `infer` inside `extends_type`.
    pub infer_types: Box<[TypeReference]>,
    /// Whether the check type is a bare type parameter.
    pub distributive: bool,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum TypeOperator {
    Keyof,
    Readonly,
    Unique,
}

impl FromStr for TypeOperator {
    type Err = ();

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "keyof" => Ok(Self::Keyof),
            "readonly" => Ok(Self::Readonly),
            "unique" => Ok(Self::Unique),
            _ => Err(()),
        }
    }
}

/// Reference to another type definition.
///
/// This definition may require importing from another module.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub enum TypeReference {
    Qualifier(Box<TypeReferenceQualifier>),
    Resolved(RawTypeId),
    Import(Box<TypeImportQualifier>),
}

impl Default for TypeReference {
    fn default() -> Self {
        UNKNOWN_REFERENCE
    }
}

impl From<TypeReferenceQualifier> for TypeReference {
    fn from(qualifier: TypeReferenceQualifier) -> Self {
        Self::Qualifier(Box::new(qualifier))
    }
}

impl From<RawTypeId> for TypeReference {
    fn from(resolved_id: RawTypeId) -> Self {
        Self::Resolved(resolved_id)
    }
}

impl From<TypeImportQualifier> for TypeReference {
    fn from(qualifier: TypeImportQualifier) -> Self {
        Self::Import(Box::new(qualifier))
    }
}

impl TypeReference {
    /// Returns a reference to an unknown type.
    pub const fn unknown() -> Self {
        UNKNOWN_REFERENCE
    }

    /// Returns `true` if the reference references anything but
    /// [`TypeData::Unknown`].
    ///
    /// See [`Self::is_unknown()`].
    #[inline]
    pub const fn is_known(&self) -> bool {
        !self.is_unknown()
    }

    /// Returns `true` if the reference references [`TypeData::Unknown`],
    /// `false` otherwise.
    ///
    /// Returns `false` if the reference references
    /// [`TypeData::UnknownKeyword`]. See [`TypeData::is_unknown_keyword()`] if
    /// you want to know if a type matches the `unknown` keyword.
    #[inline]
    pub const fn is_unknown(&self) -> bool {
        match self {
            Self::Import(_) | Self::Qualifier(_) => false,
            Self::Resolved(resolved_id) => resolved_id.is_unknown(),
        }
    }

    /// Merges the generic type parameters referenced by `incoming` into `base`.
    pub fn merge_parameters(base: &[Self], incoming: &[Self]) -> Box<[Self]> {
        base.iter()
            .enumerate()
            .map(|(i, param)| incoming.get(i).unwrap_or(param).clone())
            .collect()
    }

    pub fn with_excluded_binding_id(self, binding_id: BindingId) -> Self {
        match self {
            Self::Qualifier(qualifier) => {
                Self::Qualifier(Box::new(qualifier.with_excluded_binding_id(binding_id)))
            }
            other => other,
        }
    }
}

/// Qualifier for a type that should be imported from another module.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct TypeImportQualifier {
    /// The imported symbol.
    pub symbol: ImportSymbol,

    /// The module specifier as it appeared in source text.
    pub specifier: Arc<Text>,

    /// If `true`, this qualifier imports the type only.
    pub type_only: bool,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub enum ImportSymbol {
    /// Imports the `default` export.
    Default,

    /// Imports a named symbol.
    Named(Text),

    /// Imports all symbols, including the `default` export.
    All,
}

impl From<Text> for ImportSymbol {
    fn from(name: Text) -> Self {
        Self::Named(name)
    }
}

impl From<&'static str> for ImportSymbol {
    fn from(name: &'static str) -> Self {
        Self::Named(name.into())
    }
}

/// Path of identifiers to a referenced type, with associated type parameters.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct TypeReferenceQualifier {
    /// The identifier path.
    pub path: Path,

    /// Generic type parameters specified in the reference.
    pub type_parameters: Box<[TypeReference]>,

    /// ID of the scope from which the qualifier is being referenced.
    pub scope_id: ScopeId,

    /// If `true`, this qualifier can reference types (and namespaces) only.
    pub type_only: bool,

    /// Optional [`BindingId`] this qualifier may not reference.
    ///
    /// This is used to prevent self-references.
    pub excluded_binding_id: Option<BindingId>,
}

impl TypeReferenceQualifier {
    pub fn has_known_type_parameters(&self) -> bool {
        self.type_parameters.iter().any(TypeReference::is_known)
    }

    /// Checks whether this type qualifier references an `Array` type.
    ///
    /// This method simply checks whether the reference is for a literal
    /// `Array`, without considering whether another symbol named `Array` is
    /// in scope. It can be used _after_ type resolution has failed to find a
    /// `Array` symbol in scope, but should not be used _instead of_ such type
    /// resolution.
    pub fn is_array(&self) -> bool {
        self.path.is_identifier("Array")
    }

    /// Checks whether this type qualifier references a `Promise` type.
    ///
    /// This method simply checks whether the reference is for a literal
    /// `Promise`, without considering whether another symbol named `Promise` is
    /// in scope. It can be used _after_ type resolution has failed to find a
    /// `Promise` symbol in scope, but should not be used _instead of_ such type
    /// resolution.
    pub fn is_promise(&self) -> bool {
        self.path.is_identifier("Promise")
    }

    /// Checks whether this type qualifier references a `Record` type.
    ///
    /// This method simply checks whether the reference is for a literal
    /// `Record`, without considering whether another symbol named `Record` is
    /// in scope. It can be used _after_ type resolution has failed to find a
    /// `Record` symbol in scope, but should not be used _instead of_ such type
    /// resolution.
    pub fn is_record(&self) -> bool {
        self.path.is_identifier("Record")
    }

    /// Checks whether this type qualifier references a `Pick` type.
    ///
    /// This method simply checks whether the reference is for a literal
    /// `Pick`, without considering whether another symbol named `Pick` is
    /// in scope. It can be used _after_ type resolution has failed to find a
    /// `Pick` symbol in scope, but should not be used _instead of_ such type
    /// resolution.
    pub fn is_pick(&self) -> bool {
        self.path.is_identifier("Pick")
    }

    /// Checks whether this type qualifier references an `Omit` type.
    ///
    /// This method simply checks whether the reference is for a literal
    /// `Omit`, without considering whether another symbol named `Omit` is
    /// in scope. It can be used _after_ type resolution has failed to find an
    /// `Omit` symbol in scope, but should not be used _instead of_ such type
    /// resolution.
    pub fn is_omit(&self) -> bool {
        self.path.is_identifier("Omit")
    }

    /// Checks whether this type qualifier references a `Partial` type.
    ///
    /// This method simply checks whether the reference is for a literal
    /// `Partial`, without considering whether another symbol named `Partial` is
    /// in scope. It can be used _after_ type resolution has failed to find a
    /// `Partial` symbol in scope, but should not be used _instead of_ such type
    /// resolution.
    pub fn is_partial(&self) -> bool {
        self.path.is_identifier("Partial")
    }

    /// Checks whether this type qualifier references a `Required` type.
    ///
    /// This method simply checks whether the reference is for a literal
    /// `Required`, without considering whether another symbol named `Required` is
    /// in scope. It can be used _after_ type resolution has failed to find a
    /// `Required` symbol in scope, but should not be used _instead of_ such type
    /// resolution.
    pub fn is_required(&self) -> bool {
        self.path.is_identifier("Required")
    }

    /// Checks whether this type qualifier references a `Readonly` type.
    ///
    /// This method simply checks whether the reference is for a literal
    /// `Readonly`, without considering whether another symbol named `Readonly` is
    /// in scope. It can be used _after_ type resolution has failed to find a
    /// `Readonly` symbol in scope, but should not be used _instead of_ such type
    /// resolution.
    pub fn is_readonly(&self) -> bool {
        self.path.is_identifier("Readonly")
    }

    /// Checks whether this type qualifier references the `Map` type.
    pub fn is_map(&self) -> bool {
        self.path.is_identifier("Map")
    }

    /// Checks whether this type qualifier references the `Set` type.
    pub fn is_set(&self) -> bool {
        self.path.is_identifier("Set")
    }

    /// Checks whether this type qualifier references the `WeakMap` type.
    pub fn is_weak_map(&self) -> bool {
        self.path.is_identifier("WeakMap")
    }

    pub fn with_excluded_binding_id(mut self, binding_id: BindingId) -> Self {
        self.excluded_binding_id = Some(binding_id);
        self
    }

    pub fn without_type_parameters(&self) -> Self {
        Self {
            path: self.path.clone(),
            type_parameters: [].into(),
            scope_id: self.scope_id,
            type_only: self.type_only,
            excluded_binding_id: self.excluded_binding_id,
        }
    }
}

// Re-export BindingId and ScopeId from biome_js_semantic to avoid duplication.
// These types represent the same semantic concepts and should have a single source of truth.
pub use biome_js_semantic::{BindingId, ScopeId};

/// Accessibility of a type member.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub enum TypeMemberAccessibility {
    Private,
    Protected,
    #[default]
    Public,
}

/// A union of types.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct Union(pub(super) Box<[TypeReference]>);

impl Union {
    pub fn contains(&self, ty: &TypeReference) -> bool {
        self.0.contains(ty)
    }

    pub fn into_types(self) -> Vec<TypeReference> {
        self.0.into_vec()
    }

    pub fn types(&self) -> &[TypeReference] {
        &self.0
    }

    pub fn with_type(&self, ty: TypeReference) -> Self {
        Self(self.0.iter().cloned().chain(Some(ty)).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::{RawTypeId, TypeId};
    use crate::globals_ids::{STRING_KEYWORD_ID_GLOBAL_TYPE_ID, UNKNOWN_ID_GLOBAL_TYPE_ID};

    #[test]
    fn raw_type_id_identifies_unknown() {
        assert!(RawTypeId::Global(UNKNOWN_ID_GLOBAL_TYPE_ID).is_unknown());
        assert!(!RawTypeId::Global(STRING_KEYWORD_ID_GLOBAL_TYPE_ID).is_unknown());
        assert!(!RawTypeId::Local(TypeId::new(0)).is_unknown());
    }

    #[test]
    fn raw_type_id_debug_is_readable() {
        assert_eq!(
            format!("{:?}", RawTypeId::Global(STRING_KEYWORD_ID_GLOBAL_TYPE_ID)),
            "string"
        );
        assert_eq!(
            format!("{:?}", RawTypeId::Local(TypeId::new(3))),
            "Local TypeId(3)"
        );
    }

    #[test]
    fn type_id_accepts_largest_index() {
        assert_eq!(TypeId::new(u32::MAX as usize).index(), u32::MAX as usize);
    }

    #[cfg(target_pointer_width = "64")]
    #[test]
    #[should_panic(expected = "type index exceeds u32::MAX")]
    fn type_id_rejects_overflow() {
        let _ = TypeId::new(u32::MAX as usize + 1);
    }
}
