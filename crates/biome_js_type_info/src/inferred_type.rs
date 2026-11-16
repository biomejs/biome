mod any_type_kind;
mod boolean_coercion;
mod spread_misuse;
pub use any_type_kind::AnyTypeKind;
pub use boolean_coercion::BooleanCoercion;
pub use spread_misuse::ObjectSpreadMisuse;

use crate::TypeDb;
use crate::interned_types::{
    ConditionalType, Literal, ReturnType, TypeData, TypeMember, TypeMemberKind,
};
use crate::return_type_relation::{
    ReturnTypeRelation, compare_declared_return_type_owned,
    is_escape_hatch as relation_is_escape_hatch, promise_inner as relation_promise_inner,
};
use crate::stringification::{
    StringificationAnalyzer, StringificationMode, StringificationUsefulness,
};
use crate::type_traversal::{DepthFirstVisitor, TraversalOutcome, VisitContext};
use biome_js_syntax::numbers::{
    canonicalize_js_bigint_literal, parse_js_number_with_single_rounding,
};
use biome_rowan::Text;
use rustc_hash::FxHashSet;
use std::{borrow::Cow, collections::VecDeque, fmt, ops::ControlFlow};

const MAX_TYPE_VARIANT_STEPS: usize = 1024;
const MAX_TYPE_RELATION_DEPTH: usize = 50;
const MAX_CALLABLE_TYPE_STEPS: usize = 64;
const MAX_PROMISE_TYPE_STEPS: usize = 64;

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub enum InferredSwitchCase {
    Boolean,
    BooleanLiteral(bool),
    BigInt(Text),
    Number(Text),
    String(Text),
    Null,
    Undefined,
    Symbol,
    UnsupportedLiteral,
}

/// How many variants of a type are instances of the global `Promise` class.
///
/// Returned by [`InferredType::promise_variants`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PromiseVariants {
    /// The type is a single Promise, as in `Promise<string>`.
    Single,
    /// The type is a union of Promises, as in
    /// `Promise<string> | Promise<number>`.
    All,
    /// At least one variant is a Promise and at least one other variant is
    /// not, or could not be classified, as in `Promise<string> | number`.
    Some,
    /// No variant is a Promise, as in `string | number`.
    None,
}

/// Describes why traversing nested types could not produce a result.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TypeTraversalError {
    /// A type required for the result could not be resolved.
    UnresolvedType,
    /// A nested type refers back to a type that is still being visited.
    RecursiveType,
    /// The traversal reached its maximum number of visited types.
    LimitExceeded,
}

impl fmt::Display for TypeTraversalError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::UnresolvedType => "a type could not be resolved",
            Self::RecursiveType => "a recursive type was encountered",
            Self::LimitExceeded => "the type traversal limit was exceeded",
        })
    }
}

impl std::error::Error for TypeTraversalError {}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct IgnoredPrimitiveTypes {
    pub string: bool,
    pub number: bool,
    pub boolean: bool,
    pub bigint: bool,
}

/// A Salsa-backed type value returned by type inference.
#[derive(Clone, Copy)]
pub struct InferredType<'db> {
    db: &'db dyn TypeDb,
    data: TypeData<'db>,
}

impl<'db> InferredType<'db> {
    pub const fn new(db: &'db dyn TypeDb, data: TypeData<'db>) -> Self {
        Self { db, data }
    }

    pub fn is_number_literal(self, value: f64) -> bool {
        matches!(
            self.data,
            TypeData::Literal(literal)
                if matches!(literal.literal(self.db), Literal::Number(number) if number.to_f64() == Some(value))
        )
    }

    pub fn is_number_or_number_literal(self) -> bool {
        matches!(self.data, TypeData::Number)
            || matches!(
                self.data,
                TypeData::Literal(literal)
                    if matches!(literal.literal(self.db), Literal::Number(_))
            )
    }

    pub fn is_bigint_or_bigint_literal(self) -> bool {
        matches!(self.data, TypeData::BigInt)
            || matches!(
                self.data,
                TypeData::Literal(literal)
                    if matches!(literal.literal(self.db), Literal::BigInt(_))
            )
    }

    /// Returns whether this type is the explicit `unknown` keyword.
    ///
    /// Types that inference couldn't resolve don't match.
    pub fn is_unknown_keyword(self) -> bool {
        matches!(self.data, TypeData::UnknownKeyword)
    }

    /// Returns whether `self` and `other` are the same type, and every variant
    /// of that type is `string`, `number`, `bigint`, `boolean`, `symbol`,
    /// `null`, or `undefined`.
    ///
    /// Literal types, such as `"a"` or `1`, don't match. Neither do types that
    /// inference couldn't fully resolve.
    pub fn is_same_primitive_type_as(self, other: Self) -> bool {
        self.data == other.data
            && self
                .try_all_variants_match(|data| {
                    matches!(
                        data,
                        TypeData::BigInt
                            | TypeData::Boolean
                            | TypeData::Null
                            | TypeData::Number
                            | TypeData::String
                            | TypeData::Symbol
                            | TypeData::Undefined
                    )
                })
                .unwrap_or(false)
    }

    /// Returns whether every value of this type is a primitive: a string,
    /// number, bigint, boolean, symbol, `null`, or `undefined`, including
    /// literals of those types and `void`.
    pub fn is_primitive(self) -> bool {
        matches!(self.data, TypeData::VoidKeyword) || self.data.is_primitive(self.db)
    }

    /// Returns whether every value of this type is an object, including
    /// functions, arrays, class instances, and object or regular expression
    /// literals.
    ///
    /// An intersection is object-like when all of its members are.
    pub fn is_object_like(self) -> bool {
        let data = self.data.expand_canonical_global(self.db);
        match data {
            TypeData::Literal(literal) => matches!(
                literal.literal(self.db),
                Literal::Object(_) | Literal::RegExp(_)
            ),
            TypeData::Intersection(intersection) => intersection
                .types(self.db)
                .iter()
                .all(|ty| Self::new(self.db, *ty).is_object_like()),
            data => data.is_object_like(self.db),
        }
    }

    pub fn is_bigint_literal(self, value: i64) -> bool {
        let expected = format!("{value}n");
        matches!(
            self.data,
            TypeData::Literal(literal)
                if matches!(literal.literal(self.db), Literal::BigInt(number) if canonicalize_js_bigint_literal(number.text()).as_deref() == Some(expected.as_str()))
        )
    }

    pub fn is_string_or_string_literal(self) -> bool {
        matches!(self.data, TypeData::String)
            || matches!(
                self.data,
                TypeData::Literal(literal)
                    if matches!(literal.literal(self.db), Literal::String(_))
            )
    }

    pub fn is_all_string_like(self) -> bool {
        self.try_all_variants_match(|data| {
            matches!(data, TypeData::String)
                || matches!(
                    data,
                    TypeData::Literal(literal)
                        if matches!(literal.literal(self.db), Literal::String(_))
                )
        })
        .unwrap_or(false)
    }

    /// Returns whether every variant is a string, a string literal, `null`, or
    /// `undefined`, and at least one variant is a string or a string literal.
    ///
    /// Returns `false` when the result is inconclusive, as [`Self::is_all_string_like`] does.
    pub fn is_all_string_like_or_nullish(self) -> bool {
        let mut saw_string = false;
        let all_match = self
            .try_all_variants_match(|data| match data {
                TypeData::Null | TypeData::Undefined => true,
                TypeData::String => {
                    saw_string = true;
                    true
                }
                TypeData::Literal(literal)
                    if matches!(literal.literal(self.db), Literal::String(_)) =>
                {
                    saw_string = true;
                    true
                }
                _ => false,
            })
            .unwrap_or(false);
        all_match && saw_string
    }

    /// Returns whether every variant is `void` or `undefined`.
    ///
    /// Returns `None` when unresolved types, cycles, or the traversal limit
    /// prevent a conclusive result.
    pub fn is_void_like(self) -> Option<bool> {
        self.try_all_variants_match(|data| {
            matches!(data, TypeData::VoidKeyword | TypeData::Undefined)
        })
        .ok()
    }

    pub fn is_all_number_like(self) -> bool {
        self.try_all_variants_match(|data| {
            matches!(data, TypeData::Number)
                || matches!(
                    data,
                    TypeData::Literal(literal)
                        if matches!(literal.literal(self.db), Literal::Number(_))
                )
        })
        .unwrap_or(false)
    }

    pub fn is_all_boolean_like(self) -> bool {
        self.try_all_variants_match(|data| {
            matches!(data, TypeData::Boolean)
                || matches!(
                    data,
                    TypeData::Literal(literal)
                        if matches!(literal.literal(self.db), Literal::Boolean(_))
                )
        })
        .unwrap_or(false)
    }

    pub fn is_all_bigint_like(self) -> bool {
        self.try_all_variants_match(|data| {
            matches!(data, TypeData::BigInt)
                || matches!(
                    data,
                    TypeData::Literal(literal)
                        if matches!(literal.literal(self.db), Literal::BigInt(_))
                )
        })
        .unwrap_or(false)
    }

    /// Returns whether `~~` leaves every possible value unchanged.
    ///
    /// Bigints are unchanged. Number literals must fit in a signed 32-bit integer
    /// and must not be negative zero:
    ///
    /// ```ts
    /// ~~(-1);          // -1: unchanged
    /// ~~(-2147483649); // 2147483647: changed by 32-bit conversion
    /// ~~(-0);          // 0: the sign is lost
    /// ```
    pub fn is_unchanged_by_double_bitwise_not(self) -> bool {
        self.try_all_variants_match(|data| match data {
            TypeData::BigInt => true,
            TypeData::Literal(literal) => match literal.literal(self.db) {
                Literal::BigInt(_) => true,
                Literal::Number(number) => number.to_f64().is_some_and(|number| {
                    number.fract() == 0.0
                        && (f64::from(i32::MIN)..=f64::from(i32::MAX)).contains(&number)
                        && (number != 0.0 || !number.is_sign_negative())
                }),
                _ => false,
            },
            _ => false,
        })
        .unwrap_or(false)
    }

    pub fn is_all_string_array_or_tuple(self) -> bool {
        self.try_all_variants_match(|data| {
            matches!(data, TypeData::String | TypeData::Tuple(_))
                || matches!(
                    data,
                    TypeData::Literal(literal)
                        if matches!(literal.literal(self.db), Literal::String(_))
                )
                || matches!(
                    data,
                    TypeData::InstanceOf(instance)
                        if instance.ty(self.db).is_array_class(self.db)
                )
        })
        .unwrap_or(false)
    }

    pub fn is_all_array_or_tuple(self) -> bool {
        self.try_all_variants_match(|data| {
            matches!(data, TypeData::Tuple(_))
                || matches!(
                    data,
                    TypeData::InstanceOf(instance)
                        if instance.ty(self.db).is_array_class(self.db)
                )
        })
        .unwrap_or(false)
    }

    pub fn is_regexp_literal_without_global_flag(self) -> bool {
        matches!(
        self.data,
        TypeData::Literal(literal)
            if matches!(literal.literal(self.db), Literal::RegExp(regexp) if !regexp.flags.contains('g'))
        )
    }

    pub fn regexp_literal(self) -> Option<(Text, Text)> {
        let TypeData::Literal(literal) = self.data else {
            return None;
        };
        let Literal::RegExp(regexp) = literal.literal(self.db) else {
            return None;
        };
        Some((regexp.pattern.clone(), regexp.flags.clone()))
    }

    pub fn is_array(self) -> bool {
        matches!(self.data, TypeData::InstanceOf(instance) if instance.ty(self.db).is_array_class(self.db))
    }

    /// Returns `Some(true)` for arrays whose element type resolves to a
    /// `Promise` or `PromiseLike` instance, and `Some(false)` for conclusive
    /// non-matches.
    ///
    /// Returns `None` when the element type is absent, unresolved, recursive,
    /// or exceeds the promise traversal limit.
    pub fn is_array_of_promise(self) -> Option<bool> {
        let TypeData::InstanceOf(instance) = self.data else {
            return if self.data.is_indeterminate() {
                None
            } else {
                Some(false)
            };
        };

        if !instance.ty(self.db).is_array_class(self.db) {
            return Some(false);
        }
        instance
            .type_parameters(self.db)
            .first()
            .and_then(|ty| InferredType::new(self.db, *ty).is_promise_instance())
    }

    /// Returns whether this type is an array of Promises while resolving only
    /// its outer wrappers and element type.
    pub fn is_array_of_promise_with(
        self,
        mut resolve: impl FnMut(TypeData<'db>) -> TypeData<'db>,
    ) -> Option<bool> {
        let mut data = self.data;
        let mut seen = FxHashSet::default();

        for _ in 0..MAX_PROMISE_TYPE_STEPS {
            data = resolve(data).expand_structural_global(self.db);
            if !seen.insert(data) {
                return None;
            }

            data = match data {
                TypeData::InstanceOf(instance) => {
                    if !instance.ty(self.db).is_array_class(self.db) {
                        return Some(false);
                    }
                    let element = instance.type_parameters(self.db).first()?;
                    return InferredType::new(self.db, *element)
                        .is_promise_instance_with(&mut resolve);
                }
                TypeData::MergedReference(reference) => {
                    let mut targets = reference.targets(self.db);
                    let Some(first) = targets.next() else {
                        return Some(false);
                    };
                    if targets.all(|target| target == first) {
                        first
                    } else {
                        return Some(false);
                    }
                }
                TypeData::TypeofType(typeof_type) => typeof_type.ty(self.db),
                TypeData::TypeofValue(typeof_value) => typeof_value.ty(self.db),
                TypeData::Unknown
                | TypeData::Local(_)
                | TypeData::IndexedAccess(_)
                | TypeData::MappedType(_)
                | TypeData::Extends(_)
                | TypeData::TypeofExpression(_)
                | TypeData::AnyKeyword
                | TypeData::UnknownKeyword => return None,
                _ => return Some(false),
            };
        }

        None
    }

    pub fn is_disposable(self) -> bool {
        self.has_computed_member("Symbol.dispose")
    }

    pub fn is_async_disposable(self) -> bool {
        self.has_computed_member("Symbol.asyncDispose")
    }

    /// Returns `Some(true)` when this type resolves through an instance to
    /// `Promise` or `PromiseLike`, and `Some(false)` for conclusive non-matches.
    ///
    /// Returns `None` when traversal encounters an unresolved or recursive type,
    /// or exceeds the promise traversal limit.
    pub fn is_promise_instance(self) -> Option<bool> {
        self.is_promise_instance_with(|data| data)
    }

    /// Returns whether this type resolves through an instance to `Promise` or
    /// `PromiseLike`, resolving each type only when traversal reaches it.
    ///
    /// `resolve` receives every type before it is inspected. `Some(true)` means
    /// at least one traversed branch is Promise-like. `Some(false)` means every
    /// branch was conclusively rejected. `None` means an unresolved type,
    /// recursive path, callable ambiguity, or traversal limit prevented a
    /// conclusive negative result.
    ///
    /// Traversal follows class and interface bases, generic constraints,
    /// instances, unions, intersections, merged references, type operators,
    /// and `typeof` wrappers. It does not resolve unrelated members or generic
    /// arguments.
    pub fn is_promise_instance_with(
        self,
        mut resolve: impl FnMut(TypeData<'db>) -> TypeData<'db>,
    ) -> Option<bool> {
        let mut completed = FxHashSet::default();
        let mut pending = VecDeque::from([(self.data, Vec::new(), false, false)]);
        let mut processed = 0;
        let mut indeterminate = false;

        while let Some((data, path, is_instance_target, is_promise_like_target)) =
            pending.pop_front()
        {
            let data = resolve(data).expand_global_local(self.db);
            if path.contains(&data) {
                indeterminate = true;
                continue;
            }
            if !completed.insert((data, is_instance_target, is_promise_like_target)) {
                continue;
            }
            if processed == MAX_PROMISE_TYPE_STEPS {
                indeterminate = true;
                continue;
            }
            processed += 1;

            if is_instance_target
                && (data.is_promise_class(self.db) || data.is_promise_like_interface())
            {
                return Some(true);
            }
            let is_named_promise_like = is_instance_target
                && match data {
                    TypeData::Class(class) => class
                        .name(self.db)
                        .as_ref()
                        .is_some_and(|name| name.text() == "PromiseLike"),
                    TypeData::Interface(interface) => {
                        interface.name(self.db).text() == "PromiseLike"
                    }
                    _ => false,
                };
            let is_promise_like_target = is_promise_like_target || is_named_promise_like;
            if is_promise_like_target {
                let members = match data {
                    TypeData::Class(class) => Some(class.members(self.db)),
                    TypeData::Interface(interface) => Some(interface.members(self.db)),
                    TypeData::Object(object) => Some(object.members(self.db)),
                    _ => None,
                };
                if let Some(members) = members {
                    for member in members
                        .iter()
                        .filter(|member| !member.kind.is_static() && member.kind.has_name("then"))
                    {
                        let member_ty = resolve(member.ty);
                        match InferredType::new(self.db, member_ty).is_callable() {
                            Some(true) => return Some(true),
                            Some(false) => {}
                            None => indeterminate = true,
                        }
                    }
                }
            }
            if data.is_indeterminate() {
                indeterminate = true;
                continue;
            }

            let mut child_path = path;
            child_path.push(data);
            let remaining_steps = MAX_PROMISE_TYPE_STEPS - processed;
            let available_frontier = remaining_steps.saturating_sub(pending.len());
            match data {
                TypeData::Class(class) => {
                    if let Some(base) = class.extends(self.db) {
                        if available_frontier == 0 {
                            return None;
                        }
                        pending.push_back((
                            base,
                            child_path,
                            is_instance_target,
                            is_promise_like_target,
                        ));
                    }
                }
                TypeData::Generic(generic) => {
                    if let Some(constraint) = generic.constraint(self.db) {
                        if available_frontier == 0 {
                            return None;
                        }
                        pending.push_back((
                            constraint,
                            child_path,
                            is_instance_target,
                            is_promise_like_target,
                        ));
                    } else {
                        indeterminate = true;
                    }
                }
                TypeData::InstanceOf(instance) => {
                    if available_frontier == 0 {
                        return None;
                    }
                    pending.push_back((
                        instance.ty(self.db),
                        child_path,
                        true,
                        is_promise_like_target,
                    ));
                }
                TypeData::Interface(interface) => {
                    if interface.extends(self.db).len() > available_frontier {
                        return None;
                    }
                    pending.extend(interface.extends(self.db).iter().copied().map(|child| {
                        (
                            child,
                            child_path.clone(),
                            is_instance_target,
                            is_promise_like_target,
                        )
                    }));
                }
                TypeData::Intersection(intersection) => {
                    if intersection.types(self.db).len() > available_frontier {
                        return None;
                    }
                    pending.extend(intersection.types(self.db).iter().copied().map(|child| {
                        (
                            child,
                            child_path.clone(),
                            is_instance_target,
                            is_promise_like_target,
                        )
                    }));
                }
                TypeData::MergedReference(reference) => {
                    if reference.targets(self.db).count() > available_frontier {
                        return None;
                    }
                    pending.extend(reference.targets(self.db).map(|child| {
                        (
                            child,
                            child_path.clone(),
                            is_instance_target,
                            is_promise_like_target,
                        )
                    }));
                }
                TypeData::TypeOperator(operator) => {
                    if available_frontier == 0 {
                        return None;
                    }
                    pending.push_back((
                        operator.ty(self.db),
                        child_path,
                        is_instance_target,
                        is_promise_like_target,
                    ));
                }
                TypeData::TypeofType(typeof_type) => {
                    if available_frontier == 0 {
                        return None;
                    }
                    pending.push_back((
                        typeof_type.ty(self.db),
                        child_path,
                        is_instance_target,
                        is_promise_like_target,
                    ));
                }
                TypeData::TypeofValue(typeof_value) => {
                    if available_frontier == 0 {
                        return None;
                    }
                    pending.push_back((
                        typeof_value.ty(self.db),
                        child_path,
                        is_instance_target,
                        is_promise_like_target,
                    ));
                }
                TypeData::Union(union) => {
                    if union.types(self.db).len() > available_frontier {
                        return None;
                    }
                    pending.extend(union.types(self.db).iter().copied().map(|child| {
                        (
                            child,
                            child_path.clone(),
                            is_instance_target,
                            is_promise_like_target,
                        )
                    }));
                }
                TypeData::Global
                | TypeData::GlobalType(_)
                | TypeData::GlobalLocal(_)
                | TypeData::BigInt
                | TypeData::Boolean
                | TypeData::Null
                | TypeData::Number
                | TypeData::String
                | TypeData::Symbol
                | TypeData::Undefined
                | TypeData::Conditional
                | TypeData::Constructor(_)
                | TypeData::Function(_)
                | TypeData::Module(_)
                | TypeData::Namespace(_)
                | TypeData::Object(_)
                | TypeData::Tuple(_)
                | TypeData::Literal(_)
                | TypeData::NeverKeyword
                | TypeData::ObjectKeyword
                | TypeData::ThisKeyword
                | TypeData::VoidKeyword => {}
                TypeData::Unknown
                | TypeData::Local(_)
                | TypeData::TypeofExpression(_)
                | TypeData::AnyKeyword
                | TypeData::UnknownKeyword => {
                    indeterminate = true;
                }
                TypeData::IndexedAccess(_) | TypeData::MappedType(_) | TypeData::Extends(_) => {
                    indeterminate = true
                }
            }
        }

        if indeterminate { None } else { Some(false) }
    }

    pub fn is_function(self) -> bool {
        self.data.callable_function(self.db).is_some()
    }

    /// Returns `Some(true)` when this type or any of its variants is callable,
    /// and `Some(false)` for conclusive non-callable types.
    ///
    /// Returns `None` when traversal encounters an unresolved or recursive type,
    /// or exceeds the type-variant traversal limit.
    pub fn is_callable(self) -> Option<bool> {
        let mut visitor = CallableVisitor {
            db: self.db,
            indeterminate: false,
        };
        match visitor.visit(self.data, MAX_TYPE_VARIANT_STEPS) {
            TraversalOutcome::Break(is_callable) => Some(is_callable),
            TraversalOutcome::Complete { encountered_cycle }
                if !encountered_cycle && !visitor.indeterminate =>
            {
                Some(false)
            }
            TraversalOutcome::Complete { .. } | TraversalOutcome::LimitExceeded => None,
        }
    }

    /// Returns whether a traversed type declares multiple members with `name`.
    /// Returns `None` when unresolved types, cycles, or the traversal limit
    /// prevent ruling out an overload set.
    pub fn has_overloaded_member(self, name: &str) -> Option<bool> {
        let mut pending = vec![self.data];
        let mut seen = FxHashSet::default();
        for _ in 0..MAX_TYPE_VARIANT_STEPS {
            let Some(data) = pending.pop() else {
                return Some(false);
            };
            let data = data.expand_canonical_global(self.db);
            if !seen.insert(data) || data.is_indeterminate() {
                return None;
            }
            let members = match data {
                TypeData::Class(class) => {
                    pending.extend(class.extends(self.db));
                    Some(class.members(self.db))
                }
                TypeData::Interface(interface) => {
                    pending.extend(interface.extends(self.db).iter().copied());
                    Some(interface.members(self.db))
                }
                TypeData::Object(object) => {
                    pending.extend(object.prototype(self.db));
                    Some(object.members(self.db))
                }
                TypeData::Literal(literal) => match literal.literal(self.db) {
                    Literal::Object(members) => Some(members),
                    _ => None,
                },
                TypeData::InstanceOf(instance) => {
                    pending.push(instance.ty(self.db));
                    None
                }
                TypeData::Union(union) => {
                    pending.extend(union.types(self.db).iter().copied());
                    None
                }
                TypeData::Intersection(intersection) => {
                    pending.extend(intersection.types(self.db).iter().copied());
                    None
                }
                TypeData::MergedReference(reference) => {
                    pending.extend(reference.targets(self.db));
                    None
                }
                TypeData::Generic(generic) => {
                    pending.push(generic.constraint(self.db)?);
                    None
                }
                TypeData::TypeOperator(operator) => {
                    pending.push(operator.ty(self.db));
                    None
                }
                TypeData::TypeofType(ty) => {
                    pending.push(ty.ty(self.db));
                    None
                }
                TypeData::TypeofValue(ty) => {
                    pending.push(ty.ty(self.db));
                    None
                }
                _ => None,
            };
            if members.is_some_and(|members| {
                members
                    .iter()
                    .filter(|member| {
                        member.kind.has_name(name)
                            || member.kind.computed_value_type().is_some_and(|ty| {
                                ty.is_string_literal_key(self.db, name)
                                    || ty.is_string_key_type(self.db)
                            })
                    })
                    .take(2)
                    .count()
                    > 1
            }) {
                return Some(true);
            }
        }
        None
    }

    /// Returns whether this callable has a first parameter that accepts a callback.
    ///
    /// Returns `None` for unresolved or ambiguous signatures and rest parameters.
    /// An explicit `this` parameter does not count as a call argument.
    pub fn has_callable_first_parameter(self) -> Option<bool> {
        if !self.is_callable()? {
            return Some(false);
        }
        let callable = self.callable_type_with(|data| data)?;
        let function = callable.callable_function(self.db)?;
        let parameter = function.parameters(self.db).iter().find(|parameter| {
            !matches!(parameter, crate::interned_types::FunctionParameter::Named(parameter) if parameter.name.text() == "this")
        });
        let Some(parameter) = parameter else {
            return Some(false);
        };
        if parameter.is_rest() {
            return None;
        }
        Self::new(self.db, parameter.ty()).is_callable()
    }

    pub fn is_at_least_as_wide_as_object(self) -> bool {
        enum Combination {
            Single,
            All,
            Any,
        }

        enum Frame<'db> {
            Enter {
                data: TypeData<'db>,
                depth: usize,
            },
            Combine {
                data: TypeData<'db>,
                combination: Combination,
                child_count: usize,
            },
        }

        let mut active = FxHashSet::default();
        let mut frames = vec![Frame::Enter {
            data: self.data,
            depth: 0,
        }];
        let mut results = Vec::new();

        while let Some(frame) = frames.pop() {
            match frame {
                Frame::Enter { data, depth } => {
                    if depth >= MAX_TYPE_RELATION_DEPTH || !active.insert(data) {
                        results.push(true);
                        continue;
                    }

                    let children = match data {
                        TypeData::AnyKeyword
                        | TypeData::Unknown
                        | TypeData::UnknownKeyword
                        | TypeData::ObjectKeyword
                        | TypeData::Conditional
                        | TypeData::TypeofExpression(_)
                        | TypeData::TypeofType(_)
                        | TypeData::TypeofValue(_) => None,
                        TypeData::Object(object) => {
                            active.remove(&data);
                            results.push(object.members(self.db).is_empty());
                            continue;
                        }
                        TypeData::Interface(interface) => {
                            active.remove(&data);
                            results.push(interface.members(self.db).is_empty());
                            continue;
                        }
                        TypeData::Class(class) => {
                            active.remove(&data);
                            results.push(
                                class
                                    .members(self.db)
                                    .iter()
                                    .all(|member| member.kind.is_static()),
                            );
                            continue;
                        }
                        TypeData::Generic(generic) => {
                            let Some(constraint) = generic.constraint(self.db) else {
                                active.remove(&data);
                                results.push(true);
                                continue;
                            };
                            Some((Combination::Single, vec![constraint]))
                        }
                        TypeData::InstanceOf(instance) => {
                            Some((Combination::Single, vec![instance.ty(self.db)]))
                        }
                        TypeData::Intersection(intersection) => {
                            if intersection
                                .types(self.db)
                                .iter()
                                .any(|ty| matches!(ty, TypeData::AnyKeyword))
                            {
                                active.remove(&data);
                                results.push(true);
                                continue;
                            }
                            Some((Combination::All, intersection.types(self.db).to_vec()))
                        }
                        TypeData::Union(union) => {
                            Some((Combination::Any, union.types(self.db).to_vec()))
                        }
                        TypeData::MergedReference(reference) => {
                            Some((Combination::Any, reference.targets(self.db).collect()))
                        }
                        _ => {
                            active.remove(&data);
                            results.push(false);
                            continue;
                        }
                    };

                    let Some((combination, children)) = children else {
                        active.remove(&data);
                        results.push(true);
                        continue;
                    };
                    frames.push(Frame::Combine {
                        data,
                        combination,
                        child_count: children.len(),
                    });
                    frames.extend(children.into_iter().rev().map(|data| Frame::Enter {
                        data,
                        depth: depth + 1,
                    }));
                }
                Frame::Combine {
                    data,
                    combination,
                    child_count,
                } => {
                    let first_child = results.len() - child_count;
                    let result = match combination {
                        Combination::Single => {
                            results[first_child..].first().copied().unwrap_or(true)
                        }
                        Combination::All => results[first_child..].iter().all(|result| *result),
                        Combination::Any => results[first_child..].iter().any(|result| *result),
                    };
                    results.truncate(first_child);
                    results.push(result);
                    active.remove(&data);
                }
            }
        }

        results.pop().unwrap_or(true)
    }

    pub fn promise_inner_type(self) -> Option<Self> {
        relation_promise_inner(self.db, self.data).map(|data| Self::new(self.db, data))
    }

    pub fn is_return_type_relation_escape_hatch(self) -> bool {
        relation_is_escape_hatch(self.data)
    }

    pub fn compare_declared_return_type(self, inferred: &[Self]) -> ReturnTypeRelation<'db> {
        compare_declared_return_type_owned(
            self.db,
            self.data,
            inferred.iter().map(|ty| ty.data).collect(),
        )
    }

    /// Returns `Some(true)` when this callable returns a `Promise` or
    /// `PromiseLike` instance, and `Some(false)` for conclusive non-matches.
    ///
    /// Returns `None` when the callable or its return type is unresolved,
    /// recursive, or exceeds the promise traversal limit.
    pub fn function_returns_promise(self) -> Option<bool> {
        let Some(function) = self.data.callable_function(self.db) else {
            return if self.data.is_indeterminate() {
                None
            } else {
                Some(false)
            };
        };
        let ReturnType::Type(return_ty) = function.return_type(self.db) else {
            return Some(false);
        };
        InferredType::new(self.db, *return_ty).is_promise_instance()
    }

    /// Returns whether this callable returns a Promise while resolving only
    /// its outer callable wrappers and return type.
    ///
    /// An object with call signatures is an overloaded function, which
    /// returns a Promise when every overload does. Overloads that disagree
    /// give `None`, because the answer depends on the selected overload:
    ///
    /// ```ts
    /// declare function resolve(): Promise<void>;
    /// declare function resolve<T>(value: T): Promise<T>;
    /// declare function mixed(): void;
    /// declare function mixed(value: string): Promise<void>;
    /// ```
    ///
    /// Here `resolve` gives `Some(true)` and `mixed` gives `None`.
    pub fn function_returns_promise_with(
        self,
        mut resolve: impl FnMut(TypeData<'db>) -> TypeData<'db>,
    ) -> Option<bool> {
        let mut pending = VecDeque::from([self.data]);
        let mut seen = FxHashSet::default();
        let mut indeterminate = false;

        for _ in 0..MAX_PROMISE_TYPE_STEPS {
            let Some(data) = pending.pop_front() else {
                return if indeterminate { None } else { Some(false) };
            };
            let data = resolve(data).expand_structural_global(self.db);
            if !seen.insert(data) {
                indeterminate = true;
                continue;
            }
            if let Some(function) = data.callable_function(self.db) {
                let ReturnType::Type(return_ty) = function.return_type(self.db) else {
                    continue;
                };
                match InferredType::new(self.db, *return_ty).is_promise_instance_with(&mut resolve)
                {
                    Some(true) => return Some(true),
                    Some(false) => continue,
                    None => {
                        indeterminate = true;
                        continue;
                    }
                }
            }

            match data {
                TypeData::InstanceOf(instance) => pending.push_back(instance.ty(self.db)),
                TypeData::MergedReference(reference) => {
                    pending.extend(reference.targets(self.db));
                }
                TypeData::TypeofType(typeof_type) => pending.push_back(typeof_type.ty(self.db)),
                TypeData::TypeofValue(typeof_value) => pending.push_back(typeof_value.ty(self.db)),
                TypeData::Union(union) => {
                    if union.types(self.db).len() > MAX_PROMISE_TYPE_STEPS - seen.len() {
                        return None;
                    }
                    pending.extend(union.types(self.db).iter().copied());
                }
                TypeData::Object(object) => {
                    let mut overloads = object
                        .members(self.db)
                        .iter()
                        .filter(|member| member.kind.is_call_signature())
                        .map(|member| {
                            let overload = resolve(member.ty).expand_structural_global(self.db);
                            match overload.callable_function(self.db)?.return_type(self.db) {
                                ReturnType::Type(return_ty) => {
                                    InferredType::new(self.db, *return_ty)
                                        .is_promise_instance_with(&mut resolve)
                                }
                                ReturnType::Predicate(_) | ReturnType::Asserts(_) => Some(false),
                            }
                        });
                    let Some(first) = overloads.next() else {
                        continue;
                    };
                    if !overloads.all(|overload| overload == first) {
                        indeterminate = true;
                    } else if first == Some(true) {
                        return Some(true);
                    } else if first.is_none() {
                        indeterminate = true;
                    }
                }
                TypeData::Unknown
                | TypeData::Local(_)
                | TypeData::TypeofExpression(_)
                | TypeData::AnyKeyword
                | TypeData::UnknownKeyword => {
                    indeterminate = true;
                }
                _ => {}
            }
        }

        None
    }

    /// Resolves the outer wrappers of a callable without traversing its
    /// parameters or unrelated members.
    ///
    /// Interfaces and objects must expose exactly one call signature. An
    /// interface without an own call signature may extend exactly one type.
    pub fn callable_type_with(
        self,
        mut resolve: impl FnMut(TypeData<'db>) -> TypeData<'db>,
    ) -> Option<TypeData<'db>> {
        let mut data = self.data;
        let mut seen = FxHashSet::default();

        for _ in 0..MAX_CALLABLE_TYPE_STEPS {
            data = resolve(data).expand_structural_global(self.db);
            if !seen.insert(data) {
                return None;
            }
            if data.callable_function(self.db).is_some() {
                return Some(data);
            }

            data = match data {
                TypeData::InstanceOf(instance) => instance.ty(self.db),
                TypeData::Interface(interface) => {
                    let mut signatures = interface
                        .members(self.db)
                        .iter()
                        .filter(|member| member.kind.is_call_signature());
                    if let Some(signature) = signatures.next() {
                        if signatures.next().is_some() {
                            return None;
                        }
                        signature.ty
                    } else {
                        let extends = interface.extends(self.db);
                        let [extends] = extends.as_ref() else {
                            return None;
                        };
                        *extends
                    }
                }
                TypeData::Literal(literal) => {
                    let Literal::Object(members) = literal.literal(self.db) else {
                        return None;
                    };
                    let mut signatures = members
                        .iter()
                        .filter(|member| member.kind.is_call_signature());
                    let signature = signatures.next()?;
                    if signatures.next().is_some() {
                        return None;
                    }
                    signature.ty
                }
                TypeData::Object(object) => {
                    let mut signatures = object
                        .members(self.db)
                        .iter()
                        .filter(|member| member.kind.is_call_signature());
                    let signature = signatures.next()?;
                    if signatures.next().is_some() {
                        return None;
                    }
                    signature.ty
                }
                TypeData::TypeofType(typeof_type) => typeof_type.ty(self.db),
                TypeData::TypeofValue(typeof_value) => typeof_value.ty(self.db),
                _ => return None,
            };
        }

        None
    }

    /// Returns whether this type has exactly one call signature, and that
    /// signature doesn't declare type parameters.
    pub fn is_non_generic_function(self) -> bool {
        self.callable_type_with(|data| data)
            .and_then(|data| data.callable_function(self.db))
            .is_some_and(|function| function.type_parameters(self.db).is_empty())
    }

    /// Returns whether this callable is a type guard, such as
    /// `(value: unknown) => value is string`.
    pub fn function_returns_type_predicate(self) -> bool {
        let data = self.data.expand_canonical_global(self.db);
        data.callable_function(self.db).is_some_and(|function| {
            matches!(function.return_type(self.db), ReturnType::Predicate(_))
        })
    }

    pub fn function_returns_void(self) -> bool {
        self.function_return_matches(|ty| {
            matches!(ty.expand_canonical_global(self.db), TypeData::VoidKeyword)
        })
    }

    /// Returns `Some(true)` when a union contains a `Promise` or `PromiseLike`
    /// instance, and `Some(false)` for non-unions or conclusive non-matches.
    ///
    /// Returns `None` when union traversal encounters an unresolved or recursive
    /// type, or exceeds the promise traversal limit.
    pub fn has_promise_variant(self) -> Option<bool> {
        match self.data {
            TypeData::Union(_) => self.is_promise_instance(),
            _ => Some(false),
        }
    }

    /// Classifies how many variants of this type are instances of the global
    /// `Promise` class.
    ///
    /// A union contributes each of its members as a variant. Any other type
    /// is its own only variant. Instances of `PromiseLike`, of a class that
    /// extends `Promise`, and intersections that include a Promise don't
    /// count as Promises.
    ///
    /// Returns `None` when no variant is a Promise and at least one variant
    /// could not be resolved.
    pub fn promise_variants(self) -> Option<PromiseVariants> {
        let data = self.data.expand_canonical_global(self.db);
        let variants = match data {
            TypeData::Union(union) => union.types(self.db),
            _ => std::slice::from_ref(&data),
        };
        let mut has_promise = false;
        let mut has_other = false;
        let mut indeterminate = false;
        for variant in variants {
            let variant = variant.expand_canonical_global(self.db);
            if variant.is_promise_instance(self.db) {
                has_promise = true;
            } else if variant.is_indeterminate() {
                indeterminate = true;
            } else {
                has_other = true;
            }
        }
        match (has_promise, has_other || indeterminate) {
            (true, false) if variants.len() == 1 => Some(PromiseVariants::Single),
            (true, false) => Some(PromiseVariants::All),
            (true, true) => Some(PromiseVariants::Some),
            (false, _) if indeterminate => None,
            (false, _) => Some(PromiseVariants::None),
        }
    }

    /// Returns whether the top-level type was successfully inferred.
    ///
    /// Internal `Unknown` variants poison unions in `UnionBuilder`, while the
    /// explicit TypeScript `unknown` keyword remains an inferred type.
    pub const fn is_inferred(self) -> bool {
        !matches!(
            self.data,
            TypeData::Unknown | TypeData::Local(_) | TypeData::TypeofExpression(_)
        )
    }

    pub fn is_always_truthy(self) -> bool {
        self.conditional_type().is_truthy()
    }

    pub fn is_always_falsy(self) -> bool {
        self.conditional_type().is_falsy()
    }

    pub fn is_non_nullish(self) -> bool {
        self.conditional_type().is_non_nullish()
    }

    pub fn is_nullish(self) -> bool {
        self.conditional_type().is_nullish()
    }

    /// Returns `Some(true)` when any variant is `null`, `undefined`, or `void`,
    /// and `Some(false)` when every variant is conclusively non-nullish.
    ///
    /// Returns `None` when no match is found and variant traversal encounters an
    /// unresolved or recursive type, or exceeds the variant traversal limit.
    pub fn has_nullish_variant(self) -> Option<bool> {
        self.try_any_variant_matches(|data| {
            matches!(
                data,
                TypeData::Null | TypeData::Undefined | TypeData::VoidKeyword
            )
        })
        .ok()
    }

    /// Returns whether every variant is nullish or can't hold a falsy value, so
    /// `??` picks the same operand as `||`.
    ///
    /// An object type can hold `0`, `''`, or `false` when the primitive could
    /// be assigned to it, as with `{}`, `Number`, or `{ length: number }`. A
    /// type parameter can hold whatever its constraint allows.
    ///
    /// Returns `None` when variant traversal cannot establish a result because
    /// it encounters an unresolved or recursive type, or exceeds its limit.
    pub fn is_safe_for_nullish_coalescing(self) -> Option<bool> {
        self.try_all_variants_match(|data| {
            if let TypeData::InstanceOf(instance) = data
                && let TypeData::Generic(generic) = instance.ty(self.db)
            {
                // A constraint that is itself a type parameter doesn't match.
                return generic.constraint(self.db).is_some_and(|constraint| {
                    Self::new(self.db, constraint)
                        .try_all_variants_match(|data| self.is_nullish_or_never_falsy(data))
                        == Ok(true)
                });
            }
            self.is_nullish_or_never_falsy(data)
        })
        .ok()
    }

    /// Whether `data` is nullish, or is a type that no falsy value can have.
    ///
    /// `''`, `0`, and `false` can be assigned to any object type whose members
    /// their wrapper types (`String`, `Number`, `Boolean`) provide. The
    /// generated wrapper types lack members added after ES2015, such as
    /// `padStart`, so member names can't rule that out. An object type only
    /// counts when it has a call or construct signature, which no wrapper type
    /// has, or is an instance of a built-in object class such as `Array`.
    fn is_nullish_or_never_falsy(self, data: TypeData<'db>) -> bool {
        match data {
            TypeData::InstanceOf(instance) => {
                let ty = instance.ty(self.db);
                ty.is_builtin_object_class(self.db)
                    || match ty.expand_canonical_global(self.db) {
                        TypeData::Interface(interface) => {
                            has_signature(interface.members(self.db).iter())
                        }
                        TypeData::Object(object) => has_signature(object.members(self.db).iter()),
                        TypeData::Class(_) => false,
                        data => self.is_nullish_or_never_falsy(data),
                    }
            }
            TypeData::Interface(interface) => has_signature(interface.members(self.db).iter()),
            TypeData::Object(object) => has_signature(object.members(self.db).iter()),
            data => matches!(
                data.conditional_type_shallow(self.db),
                Some(ConditionalType::Truthy | ConditionalType::Nullish)
            ),
        }
    }

    /// Returns `Some(true)` when any variant is an ignored primitive, a literal
    /// of one, or a template literal when strings are ignored, and
    /// `Some(false)` when no variant is.
    ///
    /// The primitive members of an intersection are variants, so
    /// `string & { __brand: "id" }` counts as a string.
    ///
    /// Returns `None` when no match is found and variant traversal encounters an
    /// unresolved or recursive type, or exceeds its limit.
    pub fn has_ignored_primitive_variant(self, ignored: IgnoredPrimitiveTypes) -> Option<bool> {
        self.try_any_variant_matches(
            |data| match data.literal_base_type(self.db).unwrap_or(data) {
                TypeData::String => ignored.string,
                TypeData::Number => ignored.number,
                TypeData::Boolean => ignored.boolean,
                TypeData::BigInt => ignored.bigint,
                _ => false,
            },
        )
        .ok()
    }

    /// Returns `Some(true)` when any variant declares an index signature, as in
    /// `{ [key: string]: number }` or `Record<string, number>`, and
    /// `Some(false)` when no variant does.
    ///
    /// Classes, interfaces, and object types are checked together with the
    /// types they extend. Strings return `Some(true)`, because their characters
    /// can be read by index. Other primitive types return `Some(false)`.
    ///
    /// Returns `None` when a variant cannot be resolved, or when traversal
    /// exceeds its limit.
    pub fn has_index_signature(self) -> Option<bool> {
        let has_index_signature = |members: &[TypeMember<'db>]| {
            members
                .iter()
                .any(|member| member.kind.index_signature_type().is_some())
        };
        let mut seen = FxHashSet::default();
        let mut pending = vec![self.data];

        for _ in 0..MAX_TYPE_VARIANT_STEPS {
            let Some(data) = pending.pop() else {
                return Some(false);
            };
            if !seen.insert(data) {
                continue;
            }

            match data.expand_canonical_global(self.db) {
                TypeData::Class(class) => {
                    if has_index_signature(class.members(self.db)) {
                        return Some(true);
                    }
                    pending.extend(class.extends(self.db));
                }
                TypeData::Interface(interface) => {
                    if has_index_signature(interface.members(self.db)) {
                        return Some(true);
                    }
                    pending.extend(interface.extends(self.db).iter().copied());
                }
                TypeData::Literal(literal) => match literal.literal(self.db) {
                    Literal::Object(members) if has_index_signature(members) => return Some(true),
                    Literal::String(_) | Literal::Template(_) => return Some(true),
                    _ => {}
                },
                TypeData::String => return Some(true),
                TypeData::Object(object) => {
                    if has_index_signature(object.members(self.db)) {
                        return Some(true);
                    }
                    pending.extend(object.prototype(self.db));
                }
                TypeData::Generic(generic) => pending.push(generic.constraint(self.db)?),
                TypeData::GlobalLocal(local) => pending.push(local.expand(self.db)),
                TypeData::InstanceOf(instance) => pending.push(instance.ty(self.db)),
                TypeData::Intersection(intersection) => {
                    pending.extend(intersection.types(self.db).iter().copied());
                }
                TypeData::MergedReference(reference) => pending.extend(reference.targets(self.db)),
                TypeData::TypeofType(typeof_type) => pending.push(typeof_type.ty(self.db)),
                TypeData::TypeofValue(typeof_value) => pending.push(typeof_value.ty(self.db)),
                TypeData::Union(union) => {
                    pending.extend(union.types(self.db).iter().copied());
                }
                data if data.is_indeterminate() => return None,
                _ => {}
            }
        }

        None
    }

    /// Returns `Some(true)` when any variant is `null`, and `Some(false)` when
    /// every variant is conclusively non-null.
    ///
    /// Returns `None` when no match is found and variant traversal encounters an
    /// unresolved or recursive type, or exceeds its limit.
    pub fn has_null_variant(self) -> Option<bool> {
        self.try_any_variant_matches(|data| matches!(data, TypeData::Null))
            .ok()
    }

    /// Returns `Some(true)` when any variant is `undefined` or `void`, and
    /// `Some(false)` when every variant conclusively excludes both.
    ///
    /// Returns `None` when no match is found and variant traversal encounters an
    /// unresolved or recursive type, or exceeds its limit.
    pub fn has_undefined_variant(self) -> Option<bool> {
        self.try_any_variant_matches(|data| {
            matches!(data, TypeData::Undefined | TypeData::VoidKeyword)
        })
        .ok()
    }

    /// Returns the type of the property `name`, when this type is an object
    /// type that declares the property once, without `?`.
    ///
    /// Only the object's own properties are checked. Returns `None` for
    /// other types, including unions, intersections, classes, and
    /// interfaces, and for properties that only match an index signature, as
    /// in `{ [key: string]: string }`. Also returns `None` for objects with
    /// members that inference couldn't model, such as `{ a: "", ...other }`,
    /// because those members can replace the property.
    pub fn required_property_type(self, name: &str) -> Option<Self> {
        let members = match self.data {
            TypeData::Object(object) if !object.has_unknown_members(self.db) => {
                object.members(self.db)
            }
            TypeData::Literal(literal) => match literal.literal(self.db) {
                Literal::Object(members) => members,
                _ => return None,
            },
            _ => return None,
        };
        // When several members share the name, as in `{ a: 1, a: undefined }`,
        // the last one wins at runtime and may be a getter, so none is chosen.
        let mut matching = members.iter().filter(|member| member.kind.has_name(name));
        let member = matching.next()?;
        if matching.next().is_some() {
            return None;
        }
        matches!(
            member.kind,
            TypeMemberKind::Named(_) | TypeMemberKind::ConstAssertedNamed(_)
        )
        .then(|| Self::new(self.db, member.ty))
    }

    /// Returns whether this type is a type parameter, such as `T` in
    /// `function f<T>(value: T)`, whether or not it declares a constraint.
    pub fn is_generic(self) -> bool {
        matches!(self.data, TypeData::Generic(_))
    }

    /// Returns the type of the tuple element at `index`, when every value of
    /// this tuple type has an element there.
    ///
    /// Returns `None` when this type isn't a tuple, or when the element at
    /// `index` is missing or optional. Also returns `None` when a rest element
    /// comes at or before `index`, because a rest element can match any number
    /// of values. For example, `[boolean, ...number[], string]` only returns a
    /// type for index `0`.
    ///
    /// Tuples inferred from array literals, as for `names` in
    /// `const names = ["A"]`, also return `None`, because the array can lose
    /// elements after it's created.
    pub fn required_tuple_element_type(self, index: usize) -> Option<Self> {
        let TypeData::Tuple(tuple) = self.data else {
            return None;
        };
        if tuple.is_inferred_array(self.db) {
            return None;
        }
        let elements = tuple.elements(self.db).get(..=index)?;
        let element = elements.last()?;
        (!element.is_optional && elements.iter().all(|element| !element.is_rest))
            .then(|| Self::new(self.db, element.ty))
    }

    /// Returns the type of the parameter at `index`, not counting a `this`
    /// parameter, when every call to this function must pass a value for it.
    ///
    /// Returns `None` when this type isn't a function with exactly one call
    /// signature, or when the parameter is missing, optional, or a rest
    /// parameter.
    pub fn required_callable_parameter_type(self, index: usize) -> Option<Self> {
        let callable = self.callable_type_with(|data| data)?;
        let function = callable.callable_function(self.db)?;
        let parameter = function
            .parameters(self.db)
            .iter()
            .filter(|parameter| !parameter.is_this())
            .nth(index)?;
        (!parameter.is_optional() && !parameter.is_rest())
            .then(|| Self::new(self.db, parameter.ty()))
    }

    pub fn has_invalid_plus_operand_variant(self) -> bool {
        self.try_any_variant_matches(|data| match data {
            TypeData::NeverKeyword | TypeData::Symbol | TypeData::UnknownKeyword => true,
            TypeData::Literal(literal) => {
                matches!(literal.literal(self.db), Literal::Object(_))
            }
            TypeData::Intersection(intersection) => intersection
                .types(self.db)
                .iter()
                .all(|ty| ty.is_object_like(self.db)),
            data => data.is_object_like(self.db),
        })
        .unwrap_or(false)
    }

    pub fn has_number_like_variant(self) -> bool {
        self.try_any_variant_matches(|data| {
            matches!(data, TypeData::Number)
                || matches!(
                    data,
                    TypeData::Literal(literal)
                        if matches!(literal.literal(self.db), Literal::Number(_))
                )
        })
        .unwrap_or(false)
    }

    pub fn has_bigint_like_variant(self) -> bool {
        self.try_any_variant_matches(|data| {
            matches!(data, TypeData::BigInt)
                || matches!(
                    data,
                    TypeData::Literal(literal)
                        if matches!(literal.literal(self.db), Literal::BigInt(_))
                )
        })
        .unwrap_or(false)
    }

    pub fn plus_operand_description(self) -> &'static str {
        self.data.type_description(self.db)
    }

    /// Returns a short category name for this type, such as `string`,
    /// `object`, or `function`, suitable for diagnostics.
    pub fn type_description(self) -> &'static str {
        self.data.type_description(self.db)
    }

    /// Returns the first variant of this type that matches `predicate`.
    ///
    /// Variants are the members of unions, the constraints of generics, and
    /// the targets of instance and `typeof` types, visited recursively.
    /// `predicate` receives an intersection itself, and then each of its
    /// primitive members, so `string & { brand: "id" }` is checked both as a
    /// whole and as `string`. Global types such as `Array` are expanded before
    /// they're passed to `predicate`.
    ///
    /// Returns `Ok(None)` when no variant matches. Without a match, returns an
    /// error when a variant is unresolved, `any`, or `unknown`, when the type
    /// is recursive, or when traversal exceeds its limit.
    pub fn try_find_variant(
        self,
        mut predicate: impl FnMut(Self) -> bool,
    ) -> Result<Option<Self>, TypeTraversalError> {
        let mut found = None;
        let matched = self.try_any_variant_matches(|data| {
            let variant = Self::new(self.db, data.expand_canonical_global(self.db));
            let is_match = predicate(variant);
            if is_match {
                found = Some(variant);
            }
            is_match
        })?;
        Ok(found.filter(|_| matched))
    }

    /// Returns the deduplicated switch-case variants represented by this type.
    ///
    /// Returns [`TypeTraversalError::LimitExceeded`] when traversal exceeds the
    /// type-variant limit. Literals that cannot form supported cases are represented by
    /// [`InferredSwitchCase::UnsupportedLiteral`].
    pub fn try_switch_case_variants(self) -> Result<Vec<InferredSwitchCase>, TypeTraversalError> {
        let mut cases = Vec::new();
        let mut seen = FxHashSet::default();
        let mut pending = vec![self.data];
        let mut remaining_steps = MAX_TYPE_VARIANT_STEPS;

        while let Some(data) = pending.pop() {
            if !seen.insert(data) {
                continue;
            }
            if remaining_steps == 0 {
                return Err(TypeTraversalError::LimitExceeded);
            }
            remaining_steps -= 1;

            match data {
                TypeData::Boolean => cases.push(InferredSwitchCase::Boolean),
                TypeData::Literal(literal) => cases.push(match literal.literal(self.db) {
                    Literal::Boolean(boolean) => {
                        InferredSwitchCase::BooleanLiteral(boolean.as_bool())
                    }
                    Literal::Number(number) => {
                        let value = match number.as_str().strip_prefix('-') {
                            Some(unsigned) => {
                                parse_js_number_with_single_rounding(unsigned).map(|value| -value)
                            }
                            None => parse_js_number_with_single_rounding(number.as_str()),
                        };
                        match value {
                            Some(value) if value.is_finite() => {
                                let value = if value == 0.0 { 0.0 } else { value };
                                InferredSwitchCase::Number(Text::new_owned(
                                    value.to_string().into(),
                                ))
                            }
                            _ => InferredSwitchCase::UnsupportedLiteral,
                        }
                    }
                    Literal::String(string) => {
                        InferredSwitchCase::String(Text::new_owned(string.as_str().into()))
                    }
                    Literal::BigInt(bigint) => {
                        match canonicalize_js_bigint_literal(bigint.text()) {
                            Some(Cow::Borrowed(_)) => InferredSwitchCase::BigInt(bigint.clone()),
                            Some(Cow::Owned(bigint)) => {
                                InferredSwitchCase::BigInt(Text::new_owned(bigint.into()))
                            }
                            None => InferredSwitchCase::UnsupportedLiteral,
                        }
                    }
                    Literal::Object(_) | Literal::RegExp(_) | Literal::Template(_) => {
                        InferredSwitchCase::UnsupportedLiteral
                    }
                }),
                TypeData::Null => cases.push(InferredSwitchCase::Null),
                TypeData::Undefined => cases.push(InferredSwitchCase::Undefined),
                TypeData::Symbol => cases.push(InferredSwitchCase::Symbol),
                TypeData::InstanceOf(instance) => pending.push(instance.ty(self.db)),
                TypeData::Intersection(intersection) => pending.extend(
                    intersection
                        .types(self.db)
                        .iter()
                        .filter(|ty| ty.is_primitive(self.db))
                        .rev()
                        .copied(),
                ),
                TypeData::TypeofType(typeof_type) => pending.push(typeof_type.ty(self.db)),
                TypeData::TypeofValue(typeof_value) => pending.push(typeof_value.ty(self.db)),
                TypeData::Union(union) => {
                    pending.extend(union.types(self.db).iter().rev().copied());
                }
                _ => {}
            }
        }

        let mut unique_cases = FxHashSet::default();
        cases.retain(|case| unique_cases.insert(case.clone()));
        Ok(cases)
    }

    pub fn stringification_usefulness(
        self,
        mode: StringificationMode,
        ignored_type_names: &[&str],
    ) -> StringificationUsefulness {
        StringificationAnalyzer::new(self.db, ignored_type_names).analyze(self.data, mode)
    }

    pub fn could_equal_string_literal(self, value: &str) -> bool {
        self.could_equal_literal(|data| match data {
            TypeData::String => Some(true),
            TypeData::Literal(literal) => Some(matches!(
                literal.literal(self.db),
                Literal::String(string) if string.as_str() == value
            )),
            _ => Some(false),
        })
    }

    pub fn could_equal_number_literal(self, value: f64) -> bool {
        self.could_equal_literal(|data| match data {
            TypeData::Number => Some(true),
            TypeData::Literal(literal) => Some(matches!(
                literal.literal(self.db),
                Literal::Number(number) if number.to_f64() == Some(value)
            )),
            _ => Some(false),
        })
    }

    pub fn could_equal_boolean_literal(self, value: bool) -> bool {
        self.could_equal_literal(|data| match data {
            TypeData::Boolean => Some(true),
            TypeData::Literal(literal) => Some(matches!(
                literal.literal(self.db),
                Literal::Boolean(boolean) if boolean.as_bool() == value
            )),
            _ => Some(false),
        })
    }

    pub fn could_equal_null(self) -> bool {
        self.could_equal_literal(|data| {
            Some(matches!(
                data,
                TypeData::Null | TypeData::Undefined | TypeData::VoidKeyword
            ))
        })
    }

    pub const fn is_null(self) -> bool {
        matches!(self.data, TypeData::Null)
    }

    pub const fn is_undefined(self) -> bool {
        matches!(self.data, TypeData::Undefined)
    }

    pub const fn is_never(self) -> bool {
        matches!(self.data, TypeData::NeverKeyword)
    }

    fn try_all_variants_match(
        self,
        predicate: impl FnMut(TypeData<'db>) -> bool,
    ) -> Result<bool, TypeTraversalError> {
        let mut visitor = AllVariantsVisitor {
            db: self.db,
            predicate,
            saw_variant: false,
            indeterminate: false,
        };
        match visitor.visit(self.data, MAX_TYPE_VARIANT_STEPS) {
            TraversalOutcome::Break(result) => Ok(result),
            TraversalOutcome::Complete { encountered_cycle }
                if !encountered_cycle && !visitor.indeterminate =>
            {
                Ok(visitor.saw_variant)
            }
            TraversalOutcome::Complete {
                encountered_cycle: true,
            } => Err(TypeTraversalError::RecursiveType),
            TraversalOutcome::Complete { .. } => Err(TypeTraversalError::UnresolvedType),
            TraversalOutcome::LimitExceeded => Err(TypeTraversalError::LimitExceeded),
        }
    }

    fn conditional_type(self) -> ConditionalType {
        let mut conditional = ConditionalType::Unknown;
        let mut seen = FxHashSet::default();
        let mut pending = vec![self.data];

        for _ in 0..MAX_TYPE_VARIANT_STEPS {
            let Some(data) = pending.pop() else {
                return conditional;
            };
            if !seen.insert(data) {
                continue;
            }

            if let Some(next) = data.value_conditional_type_shallow(self.db) {
                conditional = if conditional == ConditionalType::Unknown {
                    next
                } else {
                    conditional.merged_with(next)
                };
            } else {
                match data {
                    TypeData::Generic(generic) => {
                        let Some(constraint) = generic.constraint(self.db) else {
                            return ConditionalType::Unknown;
                        };
                        pending.push(constraint);
                    }
                    TypeData::GlobalType(id) => pending.push(crate::global_types(self.db).get(id)),
                    TypeData::GlobalLocal(local) => pending.push(local.expand(self.db)),
                    TypeData::InstanceOf(instance) => pending.push(instance.ty(self.db)),
                    TypeData::Intersection(intersection) => {
                        pending.extend(intersection.types(self.db).iter().copied());
                    }
                    TypeData::IndexedAccess(access) => {
                        let Some(types) = access.keyof_property_types(self.db) else {
                            return ConditionalType::Unknown;
                        };
                        pending.extend(types);
                    }
                    // Either branch of an unevaluated conditional may apply.
                    TypeData::Extends(extends) => {
                        pending.extend([extends.true_type(self.db), extends.false_type(self.db)])
                    }
                    TypeData::MergedReference(reference) => pending.extend(
                        [
                            reference.ty(self.db),
                            reference.value_ty(self.db),
                            reference.namespace_ty(self.db),
                        ]
                        .into_iter()
                        .flatten(),
                    ),
                    TypeData::TypeofType(typeof_type) => pending.push(typeof_type.ty(self.db)),
                    TypeData::TypeofValue(typeof_value) => pending.push(typeof_value.ty(self.db)),
                    TypeData::Union(union) => {
                        pending.extend(union.types(self.db).iter().copied());
                    }
                    _ => return ConditionalType::Unknown,
                }
            }

            if conditional != ConditionalType::Unknown && !conditional.is_mergeable() {
                return conditional;
            }
        }

        ConditionalType::Unknown
    }

    fn could_equal_literal(self, mut predicate: impl FnMut(TypeData<'db>) -> Option<bool>) -> bool {
        let mut seen = FxHashSet::default();
        let mut pending = vec![self.data];

        for _ in 0..MAX_TYPE_VARIANT_STEPS {
            let Some(data) = pending.pop() else {
                return false;
            };
            if !seen.insert(data) {
                continue;
            }

            match data {
                TypeData::Unknown
                | TypeData::AnyKeyword
                | TypeData::UnknownKeyword
                | TypeData::Local(_)
                | TypeData::TypeofExpression(_) => return true,
                TypeData::Generic(generic) => {
                    let Some(constraint) = generic.constraint(self.db) else {
                        return true;
                    };
                    pending.push(constraint);
                }
                TypeData::InstanceOf(instance) => pending.push(instance.ty(self.db)),
                TypeData::TypeofType(typeof_type) => pending.push(typeof_type.ty(self.db)),
                TypeData::TypeofValue(typeof_value) => pending.push(typeof_value.ty(self.db)),
                TypeData::Union(union) => {
                    pending.extend(union.types(self.db).iter().copied());
                }
                data => match predicate(data) {
                    Some(true) => return true,
                    Some(false) => {}
                    None => return true,
                },
            }
        }

        true
    }

    fn try_any_variant_matches(
        self,
        predicate: impl FnMut(TypeData<'db>) -> bool,
    ) -> Result<bool, TypeTraversalError> {
        let mut visitor = AnyVariantVisitor {
            db: self.db,
            predicate,
            indeterminate: false,
        };
        match visitor.visit(self.data, MAX_TYPE_VARIANT_STEPS) {
            TraversalOutcome::Break(result) => Ok(result),
            TraversalOutcome::Complete { encountered_cycle }
                if !encountered_cycle && !visitor.indeterminate =>
            {
                Ok(false)
            }
            TraversalOutcome::Complete {
                encountered_cycle: true,
            } => Err(TypeTraversalError::RecursiveType),
            TraversalOutcome::Complete { .. } => Err(TypeTraversalError::UnresolvedType),
            TraversalOutcome::LimitExceeded => Err(TypeTraversalError::LimitExceeded),
        }
    }

    fn function_return_matches(self, predicate: impl Fn(TypeData<'db>) -> bool) -> bool {
        let data = self.data.expand_canonical_global(self.db);
        let Some(function) = data.callable_function(self.db) else {
            return false;
        };
        let ReturnType::Type(return_ty) = function.return_type(self.db) else {
            return false;
        };
        predicate(return_ty.expand_canonical_global(self.db))
    }

    fn has_computed_member(self, name: &str) -> bool {
        let mut seen = FxHashSet::default();
        let mut pending = vec![self.data];

        for _ in 0..MAX_TYPE_VARIANT_STEPS {
            let Some(data) = pending.pop() else {
                return false;
            };
            if !seen.insert(data) {
                continue;
            }

            match data {
                TypeData::Class(class) => {
                    if class.members(self.db).iter().any(|member| {
                        !member.kind.is_static() && member.kind.computed_name() == Some(name)
                    }) {
                        return true;
                    }
                    pending.extend(class.extends(self.db));
                    pending.extend(class.implements(self.db).iter().copied());
                }
                TypeData::Interface(interface) => {
                    if interface
                        .members(self.db)
                        .iter()
                        .any(|member| member.kind.computed_name() == Some(name))
                    {
                        return true;
                    }
                    pending.extend(interface.extends(self.db).iter().copied());
                }
                TypeData::Literal(literal) => {
                    if let Literal::Object(members) = literal.literal(self.db)
                        && members
                            .iter()
                            .any(|member| member.kind.computed_name() == Some(name))
                    {
                        return true;
                    }
                }
                TypeData::Object(object) => {
                    if object
                        .members(self.db)
                        .iter()
                        .any(|member| member.kind.computed_name() == Some(name))
                    {
                        return true;
                    }
                    pending.extend(object.prototype(self.db));
                }
                TypeData::Generic(generic) => pending.extend(generic.constraint(self.db)),
                TypeData::InstanceOf(instance) => pending.push(instance.ty(self.db)),
                TypeData::Intersection(intersection) => {
                    pending.extend(intersection.types(self.db).iter().copied());
                }
                TypeData::MergedReference(reference) => pending.extend(reference.targets(self.db)),
                TypeData::TypeofType(typeof_type) => pending.push(typeof_type.ty(self.db)),
                TypeData::TypeofValue(typeof_value) => pending.push(typeof_value.ty(self.db)),
                TypeData::Union(union) => {
                    pending.extend(union.types(self.db).iter().copied());
                }
                _ => {}
            }
        }

        false
    }
}

/// Checks whether a type or any of its nested types is callable.
///
/// `indeterminate` records whether the visitor encountered a type it could not
/// resolve. In that case, not finding a callable type cannot be reported as
/// `false`. The visitor stops as soon as it finds a callable type.
struct CallableVisitor<'db> {
    db: &'db dyn TypeDb,
    indeterminate: bool,
}

impl<'db> DepthFirstVisitor<TypeData<'db>> for CallableVisitor<'db> {
    type Break = bool;

    fn enter(
        &mut self,
        data: TypeData<'db>,
        context: &mut VisitContext<'_, TypeData<'db>>,
    ) -> ControlFlow<Self::Break> {
        if let TypeData::GlobalLocal(local) = data {
            context.push(local.expand(self.db));
            return ControlFlow::Continue(());
        }
        let has_call_signature = match data {
            TypeData::Interface(interface) => interface
                .members(self.db)
                .iter()
                .any(|member| member.kind.is_call_signature()),
            TypeData::Object(object) => object
                .members(self.db)
                .iter()
                .any(|member| member.kind.is_call_signature()),
            _ => false,
        };
        if data.callable_function(self.db).is_some() || has_call_signature {
            return ControlFlow::Break(true);
        }

        match data {
            TypeData::Unknown
            | TypeData::Local(_)
            | TypeData::IndexedAccess(_)
            | TypeData::MappedType(_)
            | TypeData::Extends(_)
            | TypeData::TypeofExpression(_)
            | TypeData::AnyKeyword
            | TypeData::UnknownKeyword => self.indeterminate = true,
            TypeData::Generic(generic) => {
                if let Some(constraint) = generic.constraint(self.db) {
                    context.push(constraint);
                } else {
                    self.indeterminate = true;
                }
            }
            TypeData::InstanceOf(instance) => context.push(instance.ty(self.db)),
            TypeData::Interface(interface) => {
                context.extend(interface.extends(self.db).iter().copied());
            }
            TypeData::Intersection(intersection) => {
                context.extend(intersection.types(self.db).iter().copied());
            }
            TypeData::MergedReference(reference) => {
                context.extend(reference.targets(self.db));
            }
            TypeData::Object(object) => context.extend(object.prototype(self.db)),
            TypeData::TypeOperator(operator) => context.push(operator.ty(self.db)),
            TypeData::TypeofType(typeof_type) => context.push(typeof_type.ty(self.db)),
            TypeData::TypeofValue(typeof_value) => context.push(typeof_value.ty(self.db)),
            TypeData::Union(union) => context.extend(union.types(self.db).iter().copied()),
            _ => {}
        }

        ControlFlow::Continue(())
    }
}

/// Checks whether every nested type satisfies a predicate.
///
/// `saw_variant` records whether the visitor found a type it could check.
/// `indeterminate` records whether it encountered a type it could not resolve.
/// The visitor stops as soon as a type does not satisfy the predicate.
struct AllVariantsVisitor<'db, P> {
    db: &'db dyn TypeDb,
    predicate: P,
    saw_variant: bool,
    indeterminate: bool,
}

impl<'db, P> DepthFirstVisitor<TypeData<'db>> for AllVariantsVisitor<'db, P>
where
    P: FnMut(TypeData<'db>) -> bool,
{
    type Break = bool;

    fn enter(
        &mut self,
        data: TypeData<'db>,
        context: &mut VisitContext<'_, TypeData<'db>>,
    ) -> ControlFlow<Self::Break> {
        if let TypeData::GlobalLocal(local) = data {
            context.push(local.expand(self.db));
            return ControlFlow::Continue(());
        }
        match data {
            TypeData::Union(union) => {
                if union.types(self.db).is_empty() {
                    return ControlFlow::Break(false);
                }
                context.extend(union.types(self.db).iter().copied());
            }
            TypeData::Intersection(intersection) => {
                let primitive_types = intersection
                    .types(self.db)
                    .iter()
                    .copied()
                    .filter(|ty| ty.is_primitive(self.db))
                    .collect::<Vec<_>>();
                if primitive_types.is_empty() {
                    if (self.predicate)(data) {
                        self.saw_variant = true;
                    } else {
                        return ControlFlow::Break(false);
                    }
                } else {
                    context.extend(primitive_types);
                }
            }
            TypeData::Generic(generic) => {
                let Some(constraint) = generic.constraint(self.db) else {
                    self.indeterminate = true;
                    return ControlFlow::Continue(());
                };
                context.push(constraint);
            }
            data if data.is_indeterminate() => self.indeterminate = true,
            _ if (self.predicate)(data) => self.saw_variant = true,
            _ => return ControlFlow::Break(false),
        }

        ControlFlow::Continue(())
    }
}

/// Checks whether any nested type satisfies a predicate.
///
/// `indeterminate` records whether the visitor encountered a type it could not
/// resolve. In that case, not finding a match cannot be reported as `false`.
/// The visitor stops as soon as a type satisfies the predicate.
struct AnyVariantVisitor<'db, P> {
    db: &'db dyn TypeDb,
    predicate: P,
    indeterminate: bool,
}

impl<'db, P> DepthFirstVisitor<TypeData<'db>> for AnyVariantVisitor<'db, P>
where
    P: FnMut(TypeData<'db>) -> bool,
{
    type Break = bool;

    fn enter(
        &mut self,
        data: TypeData<'db>,
        context: &mut VisitContext<'_, TypeData<'db>>,
    ) -> ControlFlow<Self::Break> {
        if let TypeData::GlobalLocal(local) = data {
            context.push(local.expand(self.db));
            return ControlFlow::Continue(());
        }
        match data {
            TypeData::Intersection(intersection) => {
                if (self.predicate)(data) {
                    return ControlFlow::Break(true);
                }
                context.extend(
                    intersection
                        .types(self.db)
                        .iter()
                        .copied()
                        .filter(|ty| ty.is_primitive(self.db)),
                );
            }
            TypeData::Generic(generic) => {
                if let Some(constraint) = generic.constraint(self.db) {
                    context.push(constraint);
                } else {
                    self.indeterminate = true;
                }
            }
            TypeData::InstanceOf(instance) => context.push(instance.ty(self.db)),
            TypeData::TypeofType(typeof_type) => context.push(typeof_type.ty(self.db)),
            TypeData::TypeofValue(typeof_value) => context.push(typeof_value.ty(self.db)),
            TypeData::Union(union) => context.extend(union.types(self.db).iter().copied()),
            data if data.is_indeterminate() => self.indeterminate = true,
            data if (self.predicate)(data) => return ControlFlow::Break(true),
            _ => {}
        }

        ControlFlow::Continue(())
    }
}

/// Whether `members` include a call or construct signature.
fn has_signature<'a, 'db: 'a>(mut members: impl Iterator<Item = &'a TypeMember<'db>>) -> bool {
    members.any(|member| member.kind.is_call_signature() || member.kind.is_constructor())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ObjectKind;
    use crate::globals::{
        BOOLEAN_ID_GLOBAL_TYPE_ID, NUMBER_ID_GLOBAL_TYPE_ID, OBJECT_ID_GLOBAL_TYPE_ID,
        STRING_ID_GLOBAL_TYPE_ID,
    };
    use crate::interned_types::{
        FunctionParameter, InternedClass, InternedConstructor, InternedFunction,
        InternedGenericTypeParameter, InternedInterface, InternedIntersection, InternedLiteral,
        InternedObject, InternedTuple, InternedTypeofType, InternedUnion, NamedFunctionParameter,
        TupleElementType, TypeMember, TypeMemberKind,
    };
    use crate::literal::{BooleanLiteral, NumberLiteral, StringLiteral};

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

    fn bigint<'db>(db: &'db TestDb, text: &'static str) -> InferredType<'db> {
        InferredType::new(
            db,
            TypeData::Literal(InternedLiteral::new(
                db,
                Literal::BigInt(Text::new_static(text)),
            )),
        )
    }

    #[test]
    fn bigint_semantics_use_canonical_values() {
        let db = TestDb::default();

        for text in ["0n", "-0n", "0b0n", "0o0n", "0x0n"] {
            let bigint = bigint(&db, text);
            assert!(bigint.is_bigint_literal(0), "{text}");
            assert!(bigint.is_always_falsy(), "{text}");
            assert_eq!(
                bigint.try_switch_case_variants(),
                Ok(vec![InferredSwitchCase::BigInt(Text::new_static("0n"))]),
                "{text}"
            );
        }

        let hexadecimal = bigint(&db, "0x10n");
        assert!(hexadecimal.is_bigint_literal(16));
        assert!(hexadecimal.is_always_truthy());
        assert_eq!(
            hexadecimal.try_switch_case_variants(),
            Ok(vec![InferredSwitchCase::BigInt(Text::new_static("16n"))])
        );
    }

    #[test]
    fn numeric_switch_cases_use_values_instead_of_spellings() {
        let db = TestDb::default();
        for (source, expected) in [
            ("0x1", "1"),
            ("0b1", "1"),
            ("1.0", "1"),
            ("1_000", "1000"),
            ("0.1", "0.1"),
            (".5", "0.5"),
            ("-0", "0"),
            ("-0x2", "-2"),
        ] {
            let ty = InferredType::new(
                &db,
                TypeData::Literal(InternedLiteral::new(
                    &db,
                    Literal::Number(NumberLiteral::new(Text::new_static(source))),
                )),
            );
            assert_eq!(
                ty.try_switch_case_variants(),
                Ok(vec![InferredSwitchCase::Number(Text::new_static(expected))]),
                "{source}"
            );
        }
    }

    #[test]
    fn canonical_array_is_truthy_and_non_nullish() {
        let db = TestDb::default();
        let array = InferredType::new(
            &db,
            TypeData::array_instance(&db, Box::new([TypeData::String])),
        );

        assert!(array.is_always_truthy());
        assert!(array.is_non_nullish());
    }

    #[test]
    fn structural_shapes_are_non_nullish_but_not_always_truthy() {
        let db = TestDb::default();
        let empty = TypeData::Object(InternedObject::new(
            &db,
            None,
            Box::default(),
            false,
            ObjectKind::Shape,
        ));
        let length = TypeData::Object(InternedObject::new(
            &db,
            None,
            Vec::from([TypeMember {
                kind: TypeMemberKind::Named(Text::new_static("length")),
                ty: TypeData::Number,
            }])
            .into_boxed_slice(),
            false,
            ObjectKind::Shape,
        ));
        let interface = TypeData::Interface(InternedInterface::new(
            &db,
            Box::default(),
            Box::default(),
            Box::default(),
            Text::new_static("Shape"),
        ));
        let mut shapes = vec![empty, length, interface];
        for name in ["Shape", "Array", "Promise", "Date"] {
            let class = TypeData::Class(InternedClass::new(
                &db,
                Box::default(),
                None,
                Box::default(),
                Box::default(),
                Some(Text::new_static(name)),
                false,
            ));
            shapes.push(TypeData::instance_of(&db, class, Box::default()));
        }
        for shape in shapes {
            let generic = TypeData::Generic(InternedGenericTypeParameter::new(
                &db,
                false,
                Some(shape),
                None,
                Text::new_static("T"),
            ));
            for data in [
                shape,
                generic,
                TypeData::TypeofType(InternedTypeofType::new(&db, shape)),
                TypeData::instance_of(&db, shape, Box::default()),
            ] {
                let ty = InferredType::new(&db, data);
                assert!(ty.is_non_nullish(), "{data:?}");
                assert!(!ty.is_always_truthy(), "{data:?}");
                assert!(!ty.is_always_falsy(), "{data:?}");
                assert_eq!(
                    ty.boolean_coercion(),
                    Err(TypeTraversalError::UnresolvedType),
                    "{data:?}"
                );
                let nullable = InferredType::new(
                    &db,
                    TypeData::Union(InternedUnion::new(
                        &db,
                        Vec::from([data, TypeData::Null]).into_boxed_slice(),
                    )),
                );
                assert!(!nullable.is_always_truthy());
                assert!(!nullable.is_always_falsy());
                assert!(!nullable.is_non_nullish());
                assert_eq!(
                    nullable.boolean_coercion(),
                    Err(TypeTraversalError::UnresolvedType)
                );
            }
        }
    }

    #[test]
    fn distinct_runtime_objects_and_constructors_remain_truthy() {
        let db = TestDb::default();
        let class = TypeData::Class(InternedClass::new(
            &db,
            Box::default(),
            None,
            Box::default(),
            Box::default(),
            Some(Text::new_static("Shape")),
            false,
        ));
        for data in [
            class,
            TypeData::Object(InternedObject::new(
                &db,
                None,
                Box::default(),
                false,
                ObjectKind::Expression,
            )),
            TypeData::Constructor(InternedConstructor::new(
                &db,
                Box::default(),
                Box::default(),
                None,
            )),
            TypeData::Function(InternedFunction::new(
                &db,
                Box::default(),
                Box::default(),
                ReturnType::Type(TypeData::VoidKeyword),
                false,
                None,
            )),
            TypeData::ObjectKeyword,
            TypeData::Symbol,
            TypeData::Tuple(InternedTuple::new(&db, Box::default(), false)),
            TypeData::Literal(InternedLiteral::new(&db, Literal::Object(Box::default()))),
            TypeData::array_instance(&db, Box::new([TypeData::String])),
            TypeData::promise_instance(&db, Box::new([TypeData::String])),
            TypeData::instance_of(&db, TypeData::date_class(), Box::default()),
            TypeData::instance_of(&db, TypeData::map_class(), Box::default()),
            TypeData::instance_of(&db, TypeData::set_class(), Box::default()),
            TypeData::instance_of(&db, TypeData::weak_map_class(), Box::default()),
            TypeData::instance_of(&db, TypeData::error_class(), Box::default()),
            TypeData::instance_of(&db, TypeData::regexp_class(), Box::default()),
            TypeData::instance_of(
                &db,
                TypeData::array_class().expand_canonical_global(&db),
                Box::new([TypeData::String]),
            ),
            TypeData::instance_of(
                &db,
                TypeData::promise_class().expand_canonical_global(&db),
                Box::new([TypeData::String]),
            ),
        ] {
            let ty = InferredType::new(&db, data);
            assert!(ty.is_always_truthy(), "{data:?}");
            assert!(ty.is_non_nullish(), "{data:?}");
            assert_eq!(ty.boolean_coercion(), Ok(BooleanCoercion::AlwaysTruthy));
            let nullable = InferredType::new(
                &db,
                TypeData::Union(InternedUnion::new(
                    &db,
                    Vec::from([data, TypeData::Null]).into_boxed_slice(),
                )),
            );
            assert!(!nullable.is_always_truthy());
            assert!(!nullable.is_always_falsy());
            assert_eq!(nullable.boolean_coercion(), Ok(BooleanCoercion::Safe));
        }
    }

    #[test]
    fn void_like_variants_preserve_uncertainty() {
        let db = TestDb::default();
        for (data, expected) in [
            (TypeData::VoidKeyword, Some(true)),
            (TypeData::Undefined, Some(true)),
            (TypeData::Null, Some(false)),
            (TypeData::NeverKeyword, Some(false)),
            (TypeData::AnyKeyword, None),
            (TypeData::UnknownKeyword, None),
            (TypeData::Unknown, None),
        ] {
            assert_eq!(InferredType::new(&db, data).is_void_like(), expected);
        }
        for (other, expected) in [
            (TypeData::Undefined, Some(true)),
            (TypeData::String, Some(false)),
            (TypeData::Unknown, None),
        ] {
            let union = TypeData::Union(InternedUnion::new(
                &db,
                Vec::from([TypeData::VoidKeyword, other]).into_boxed_slice(),
            ));
            assert_eq!(InferredType::new(&db, union).is_void_like(), expected);
        }
    }

    #[test]
    fn incomplete_predicates_are_indeterminate() {
        let db = TestDb::default();
        let unknown = InferredType::new(&db, TypeData::Unknown);

        assert_eq!(
            unknown.try_any_variant_matches(|_| false),
            Err(TypeTraversalError::UnresolvedType)
        );
        assert_eq!(
            unknown.try_all_variants_match(|_| true),
            Err(TypeTraversalError::UnresolvedType)
        );

        assert_eq!(unknown.is_promise_instance(), None);
        assert_eq!(unknown.has_nullish_variant(), None);
        assert_eq!(unknown.has_null_variant(), None);
        assert_eq!(unknown.has_undefined_variant(), None);
        assert_eq!(unknown.is_safe_for_nullish_coalescing(), None);

        let null_or_unknown = TypeData::Union(InternedUnion::new(
            &db,
            Vec::from([TypeData::Null, TypeData::Unknown]).into_boxed_slice(),
        ));
        let union = InferredType::new(&db, null_or_unknown);
        assert_eq!(union.has_nullish_variant(), Some(true));
        assert_eq!(union.has_undefined_variant(), None);
        assert_eq!(union.is_safe_for_nullish_coalescing(), None);
    }

    #[test]
    fn nullish_coalescing_is_safe_only_for_types_that_exclude_primitives() {
        let db = TestDb::default();
        let member = |kind| TypeMember {
            kind,
            ty: TypeData::String,
        };
        let named = |name| member(TypeMemberKind::Named(Text::new_static(name)));
        let optional = |name| member(TypeMemberKind::NamedOptional(Text::new_static(name)));
        let object_of_kind = |members: Vec<_>, kind| {
            TypeData::Object(InternedObject::new(
                &db,
                None,
                members.into_boxed_slice(),
                false,
                kind,
            ))
        };
        let object = |members: Vec<_>| object_of_kind(members, ObjectKind::Shape);
        let object_expression = |members: Vec<_>| object_of_kind(members, ObjectKind::Expression);
        let instance = |ty| TypeData::instance_of(&db, ty, Box::default());
        let generic = |constraint| {
            instance(TypeData::Generic(InternedGenericTypeParameter::new(
                &db,
                false,
                constraint,
                None,
                Text::new_static("T"),
            )))
        };
        let global = |id| crate::global_types(&db).get(id);
        let interface_extending = |extends: Vec<_>, members: Vec<_>| {
            instance(TypeData::Interface(InternedInterface::new(
                &db,
                Box::default(),
                extends.into_boxed_slice(),
                members.into_boxed_slice(),
                Text::new_static("Interface"),
            )))
        };
        let interface = |members: Vec<_>| interface_extending(Vec::new(), members);
        let class_of = |extends, members: Vec<_>| {
            TypeData::Class(InternedClass::new(
                &db,
                Box::default(),
                extends,
                Box::default(),
                members.into_boxed_slice(),
                Some(Text::new_static("Box")),
                false,
            ))
        };
        let class = class_of(None, vec![named("content")]);
        let empty_or_null =
            TypeData::union_from_types(&db, vec![object(Vec::new()), TypeData::Null]);

        for (data, expected) in [
            (instance(global(NUMBER_ID_GLOBAL_TYPE_ID)), false),
            (instance(global(STRING_ID_GLOBAL_TYPE_ID)), false),
            (instance(global(BOOLEAN_ID_GLOBAL_TYPE_ID)), false),
            (instance(global(OBJECT_ID_GLOBAL_TYPE_ID)), false),
            (object(Vec::new()), false),
            (object(vec![named("toString")]), false),
            (object(vec![named("length")]), false),
            (object(vec![optional("length"), optional("a")]), false),
            (interface(vec![named("length")]), false),
            (generic(None), false),
            (generic(Some(empty_or_null)), false),
            (instance(class), false),
            (
                instance(class_of(Some(TypeData::String), vec![named("content")])),
                false,
            ),
            (class_of(None, vec![named("length")]), true),
            (
                interface_extending(vec![TypeData::String], vec![optional("tag")]),
                false,
            ),
            (
                interface_extending(vec![TypeData::String], vec![named("a")]),
                false,
            ),
            (
                TypeData::array_instance(&db, Box::new([TypeData::String])),
                true,
            ),
            (object(vec![named("a")]), false),
            (object(vec![named("padStart")]), false),
            (object_expression(vec![named("length")]), false),
            (object_expression(vec![named("a")]), false),
            (interface(vec![named("a")]), false),
            (object(vec![named("length"), named("push")]), false),
            (object(vec![optional("a")]), false),
            (object(vec![member(TypeMemberKind::CallSignature)]), true),
            (
                object(vec![named("a"), member(TypeMemberKind::Constructor)]),
                true,
            ),
            (interface(vec![member(TypeMemberKind::CallSignature)]), true),
            (generic(Some(TypeData::ObjectKeyword)), true),
            (generic(Some(generic(Some(TypeData::ObjectKeyword)))), false),
        ] {
            let ty = InferredType::new(
                &db,
                TypeData::union_from_types(&db, vec![data, TypeData::Null]),
            );
            assert_eq!(
                ty.is_safe_for_nullish_coalescing(),
                Some(expected),
                "{data:?}"
            );
        }
    }

    #[test]
    fn ignored_primitive_variants_match_any_variant() {
        let db = TestDb::default();
        let string_only = IgnoredPrimitiveTypes {
            string: true,
            ..IgnoredPrimitiveTypes::default()
        };
        let number_only = IgnoredPrimitiveTypes {
            number: true,
            ..IgnoredPrimitiveTypes::default()
        };
        let boolean_only = IgnoredPrimitiveTypes {
            boolean: true,
            ..IgnoredPrimitiveTypes::default()
        };
        let bigint_only = IgnoredPrimitiveTypes {
            bigint: true,
            ..IgnoredPrimitiveTypes::default()
        };
        let all = IgnoredPrimitiveTypes {
            string: true,
            number: true,
            boolean: true,
            bigint: true,
        };
        fn union<'db>(db: &'db TestDb, types: &[TypeData<'db>]) -> TypeData<'db> {
            TypeData::Union(InternedUnion::new(db, types.to_vec().into_boxed_slice()))
        }
        let literal = |literal| TypeData::Literal(InternedLiteral::new(&db, literal));
        let branded_string = TypeData::Intersection(InternedIntersection::new(
            &db,
            Vec::from([
                TypeData::String,
                TypeData::Object(InternedObject::new(
                    &db,
                    None,
                    Vec::from([TypeMember {
                        kind: TypeMemberKind::Named(Text::new_static("__brand")),
                        ty: TypeData::AnyKeyword,
                    }])
                    .into_boxed_slice(),
                    false,
                    ObjectKind::Shape,
                )),
            ])
            .into_boxed_slice(),
        ));

        for (data, ignored, expected) in [
            (TypeData::String, string_only, Some(true)),
            (
                TypeData::String,
                IgnoredPrimitiveTypes::default(),
                Some(false),
            ),
            (
                union(
                    &db,
                    &[TypeData::String, TypeData::ObjectKeyword, TypeData::Null],
                ),
                string_only,
                Some(true),
            ),
            (
                union(&db, &[TypeData::Number, TypeData::Undefined]),
                string_only,
                Some(false),
            ),
            (
                literal(Literal::Template(Text::new_static("prefix"))),
                string_only,
                Some(true),
            ),
            (
                union(&db, &[branded_string, TypeData::Undefined]),
                string_only,
                Some(true),
            ),
            (
                literal(Literal::Number(NumberLiteral::new(Text::new_static("1")))),
                all,
                Some(true),
            ),
            (
                literal(Literal::Number(NumberLiteral::new(Text::new_static("1")))),
                number_only,
                Some(true),
            ),
            (
                literal(Literal::Number(NumberLiteral::new(Text::new_static("1")))),
                string_only,
                Some(false),
            ),
            (
                literal(Literal::String(StringLiteral::from(Text::new_static("a")))),
                string_only,
                Some(true),
            ),
            (
                literal(Literal::String(StringLiteral::from(Text::new_static("a")))),
                number_only,
                Some(false),
            ),
            (
                literal(Literal::Boolean(BooleanLiteral::from(true))),
                boolean_only,
                Some(true),
            ),
            (
                literal(Literal::Boolean(BooleanLiteral::from(true))),
                string_only,
                Some(false),
            ),
            (
                literal(Literal::BigInt(Text::new_static("1n"))),
                bigint_only,
                Some(true),
            ),
            (
                literal(Literal::BigInt(Text::new_static("1n"))),
                number_only,
                Some(false),
            ),
            (
                literal(Literal::Template(Text::new_static("prefix"))),
                number_only,
                Some(false),
            ),
            (literal(Literal::Object(Box::default())), all, Some(false)),
            (TypeData::Boolean, all, Some(true)),
            (TypeData::BigInt, all, Some(true)),
            (TypeData::Number, number_only, Some(true)),
            (TypeData::Number, boolean_only, Some(false)),
            (TypeData::Boolean, boolean_only, Some(true)),
            (TypeData::Boolean, number_only, Some(false)),
            (TypeData::BigInt, bigint_only, Some(true)),
            (TypeData::BigInt, number_only, Some(false)),
            (
                union(&db, &[TypeData::String, TypeData::Boolean]),
                boolean_only,
                Some(true),
            ),
            (
                union(&db, &[TypeData::String, TypeData::Unknown]),
                string_only,
                Some(true),
            ),
            (
                union(&db, &[TypeData::Unknown, TypeData::Undefined]),
                string_only,
                None,
            ),
        ] {
            assert_eq!(
                InferredType::new(&db, data).has_ignored_primitive_variant(ignored),
                expected,
                "{data:?}"
            );
        }
    }

    #[test]
    fn any_or_unknown_keyword_variant_looks_through_unions() {
        let db = TestDb::default();
        fn union<'db>(db: &'db TestDb, types: &[TypeData<'db>]) -> TypeData<'db> {
            TypeData::Union(InternedUnion::new(db, types.to_vec().into_boxed_slice()))
        }

        for (data, expected) in [
            (TypeData::AnyKeyword, true),
            (TypeData::UnknownKeyword, true),
            (
                union(&db, &[TypeData::UnknownKeyword, TypeData::Number]),
                true,
            ),
            (union(&db, &[TypeData::Number, TypeData::AnyKeyword]), true),
            (union(&db, &[TypeData::Number, TypeData::Undefined]), false),
            (union(&db, &[TypeData::Unknown, TypeData::Undefined]), false),
            (TypeData::Unknown, false),
            (TypeData::Number, false),
        ] {
            assert_eq!(
                InferredType::new(&db, data).contains_any_or_unknown_keyword(),
                expected,
                "{data:?}"
            );
        }
    }

    #[test]
    fn type_data_inspection_uses_static_categories() {
        let db = TestDb::default();
        let union = TypeData::Union(InternedUnion::new(
            &db,
            Vec::from([TypeData::String, TypeData::Number]).into_boxed_slice(),
        ));

        assert!(TypeData::Unknown.is_indeterminate());
        assert!(TypeData::AnyKeyword.is_indeterminate());
        assert!(!TypeData::ObjectKeyword.is_indeterminate());
        assert!(TypeData::ObjectKeyword.is_object_like(&db));
        assert!(!TypeData::String.is_object_like(&db));
        assert_eq!(TypeData::String.type_description(&db), "string");
        assert_eq!(union.type_description(&db), "union");
    }

    #[test]
    fn custom_stringification_members_are_name_based() {
        let custom = TypeMember {
            kind: TypeMemberKind::Named(Text::new_static("toString")),
            ty: TypeData::String,
        };
        let regular = TypeMember {
            kind: TypeMemberKind::Named(Text::new_static("serialize")),
            ty: TypeData::String,
        };

        assert!(custom.is_custom_stringification_member());
        assert!(!regular.is_custom_stringification_member());
    }

    #[test]
    fn stringification_combines_compound_types_iteratively() {
        let db = TestDb::default();
        let object = TypeData::Object(InternedObject::new(
            &db,
            None,
            Box::default(),
            false,
            ObjectKind::Shape,
        ));
        let custom_object = TypeData::Object(InternedObject::new(
            &db,
            None,
            Vec::from([TypeMember {
                kind: TypeMemberKind::Named(Text::new_static("toString")),
                ty: TypeData::String,
            }])
            .into_boxed_slice(),
            false,
            ObjectKind::Shape,
        ));
        let union = TypeData::Union(InternedUnion::new(
            &db,
            Vec::from([TypeData::String, object]).into_boxed_slice(),
        ));

        assert_eq!(
            InferredType::new(&db, object)
                .stringification_usefulness(StringificationMode::ToString, &[]),
            StringificationUsefulness::Never
        );
        assert_eq!(
            InferredType::new(&db, custom_object)
                .stringification_usefulness(StringificationMode::ToString, &[]),
            StringificationUsefulness::Always
        );
        assert_eq!(
            InferredType::new(&db, union)
                .stringification_usefulness(StringificationMode::ToString, &[]),
            StringificationUsefulness::Sometimes
        );
    }

    #[test]
    fn object_width_combines_compound_types_iteratively() {
        let db = TestDb::default();
        let union = TypeData::Union(InternedUnion::new(
            &db,
            Vec::from([TypeData::Number, TypeData::ObjectKeyword]).into_boxed_slice(),
        ));
        let narrow_intersection = TypeData::Intersection(InternedIntersection::new(
            &db,
            Vec::from([TypeData::ObjectKeyword, TypeData::Number]).into_boxed_slice(),
        ));
        let any_intersection = TypeData::Intersection(InternedIntersection::new(
            &db,
            Vec::from([TypeData::AnyKeyword, TypeData::Number]).into_boxed_slice(),
        ));

        assert!(InferredType::new(&db, union).is_at_least_as_wide_as_object());
        assert!(!InferredType::new(&db, narrow_intersection).is_at_least_as_wide_as_object());
        assert!(InferredType::new(&db, any_intersection).is_at_least_as_wide_as_object());
    }

    #[test]
    fn required_property_type_only_matches_required_named_members() {
        let db = TestDb::default();
        let object = TypeData::Literal(InternedLiteral::new(
            &db,
            Literal::Object(Box::<[_]>::from([
                TypeMember {
                    kind: TypeMemberKind::Named(Text::new_static("required")),
                    ty: TypeData::String,
                },
                TypeMember {
                    kind: TypeMemberKind::NamedOptional(Text::new_static("optional")),
                    ty: TypeData::String,
                },
                TypeMember {
                    kind: TypeMemberKind::IndexSignature(TypeData::String),
                    ty: TypeData::String,
                },
                TypeMember {
                    kind: TypeMemberKind::Named(Text::new_static("duplicate")),
                    ty: TypeData::String,
                },
                TypeMember {
                    kind: TypeMemberKind::Getter(Text::new_static("duplicate")),
                    ty: TypeData::Undefined,
                },
            ])),
        ));
        let object_type = InferredType::new(&db, object);

        assert!(
            object_type
                .required_property_type("required")
                .is_some_and(|ty| ty.data == TypeData::String)
        );
        assert!(object_type.required_property_type("optional").is_none());
        assert!(object_type.required_property_type("indexed").is_none());
        assert!(object_type.required_property_type("duplicate").is_none());

        let union = TypeData::Union(InternedUnion::new(
            &db,
            Box::<[_]>::from([object, TypeData::Undefined]),
        ));
        assert!(
            InferredType::new(&db, union)
                .required_property_type("required")
                .is_none()
        );
    }

    #[test]
    fn required_tuple_element_type_stops_at_optional_and_rest_elements() {
        let db = TestDb::default();
        let element = |ty, is_optional, is_rest| TupleElementType {
            ty,
            name: None,
            is_optional,
            is_rest,
        };
        let tuple = InferredType::new(
            &db,
            TypeData::Tuple(InternedTuple::new(
                &db,
                Box::<[_]>::from([
                    element(TypeData::String, false, false),
                    element(TypeData::Number, true, false),
                    element(TypeData::Boolean, false, true),
                    element(TypeData::String, false, false),
                ]),
                false,
            )),
        );

        assert!(
            tuple
                .required_tuple_element_type(0)
                .is_some_and(|ty| ty.data == TypeData::String)
        );
        assert!(tuple.required_tuple_element_type(1).is_none());
        assert!(tuple.required_tuple_element_type(3).is_none());
        assert!(tuple.required_tuple_element_type(4).is_none());

        let inferred_array = InferredType::new(
            &db,
            TypeData::Tuple(InternedTuple::new(
                &db,
                Box::<[_]>::from([element(TypeData::String, false, false)]),
                true,
            )),
        );
        assert!(inferred_array.required_tuple_element_type(0).is_none());
    }

    #[test]
    fn required_callable_parameter_type_skips_this_optional_and_rest_parameters() {
        let db = TestDb::default();
        let parameter = |name, ty, is_optional, is_rest| {
            FunctionParameter::Named(NamedFunctionParameter {
                name: Text::new_static(name),
                ty,
                is_optional,
                is_rest,
            })
        };
        let function = InferredType::new(
            &db,
            TypeData::Function(InternedFunction::new(
                &db,
                Box::default(),
                Box::<[_]>::from([
                    parameter("this", TypeData::ObjectKeyword, false, false),
                    parameter("required", TypeData::String, false, false),
                    parameter("optional", TypeData::Number, true, false),
                    parameter("rest", TypeData::Boolean, false, true),
                ]),
                ReturnType::Type(TypeData::VoidKeyword),
                false,
                None,
            )),
        );

        assert!(
            function
                .required_callable_parameter_type(0)
                .is_some_and(|ty| ty.data == TypeData::String)
        );
        assert!(function.required_callable_parameter_type(1).is_none());
        assert!(function.required_callable_parameter_type(2).is_none());
        assert!(function.required_callable_parameter_type(3).is_none());
    }
}
