use super::{InferredModuleTypes, collected_type_result, normalize_structural_type};
use crate::db::queries::{
    LocalTypeInput, TypeSubstitutionInput, infer_local_type, infer_module_types, substitute_types,
    substitute_types_in_root_body,
};
use crate::js_module_info::order_merged_overloads;
use crate::{ModuleDb, module_for_key};
use biome_js_type_info::TypeOperator;
use biome_js_type_info::interned_types::{
    ClassParents, InternedExtendsType as InferredExtendsType, InternedFunction,
    InternedMappedType as InferredMappedType, Literal as InferredLiteral, LocalTypeHandle,
    ReturnType as InferredReturnType, TupleElementType as InferredTupleElementType,
    TypeData as InferredTypeData, TypeMember as InferredTypeMember,
    TypeMemberKind as InferredTypeMemberKind, TypeSubstitution as InferredTypeSubstitution,
};
use rustc_hash::{FxHashSet, FxHasher};
use std::hash::{Hash, Hasher};
use std::rc::Rc;

const MAX_LOCAL_TYPE_RESOLUTION_STEPS: usize = 1024;
const MAX_MEMBER_LOOKUP_STEPS: usize = 1024;

/// Follows local type handles through lookup queries.
///
/// Returns the first non-local type. A cycle returns the repeated local handle,
/// and a missing module or local type returns `Unknown`. At most 1024 handle
/// resolutions are performed; if the chain is still local, the next handle is
/// returned unresolved.
pub(in crate::db) fn resolve_local_type_on_demand<'db>(
    db: &'db dyn ModuleDb,
    mut ty: InferredTypeData<'db>,
) -> InferredTypeData<'db> {
    let mut seen = FxHashSet::default();

    for _ in 0..MAX_LOCAL_TYPE_RESOLUTION_STEPS {
        let InferredTypeData::Local(local) = ty else {
            return ty;
        };
        let key = (local.module(db), local.type_id(db));
        if !seen.insert(key) {
            return ty;
        }
        let Some(module) = module_for_key(db, key.0) else {
            return InferredTypeData::Unknown;
        };
        let input = LocalTypeInput::new(db, module, key.1);
        ty = infer_local_type(db, input).unwrap_or(InferredTypeData::Unknown);
    }

    ty
}

/// Finds a member without distinguishing class values from class instances.
///
/// Local handles are resolved through lookup queries. Inherited and compound
/// types are traversed subject to the work limit documented on
/// [`find_member_type_with_resolver`].
pub(in crate::db) fn find_member_type_on_demand<'db>(
    db: &'db dyn ModuleDb,
    ty: InferredTypeData<'db>,
    name: &str,
) -> Option<InferredTypeData<'db>> {
    find_member_type_with_resolver(
        db,
        &mut OnDemandMemberLookupResolver,
        ty,
        name,
        MemberLookupMode::Any,
    )
}

/// Finds a member that is available on a value.
///
/// A class value exposes static members, while a class instance exposes
/// non-static members. This differs from [`find_member_type_on_demand`], which
/// accepts either side. Local handles are resolved through lookup queries, and
/// inherited and compound types are subject to the work limit documented on
/// [`find_member_type_with_resolver`].
pub(in crate::db) fn find_value_member_type_on_demand<'db>(
    db: &'db dyn ModuleDb,
    ty: InferredTypeData<'db>,
    name: &str,
) -> Option<InferredTypeData<'db>> {
    find_member_type_with_resolver(
        db,
        &mut OnDemandMemberLookupResolver,
        ty,
        name,
        MemberLookupMode::Value,
    )
}

impl<'db> InferredModuleTypes<'db> {
    pub(in crate::db::type_inference) fn resolve_type_iterative(
        &self,
        db: &'db dyn ModuleDb,
        mut ty: InferredTypeData<'db>,
    ) -> InferredTypeData<'db> {
        let mut seen = FxHashSet::default();

        for _ in 0..MAX_LOCAL_TYPE_RESOLUTION_STEPS {
            ty = ty.expand_global_local(db);
            let InferredTypeData::Local(local) = ty else {
                return ty;
            };

            let module_key = local.module(db);
            let type_id = local.type_id(db);
            if !seen.insert((module_key, type_id)) {
                return ty;
            }

            ty = self
                .type_for_local_handle(db, local)
                .unwrap_or(InferredTypeData::Unknown);
        }

        ty
    }

    fn type_for_local_handle(
        &self,
        db: &'db dyn ModuleDb,
        local: LocalTypeHandle<'db>,
    ) -> Option<InferredTypeData<'db>> {
        let module_key = local.module(db);
        let type_id = local.type_id(db);
        if module_key == self.module_key {
            return self.types.get(type_id.index()).copied();
        }

        let module = module_for_key(db, module_key)?;
        infer_module_types(db, module).and_then(|types| types.types.get(type_id.index()).copied())
    }

    pub(in crate::db::type_inference) fn find_member_type_iterative(
        &self,
        db: &'db dyn ModuleDb,
        ty: InferredTypeData<'db>,
        name: &str,
    ) -> Option<InferredTypeData<'db>> {
        let mut resolver = self;
        find_member_type_with_resolver(db, &mut resolver, ty, name, MemberLookupMode::Any)
    }

    pub(in crate::db::type_inference) fn find_value_member_type_iterative(
        &self,
        db: &'db dyn ModuleDb,
        ty: InferredTypeData<'db>,
        name: &str,
    ) -> Option<InferredTypeData<'db>> {
        let mut resolver = self;
        find_member_type_with_resolver(db, &mut resolver, ty, name, MemberLookupMode::Value)
    }
}

/// Selects which side of a type participates in member lookup.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(in crate::db::type_inference) enum MemberLookupMode {
    /// Accepts both class-side and instance-side members.
    Any,
    /// Accepts static members, excluding constructors.
    Class,
    /// Accepts non-static members and index signatures.
    Instance,
    /// Selects class-side or instance-side members from the traversed value type.
    Value,
}

impl MemberLookupMode {
    fn allows_named_member(self, kind: &InferredTypeMemberKind<'_>) -> bool {
        match self {
            Self::Any => true,
            Self::Class => kind.is_static() && !kind.is_constructor(),
            Self::Instance => !kind.is_static(),
            Self::Value => false,
        }
    }

    fn allows_index_signature(self) -> bool {
        !matches!(self, Self::Class | Self::Value)
    }
}

/// Adapts member traversal to the type-resolution phase that invokes it.
///
/// Member lookup runs both while raw module types are being converted and
/// after inferred type tables are available. Implementations supply the local
/// type resolution and member finalization appropriate for either phase.
pub(in crate::db::type_inference) trait MemberLookupResolver<'db> {
    /// Resolves local indirection before the type is inspected for members.
    /// A resolution cycle may leave a local handle unresolved.
    fn resolve_type(
        &mut self,
        db: &'db dyn ModuleDb,
        ty: InferredTypeData<'db>,
    ) -> InferredTypeData<'db>;

    /// Produces the type returned for an own member.
    ///
    /// `substitutions` contains mappings accumulated from enclosing
    /// `InstanceOf` types. `crossed_instance` indicates whether lookup crossed
    /// at least one such type.
    fn finalize_member_type(
        &mut self,
        db: &'db dyn ModuleDb,
        ty: InferredTypeData<'db>,
        is_optional: bool,
        substitutions: &[InferredTypeSubstitution<'db>],
        crossed_instance: bool,
    ) -> InferredTypeData<'db>;

    /// Evaluates a mapped type reached during member lookup into an object.
    ///
    /// Resolvers that serve many lookups may cache the result. See
    /// [`evaluate_mapped_type_with_resolver`].
    fn evaluate_mapped_type(
        &mut self,
        db: &'db dyn ModuleDb,
        mapped: InferredMappedType<'db>,
        substitutions: &[InferredTypeSubstitution<'db>],
    ) -> Option<InferredTypeData<'db>>
    where
        Self: Sized,
    {
        evaluate_mapped_type_with_resolver(db, self, mapped, substitutions)
    }
}

/// Evaluates `mapped` after applying `substitutions` collected from enclosing
/// instances, and returns the result when it is an object.
///
/// The keys are evaluated on their own first. Substituting and normalizing
/// the property type can cost far more than the keys, and that work is wasted
/// when the keys cannot be enumerated. Keys that can never be enumerated are
/// rejected before any substitution, because substituting large type
/// arguments is itself costly.
pub(in crate::db::type_inference) fn evaluate_mapped_type_with_resolver<'db>(
    db: &'db dyn ModuleDb,
    resolver: &mut impl MemberLookupResolver<'db>,
    mapped: InferredMappedType<'db>,
    substitutions: &[InferredTypeSubstitution<'db>],
) -> Option<InferredTypeData<'db>> {
    if mapped.keys(db).are_never_enumerable(db) {
        return None;
    }
    let keys_only = InferredTypeData::MappedType(InferredMappedType::new(
        db,
        *mapped.type_parameter(db),
        mapped.keys(db),
        InferredTypeData::Unknown,
        None,
        None,
    ));
    let keys_only = apply_substitutions(db, keys_only, substitutions);
    if !matches!(
        normalize_structural_type(db, keys_only, |ty| resolver.resolve_type(db, ty)),
        Ok(InferredTypeData::Object(_))
    ) {
        return None;
    }

    let mapped = apply_substitutions(db, InferredTypeData::MappedType(mapped), substitutions);
    match normalize_structural_type(db, mapped, |ty| resolver.resolve_type(db, ty)) {
        Ok(evaluated @ InferredTypeData::Object(_)) => Some(evaluated),
        _ => None,
    }
}

impl<'db> MemberLookupResolver<'db> for &InferredModuleTypes<'db> {
    fn resolve_type(
        &mut self,
        db: &'db dyn ModuleDb,
        ty: InferredTypeData<'db>,
    ) -> InferredTypeData<'db> {
        self.resolve_type_iterative(db, ty)
    }

    fn finalize_member_type(
        &mut self,
        db: &'db dyn ModuleDb,
        ty: InferredTypeData<'db>,
        _is_optional: bool,
        substitutions: &[InferredTypeSubstitution<'db>],
        _crossed_instance: bool,
    ) -> InferredTypeData<'db> {
        apply_substitutions(db, ty, substitutions)
    }
}

struct OnDemandMemberLookupResolver;

impl<'db> MemberLookupResolver<'db> for OnDemandMemberLookupResolver {
    fn resolve_type(
        &mut self,
        db: &'db dyn ModuleDb,
        ty: InferredTypeData<'db>,
    ) -> InferredTypeData<'db> {
        resolve_local_type_on_demand(db, ty)
    }

    fn finalize_member_type(
        &mut self,
        db: &'db dyn ModuleDb,
        ty: InferredTypeData<'db>,
        _is_optional: bool,
        substitutions: &[InferredTypeSubstitution<'db>],
        _crossed_instance: bool,
    ) -> InferredTypeData<'db> {
        apply_substitutions(db, ty, substitutions)
    }
}

#[derive(Clone, Debug)]
struct MemberLookupState<'db> {
    ty: InferredTypeData<'db>,
    mode: MemberLookupMode,
    collect_result: bool,
    crossed_instance: bool,
    /// Whether the lookup reached `ty` through the apparent type of a
    /// primitive or a `readonly` array (see [`apparent_type`]), whose members
    /// don't count as declarations of an intersection operand.
    through_apparent_type: bool,
    substitutions: Rc<[InferredTypeSubstitution<'db>]>,
}

// Substitutions are applied simultaneously, so their order does not distinguish
// lookup states. Each substitution has a distinct `generic` value.
impl PartialEq for MemberLookupState<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.ty == other.ty
            && self.mode == other.mode
            && self.collect_result == other.collect_result
            && self.crossed_instance == other.crossed_instance
            && self.through_apparent_type == other.through_apparent_type
            && self.substitutions.len() == other.substitutions.len()
            && (self.substitutions == other.substitutions
                || self
                    .substitutions
                    .iter()
                    .all(|substitution| other.substitutions.contains(substitution)))
    }
}

impl Eq for MemberLookupState<'_> {}

impl Hash for MemberLookupState<'_> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.ty.hash(state);
        self.mode.hash(state);
        self.collect_result.hash(state);
        self.crossed_instance.hash(state);
        self.through_apparent_type.hash(state);
        self.substitutions.len().hash(state);
        let mut hash = 0u64;
        for substitution in self.substitutions.iter() {
            let mut hasher = FxHasher::default();
            substitution.hash(&mut hasher);
            hash = hash.wrapping_add(hasher.finish());
        }
        hash.hash(state);
    }
}

impl<'db> MemberLookupState<'db> {
    fn new(ty: InferredTypeData<'db>, mode: MemberLookupMode) -> Self {
        Self {
            ty,
            mode,
            collect_result: false,
            crossed_instance: false,
            through_apparent_type: false,
            substitutions: Rc::default(),
        }
    }

    fn child(&self, ty: InferredTypeData<'db>, collect_result: bool) -> Self {
        Self {
            ty,
            mode: self.mode,
            collect_result,
            crossed_instance: self.crossed_instance,
            through_apparent_type: self.through_apparent_type,
            substitutions: self.substitutions.clone(),
        }
    }

    /// Returns the state that starts the lookup on an operand of an
    /// intersection, as if the operand were the type looked up.
    fn operand(&self, ty: InferredTypeData<'db>) -> Self {
        Self {
            through_apparent_type: false,
            ..self.child(ty, false)
        }
    }
}

/// A member that a lookup found.
#[derive(Clone, Copy)]
struct FoundMember<'db> {
    ty: InferredTypeData<'db>,
    is_optional: bool,
    /// Whether every value of the type looked up has the member, declared as
    /// a property, a method, or another named member of the type or a type it
    /// inherits from. A member found through an index signature, the apparent
    /// type of a primitive, or the members of a union isn't declared.
    is_declared: bool,
}

/// Maximum number of intersections that one member lookup looks into within
/// each other. Deeper intersections give the union of the members of their
/// operands.
const MAX_NESTED_INTERSECTION_LOOKUPS: usize = 8;

/// Finds a member through own properties, inheritance, and compound types.
///
/// Instance wrappers contribute substitutions that are applied while the
/// lookup advances. Members found through unions or merged references are
/// collected into a union. A branch without `name` contributes nothing; it
/// does not discard members found on other branches. Consequently, `Some` may
/// describe only part of a compound type, and `None` means only that no member
/// was found in the supported portion that was traversed.
///
/// For example, lookup of `item` on `Left | Right | Missing` returns
/// `string | number`, even though `Missing` has no `item`:
///
/// ```ts
/// type Left = { item: string };
/// type Right = { item: number };
/// type Missing = {};
/// ```
///
/// A member of an intersection is a member of an operand. When operands that
/// declare the member exist, only they count, as in TypeScript: the member's
/// type is the intersection of their types, where an optional member's type
/// includes `undefined`, so `a` is `string` on
/// `{ a?: string } & { a: string | null }`. Methods, and properties whose type
/// is a function, get the union of their types instead, because Biome doesn't
/// model the overloads that TypeScript makes of them. An operand declares the
/// member when every value has it as a named member: a member found through an
/// index signature, the apparent type of a primitive, or the members of a
/// union doesn't count. Without such operands, the members found on the
/// operands are collected into a union. Intersections nested more than 8 deep
/// always collect a union.
///
/// Traversal processes at most 1024 distinct states, shared with the
/// operands of intersections. A state includes the type, lookup mode,
/// accumulated substitutions, and whether a compound or instance boundary has
/// been crossed. Repeated states do not consume work. If the limit is reached,
/// the result is `Unknown` because unvisited states may contain a different
/// member type.
pub(in crate::db::type_inference) fn find_member_type_with_resolver<'db>(
    db: &'db dyn ModuleDb,
    resolver: &mut impl MemberLookupResolver<'db>,
    ty: InferredTypeData<'db>,
    name: &str,
    mode: MemberLookupMode,
) -> Option<InferredTypeData<'db>> {
    find_member_key_type_with_resolver(db, resolver, ty, MemberLookupKey::Name(name), mode)
}

#[derive(Clone, Copy)]
pub(in crate::db::type_inference) enum MemberLookupKey<'a, 'db> {
    Name(&'a str),
    /// A resolved symbol identity, kept distinct from its display name.
    Symbol(InferredTypeData<'db>),
}

/// Looks up a string name or symbol identity with the traversal and work limits
/// of [`find_member_type_with_resolver`]. Symbol keys match only computed members
/// and index signatures with the same identity.
pub(in crate::db::type_inference) fn find_member_key_type_with_resolver<'db>(
    db: &'db dyn ModuleDb,
    resolver: &mut impl MemberLookupResolver<'db>,
    ty: InferredTypeData<'db>,
    key: MemberLookupKey<'_, 'db>,
    mode: MemberLookupMode,
) -> Option<InferredTypeData<'db>> {
    let mut remaining_steps = MAX_MEMBER_LOOKUP_STEPS;
    match find_members(
        db,
        resolver,
        MemberLookupState::new(ty, mode),
        key,
        &mut remaining_steps,
        0,
    ) {
        Some(found) => {
            collected_type_result(db, found.into_iter().map(|member| member.ty).collect())
        }
        None => Some(InferredTypeData::Unknown),
    }
}

/// Finds the members `key` from `root`, as [`find_member_type_with_resolver`]
/// describes, and returns each member that the lookup collected.
///
/// `depth` is the number of intersections that contain `root`. Returns `None`
/// when the lookup runs out of `remaining_steps`.
fn find_members<'db>(
    db: &'db dyn ModuleDb,
    resolver: &mut impl MemberLookupResolver<'db>,
    root: MemberLookupState<'db>,
    key: MemberLookupKey<'_, 'db>,
    remaining_steps: &mut usize,
    depth: usize,
) -> Option<Vec<FoundMember<'db>>> {
    let mut seen = FxHashSet::default();
    let mut pending = vec![root];
    let mut found = Vec::new();

    while let Some(mut state) = pending.pop() {
        let ty = resolver
            .resolve_type(db, state.ty)
            .expand_canonical_global(db);
        let ty = if let Some(substitution) = state
            .substitutions
            .iter()
            .find(|substitution| substitution.generic == ty)
        {
            resolver
                .resolve_type(db, substitution.replacement)
                .expand_canonical_global(db)
        } else {
            ty
        };
        state.ty = ty;
        if !seen.insert(state.clone()) {
            continue;
        }

        // Deduplicated entries above don't count against the budget, so the
        // limit measures distinct traversal states rather than queue churn.
        if *remaining_steps == 0 {
            return None;
        }
        *remaining_steps -= 1;

        if let InferredTypeData::InstanceOf(instance) = ty {
            let target = resolver
                .resolve_type(db, instance.ty(db))
                .expand_canonical_global(db);
            let substitutions = substitutions_for_instance(
                db,
                target,
                instance.type_parameters(db),
                &state.substitutions,
            );
            if substitutions.as_slice() != state.substitutions.as_ref() {
                state.substitutions = substitutions.into();
            }
            state.ty = target;
            state.mode = MemberLookupMode::Instance;
            state.crossed_instance = true;
            pending.push(state);
            continue;
        }

        if let InferredTypeData::MappedType(mapped) = ty {
            // A mapped type that cannot be evaluated has no members to search.
            if let Some(evaluated) = resolver.evaluate_mapped_type(db, mapped, &state.substitutions)
            {
                state.ty = evaluated;
                pending.push(state);
            }
            continue;
        }

        let own_member = find_own_member_type(db, ty, key, state.mode, true);
        let own_member = match key {
            MemberLookupKey::Name(name) if !contributions(db, ty).is_empty() => {
                // TypeScript counts the members of contributions as `ty`'s
                // own, and finds a member by name before it falls back to an
                // index signature, so a member that a contribution declares
                // hides an index signature of `ty` or of another
                // contribution. Contributions give only instance-side members,
                // which a lookup on a class value doesn't reach.
                let is_instance_side = match state.mode {
                    MemberLookupMode::Any | MemberLookupMode::Instance => true,
                    MemberLookupMode::Value => !matches!(ty, InferredTypeData::Class(_)),
                    MemberLookupMode::Class => false,
                };
                let own_named = own_member
                    .filter(|_| find_own_member_type(db, ty, key, state.mode, false).is_some());
                merged_contributed_method(db, resolver, ty, own_named, name, state.mode)
                    .or(own_named)
                    .or_else(|| {
                        is_instance_side
                            .then(|| {
                                contributions(db, ty).iter().find_map(|contribution| {
                                    contributed_member(db, resolver, *contribution, key, false)
                                })
                            })
                            .flatten()
                    })
                    .or(own_member)
            }
            MemberLookupKey::Name(_) | MemberLookupKey::Symbol(_) => own_member,
        };
        if let Some(own_member) = own_member {
            let member = FoundMember {
                ty: resolver.finalize_member_type(
                    db,
                    own_member.ty,
                    own_member.is_optional,
                    &state.substitutions,
                    state.crossed_instance,
                ),
                is_optional: own_member.is_optional,
                is_declared: own_member.is_declared
                    && !state.collect_result
                    && !state.through_apparent_type,
            };
            if state.collect_result {
                found.push(member);
                continue;
            }
            return Some(Vec::from([member]));
        }

        if let Some(apparent) = apparent_type(db, resolver, ty) {
            state.ty = apparent;
            state.through_apparent_type = true;
            pending.push(state);
            continue;
        }

        match ty {
            InferredTypeData::Class(class) => {
                let ClassParents {
                    extends,
                    interface_bases,
                } = class.parents(db);
                let (contributions, interface_bases) =
                    interface_bases.split_at(class.contributions(db).min(interface_bases.len()));
                // Interface bases give only instance-side members, which a
                // lookup of static members never reaches. They are pushed
                // first, so the parent class, as in TypeScript's base types of
                // a class, is searched before them. TypeScript counts the
                // members of contributions as the class's own, so
                // contributions are pushed last and searched before the
                // parent class.
                let is_instance_side = matches!(
                    state.mode,
                    MemberLookupMode::Any | MemberLookupMode::Instance
                );
                if is_instance_side {
                    pending.extend(
                        interface_bases
                            .iter()
                            .rev()
                            .map(|ty| state.child(*ty, state.collect_result)),
                    );
                }
                if let Some(mut extends) = *extends {
                    if matches!(
                        state.mode,
                        MemberLookupMode::Any | MemberLookupMode::Class | MemberLookupMode::Value
                    ) {
                        extends = class_side_type(db, extends);
                    }
                    pending.push(state.child(extends, state.collect_result));
                }
                if is_instance_side {
                    pending.extend(
                        contributions
                            .iter()
                            .rev()
                            .map(|ty| state.child(*ty, state.collect_result)),
                    );
                }
            }
            InferredTypeData::Interface(interface) => {
                pending.extend(
                    interface
                        .extends(db)
                        .iter()
                        .rev()
                        .copied()
                        .map(|ty| state.child(ty, state.collect_result)),
                );
            }
            InferredTypeData::Generic(generic) => {
                if let Some(constraint) = generic.constraint(db) {
                    pending.push(state.child(constraint, state.collect_result));
                }
            }
            InferredTypeData::Intersection(intersection)
                if depth >= MAX_NESTED_INTERSECTION_LOOKUPS =>
            {
                pending.extend(
                    intersection
                        .types(db)
                        .iter()
                        .rev()
                        .copied()
                        .map(|ty| state.child(ty, true)),
                );
            }
            InferredTypeData::Intersection(intersection) => {
                let member = intersection_member(
                    db,
                    resolver,
                    intersection.types(db),
                    key,
                    &state,
                    remaining_steps,
                    depth,
                )?;
                if let Some(mut member) = member {
                    if !state.collect_result {
                        return Some(Vec::from([member]));
                    }
                    member.is_declared = false;
                    found.push(member);
                }
            }
            InferredTypeData::MergedReference(reference) => {
                pending.extend(reference.targets(db).map(|ty| state.child(ty, true)));
            }
            InferredTypeData::Object(object) => {
                if let Some(prototype) = object.prototype(db) {
                    pending.push(state.child(prototype, state.collect_result));
                }
            }
            InferredTypeData::Union(union) => {
                pending.extend(
                    union
                        .types(db)
                        .iter()
                        .rev()
                        .copied()
                        .map(|ty| state.child(ty, true)),
                );
            }
            InferredTypeData::Extends(extends) => {
                match conditional_lookup_states(db, resolver, extends, &state) {
                    Some(states) => pending.extend(states),
                    // The member's type depends on a branch that can't be selected.
                    None => {
                        let member = FoundMember {
                            ty: InferredTypeData::Unknown,
                            is_optional: false,
                            is_declared: false,
                        };
                        if !state.collect_result {
                            return Some(Vec::from([member]));
                        }
                        found.push(member);
                    }
                }
            }
            InferredTypeData::Unknown
            | InferredTypeData::Global
            | InferredTypeData::GlobalType(_)
            | InferredTypeData::GlobalLocal(_)
            | InferredTypeData::BigInt
            | InferredTypeData::Boolean
            | InferredTypeData::Null
            | InferredTypeData::Number
            | InferredTypeData::String
            | InferredTypeData::Symbol
            | InferredTypeData::Undefined
            | InferredTypeData::Conditional
            | InferredTypeData::Constructor(_)
            | InferredTypeData::Function(_)
            | InferredTypeData::Module(_)
            | InferredTypeData::Namespace(_)
            | InferredTypeData::Tuple(_)
            | InferredTypeData::Local(_)
            | InferredTypeData::TypeOperator(_)
            | InferredTypeData::IndexedAccess(_)
            | InferredTypeData::MappedType(_)
            | InferredTypeData::Literal(_)
            | InferredTypeData::InstanceOf(_)
            | InferredTypeData::TypeofExpression(_)
            | InferredTypeData::TypeofType(_)
            | InferredTypeData::TypeofValue(_)
            | InferredTypeData::AnyKeyword
            | InferredTypeData::NeverKeyword
            | InferredTypeData::ObjectKeyword
            | InferredTypeData::ThisKeyword
            | InferredTypeData::UnknownKeyword
            | InferredTypeData::VoidKeyword => {}
        }
    }

    Some(found)
}

/// Finds the member `key` of the intersection of `operands`, reached in
/// `state`, as [`find_member_type_with_resolver`] describes.
///
/// Returns `None` when the lookup runs out of `remaining_steps`, and
/// `Some(None)` when no operand has the member.
fn intersection_member<'db>(
    db: &'db dyn ModuleDb,
    resolver: &mut impl MemberLookupResolver<'db>,
    operands: &[InferredTypeData<'db>],
    key: MemberLookupKey<'_, 'db>,
    state: &MemberLookupState<'db>,
    remaining_steps: &mut usize,
    depth: usize,
) -> Option<Option<FoundMember<'db>>> {
    let mut declared = Vec::new();
    let mut others = Vec::new();
    for operand in operands {
        let found = find_members(
            db,
            resolver,
            state.operand(*operand),
            key,
            remaining_steps,
            depth + 1,
        )?;
        match found.as_slice() {
            [member] if member.is_declared => declared.push(*member),
            members => others.extend(members.iter().map(|member| member.ty)),
        }
    }

    let member = match declared.as_slice() {
        [] => collected_type_result(db, others).map(|ty| FoundMember {
            ty,
            is_optional: false,
            is_declared: false,
        }),
        [member] => Some(*member),
        members => {
            let ty = if members
                .iter()
                .any(|member| is_function_member(db, resolver, member.ty))
            {
                InferredTypeData::union_from_types(
                    db,
                    members.iter().map(|member| member.ty).collect(),
                )
            } else {
                // A lookup doesn't always add `undefined` to the type of an
                // optional member, and TypeScript's type of it includes
                // `undefined`. Adding it again changes nothing.
                InferredTypeData::intersection_from_types(
                    db,
                    members
                        .iter()
                        .map(|member| {
                            if member.is_optional {
                                InferredTypeData::union_from_types(
                                    db,
                                    Vec::from([member.ty, InferredTypeData::Undefined]),
                                )
                            } else {
                                member.ty
                            }
                        })
                        .collect(),
                )
            };
            Some(FoundMember {
                ty,
                is_optional: members.iter().all(|member| member.is_optional),
                is_declared: true,
            })
        }
    };
    Some(member)
}

/// Returns whether the member type `ty` is a function: a method, an overload
/// set, or a property whose type is a function, also when it is optional.
#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "Only function, constructor, and call-signature types are functions."
)]
fn is_function_member<'db>(
    db: &'db dyn ModuleDb,
    resolver: &mut impl MemberLookupResolver<'db>,
    ty: InferredTypeData<'db>,
) -> bool {
    let is_function = |ty: InferredTypeData<'db>| match ty {
        InferredTypeData::Function(_) | InferredTypeData::Constructor(_) => true,
        InferredTypeData::Object(object) => {
            let members = object.members(db);
            !members.is_empty() && members.iter().all(|member| member.kind.is_call_signature())
        }
        _ => false,
    };
    match resolver.resolve_type(db, ty).expand_canonical_global(db) {
        InferredTypeData::Union(union) => union.types(db).iter().any(|member| {
            is_function(
                resolver
                    .resolve_type(db, *member)
                    .expand_canonical_global(db),
            )
        }),
        ty => is_function(ty),
    }
}

/// Returns the contributions of the interface or class `ty`, the interfaces
/// that other modules merge into it. They are the leading entries of the
/// interface's `extends` clauses or of the class's interface bases (see
/// [`InferredTypeData::with_contributions`]). Other types have none.
fn contributions<'db>(
    db: &'db dyn ModuleDb,
    ty: InferredTypeData<'db>,
) -> &'db [InferredTypeData<'db>] {
    let (parents, count) = if let InferredTypeData::Interface(interface) = ty {
        (interface.extends(db).as_ref(), interface.contributions(db))
    } else if let InferredTypeData::Class(class) = ty {
        let ClassParents {
            extends: _,
            interface_bases,
        } = class.parents(db);
        (interface_bases.as_ref(), class.contributions(db))
    } else {
        return &[];
    };
    &parents[..count.min(parents.len())]
}

/// Returns the method `name` of the interface or class `ty`, which has
/// contributions, with the overloads of all its declarations merged into
/// one member.
///
/// The declarations are `ty`'s own, given as `own_member`, and each
/// contribution that declares the method. The overloads are ordered as
/// TypeScript orders the overloads of merged declarations (see
/// [`order_merged_overloads`]). The contributions follow `ty`'s own
/// declaration, in their order, so the last contribution's overloads are
/// tried first.
///
/// Returns `None` for a lookup of static members, when fewer than two
/// declarations declare `name` as a method, or when one declares it as
/// something else, such as a property, which TypeScript rejects. The lookup
/// then finds the member as it finds any other: the declaration's own
/// first, then the contributions'. Only the contributions' own members
/// count, not those they inherit.
///
/// The returned type has the type parameters of `ty`, so the lookup applies
/// its substitutions to it as to an own member's type.
fn merged_contributed_method<'db>(
    db: &'db dyn ModuleDb,
    resolver: &mut impl MemberLookupResolver<'db>,
    ty: InferredTypeData<'db>,
    own_member: Option<OwnMember<'db>>,
    name: &str,
    mode: MemberLookupMode,
) -> Option<OwnMember<'db>> {
    if !matches!(mode, MemberLookupMode::Any | MemberLookupMode::Instance) {
        return None;
    }
    let key = MemberLookupKey::Name(name);
    let mut declarations = Vec::new();
    let mut is_optional = None;
    if let Some(own_member) = own_member {
        declarations.push(method_signatures(db, resolver, own_member.ty)?);
        is_optional = Some(own_member.is_optional);
    }
    for contribution in contributions(db, ty) {
        let Some(member) = contributed_member(db, resolver, *contribution, key, false) else {
            continue;
        };
        let member_ty = member.ty;
        declarations.push(method_signatures(db, resolver, member_ty)?);
        is_optional.get_or_insert(member.is_optional);
    }
    if declarations.len() < 2 {
        return None;
    }

    let signatures = order_merged_overloads(declarations)
        .into_iter()
        .map(|ty| InferredTypeMember {
            kind: InferredTypeMemberKind::CallSignature,
            ty,
        })
        .collect();
    let method = InferredTypeData::object_from_members(db, signatures);
    let is_optional = is_optional.unwrap_or(false);
    // An optional method's type includes `undefined`, as the type of an
    // optional member that isn't merged does.
    let method = if is_optional {
        InferredTypeData::union_from_types(db, Vec::from([method, InferredTypeData::Undefined]))
    } else {
        method
    };
    Some(OwnMember {
        ty: method,
        is_optional,
        is_declared: true,
    })
}

/// Returns the instance member `key` that `contribution` declares, not one
/// that it inherits. The member's type has the type parameters of the target
/// that `contribution` merges into.
///
/// An index signature of `contribution` counts only when `index_signatures`
/// is set.
fn contributed_member<'db>(
    db: &'db dyn ModuleDb,
    resolver: &mut impl MemberLookupResolver<'db>,
    contribution: InferredTypeData<'db>,
    key: MemberLookupKey<'_, 'db>,
    index_signatures: bool,
) -> Option<OwnMember<'db>> {
    let contribution = resolver
        .resolve_type(db, contribution)
        .expand_canonical_global(db);
    let (target, substitutions) = if let InferredTypeData::InstanceOf(instance) = contribution {
        let target = resolver
            .resolve_type(db, instance.ty(db))
            .expand_canonical_global(db);
        // The contribution's type parameters stand for its target's.
        let substitutions =
            substitutions_for_instance(db, target, instance.type_parameters(db), &[]);
        (target, substitutions)
    } else {
        (contribution, Vec::new())
    };
    let member = find_own_member_type(
        db,
        target,
        key,
        MemberLookupMode::Instance,
        index_signatures,
    )?;
    Some(OwnMember {
        ty: apply_substitutions(db, member.ty, &substitutions),
        ..member
    })
}

/// Returns the call signatures of a method whose type is `ty`, each paired
/// with whether it is specialized (see [`is_specialized`]). Returns `None`
/// when `ty` isn't a method's type, as for a property.
///
/// A method's type is a named function, or an object with one call
/// signature per overload. An optional method's type also includes
/// `undefined`.
#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "Only functions and overload sets are methods."
)]
fn method_signatures<'db>(
    db: &'db dyn ModuleDb,
    resolver: &mut impl MemberLookupResolver<'db>,
    ty: InferredTypeData<'db>,
) -> Option<Vec<(InferredTypeData<'db>, bool)>> {
    match resolver.resolve_type(db, ty).expand_canonical_global(db) {
        InferredTypeData::Function(function) if function.name(db).is_some() => Some(vec![(
            InferredTypeData::Function(function),
            is_specialized(db, function),
        )]),
        InferredTypeData::Object(object)
            if object.prototype(db).is_none()
                && !object.members(db).is_empty()
                && object
                    .members(db)
                    .iter()
                    .all(|member| member.kind.is_call_signature()) =>
        {
            object
                .members(db)
                .iter()
                .map(|member| {
                    match resolver
                        .resolve_type(db, member.ty)
                        .expand_canonical_global(db)
                    {
                        InferredTypeData::Function(function) => Some((
                            InferredTypeData::Function(function),
                            is_specialized(db, function),
                        )),
                        _ => None,
                    }
                })
                .collect()
        }
        InferredTypeData::Union(union) => match union.types(db).as_ref() {
            [method, InferredTypeData::Undefined] => method_signatures(db, resolver, *method),
            _ => None,
        },
        _ => None,
    }
}

/// Returns whether a parameter of `function` has a literal type, such as
/// `"a"`, `1`, `true`, `null`, or a template literal type without
/// substitutions, which makes TypeScript try the signature before the others
/// of its method.
fn is_specialized<'db>(db: &'db dyn ModuleDb, function: InternedFunction<'db>) -> bool {
    function.parameters(db).iter().any(|parameter| {
        let ty = parameter.ty();
        ty == InferredTypeData::Null
            || matches!(ty, InferredTypeData::Literal(literal) if match literal.literal(db) {
                InferredLiteral::BigInt(_)
                | InferredLiteral::Boolean(_)
                | InferredLiteral::Number(_)
                | InferredLiteral::String(_) => true,
                InferredLiteral::Template(text) => !text.contains("${"),
                InferredLiteral::Object(_) | InferredLiteral::RegExp(_) => false,
            })
    })
}

/// Returns the type that supplies the members of a value of the resolved type
/// `ty`, or `None` for a type not listed here. The result follows TypeScript's
/// apparent type:
///
/// - a primitive or a literal of one has the members of its wrapper, so
///   `string` and `"a"` have those of `String`, and `s.length` is `number`.
///   `bigint` has none, because Biome has no `BigInt` global;
/// - a regular expression literal has the members of `RegExp`;
/// - `readonly T[]` has the members of `ReadonlyArray<T>`, and a `readonly`
///   tuple has those of `ReadonlyArray` of the union of its element types, so
///   neither has the methods that change an array. Another `readonly` type has
///   the members of its operand.
#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "Only primitives, literals, and readonly types have an apparent type."
)]
fn apparent_type<'db>(
    db: &'db dyn ModuleDb,
    resolver: &mut impl MemberLookupResolver<'db>,
    ty: InferredTypeData<'db>,
) -> Option<InferredTypeData<'db>> {
    let wrapper = match ty {
        InferredTypeData::Boolean => InferredTypeData::boolean_class(),
        InferredTypeData::Number => InferredTypeData::number_class(),
        InferredTypeData::String => InferredTypeData::string_class(),
        InferredTypeData::Symbol => InferredTypeData::symbol_class(),
        InferredTypeData::Literal(literal) => match literal.literal(db) {
            InferredLiteral::Boolean(_) => InferredTypeData::boolean_class(),
            InferredLiteral::Number(_) => InferredTypeData::number_class(),
            InferredLiteral::RegExp(_) => InferredTypeData::regexp_class(),
            InferredLiteral::String(_) | InferredLiteral::Template(_) => {
                InferredTypeData::string_class()
            }
            InferredLiteral::BigInt(_) | InferredLiteral::Object(_) => return None,
        },
        InferredTypeData::TypeOperator(operator)
            if operator.operator(db) == TypeOperator::Readonly =>
        {
            let operand = resolver
                .resolve_type(db, operator.ty(db))
                .expand_canonical_global(db);
            let element = match operand {
                InferredTypeData::InstanceOf(instance)
                    if resolver
                        .resolve_type(db, instance.ty(db))
                        .is_array_class(db) =>
                {
                    instance
                        .type_parameters(db)
                        .first()
                        .copied()
                        .unwrap_or(InferredTypeData::Unknown)
                }
                InferredTypeData::Tuple(tuple) => {
                    readonly_tuple_element_type(db, resolver, tuple.elements(db))
                }
                operand => return Some(operand),
            };
            return Some(InferredTypeData::instance_of(
                db,
                InferredTypeData::readonly_array_interface(),
                Box::new([element]),
            ));
        }
        _ => return None,
    };
    Some(InferredTypeData::instance_of(db, wrapper, Box::default()))
}

/// Returns the element type of the `ReadonlyArray` that a `readonly` tuple
/// with `elements` has: the union of the element types. An optional element
/// adds `undefined`. A rest element adds the element type of the array it
/// spreads, or `Unknown` when it spreads anything other than an array.
#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "A rest element spreads an array or a value Biome can't take elements from."
)]
fn readonly_tuple_element_type<'db>(
    db: &'db dyn ModuleDb,
    resolver: &mut impl MemberLookupResolver<'db>,
    elements: &[InferredTupleElementType<'db>],
) -> InferredTypeData<'db> {
    let mut types = Vec::with_capacity(elements.len());
    for element in elements {
        if !element.is_rest {
            types.push(element.ty);
            if element.is_optional {
                types.push(InferredTypeData::Undefined);
            }
            continue;
        }
        types.push(match resolver.resolve_type(db, element.ty) {
            InferredTypeData::InstanceOf(instance)
                if resolver
                    .resolve_type(db, instance.ty(db))
                    .is_array_class(db) =>
            {
                instance
                    .type_parameters(db)
                    .first()
                    .copied()
                    .unwrap_or(InferredTypeData::Unknown)
            }
            _ => InferredTypeData::Unknown,
        });
    }
    InferredTypeData::union_from_types(db, types)
}

/// Maximum number of union members a distributive conditional is split into
/// while looking up a member.
const MAX_DISTRIBUTED_LOOKUP_MEMBERS: usize = 64;

/// Returns the states that continue a member lookup through a conditional type.
///
/// Type arguments collected by the lookup are applied lazily. Only the declared
/// check and extends types are substituted, which is cheap because substitution
/// doesn't descend into the replacements, and the relation resolves handles as
/// it reaches them. The selected branch is then looked up with the lookup's own
/// substitutions, so neither branch is substituted or normalized up front.
///
/// A distributive conditional whose check type becomes a union or `boolean` is
/// looked up once for each member, with the member substituted for the check
/// type.
///
/// Returns `None` when no branch can be selected, for example because the check
/// type still refers to a generic. The member's type is then unknown. Looking
/// in both branches instead would claim the member could have either type, and
/// chained lookups on such a union multiply the work at every step.
fn conditional_lookup_states<'db>(
    db: &'db dyn ModuleDb,
    resolver: &mut impl MemberLookupResolver<'db>,
    extends: InferredExtendsType<'db>,
    state: &MemberLookupState<'db>,
) -> Option<Vec<MemberLookupState<'db>>> {
    let check_type = apply_substitutions(db, extends.check_type(db), &state.substitutions);
    if check_type.may_refer_to_free_generic(db) {
        return None;
    }

    if extends.distributive(db)
        && let Some(generic) = extends.check_type(db).as_generic_reference(db)
        && let Some(members) = check_type.distributive_members(db)
    {
        if members.len() > MAX_DISTRIBUTED_LOOKUP_MEMBERS
            || !state
                .substitutions
                .iter()
                .any(|substitution| substitution.generic.as_generic_reference(db) == Some(generic))
        {
            return None;
        }
        return Some(
            members
                .into_iter()
                .map(|member| {
                    let substitutions = state
                        .substitutions
                        .iter()
                        .map(|substitution| {
                            if substitution.generic.as_generic_reference(db) == Some(generic) {
                                InferredTypeSubstitution {
                                    replacement: member,
                                    ..*substitution
                                }
                            } else {
                                *substitution
                            }
                        })
                        .collect::<Vec<_>>();
                    MemberLookupState {
                        substitutions: substitutions.into(),
                        ..state.child(InferredTypeData::Extends(extends), true)
                    }
                })
                .collect(),
        );
    }

    let extends_type = apply_substitutions(db, extends.extends_type(db), &state.substitutions);
    let branch = extends.select_branch(db, check_type, extends_type, |ty| {
        resolver.resolve_type(db, ty).expand_structural_global(db)
    })?;
    Some(Vec::from([state.child(branch, state.collect_result)]))
}

/// Returns the replacements that member lookup applies to the type
/// parameters of the class or interface whose members a value of type
/// `receiver` has, as `T` to `string` for `string[]`.
///
/// A `readonly` array or tuple has the members of `ReadonlyArray`, a tuple
/// those of `Array`, with the union of its element types as the type
/// argument, and a union with one member other than `null` and `undefined`
/// those of that member. Any other receiver that is not an instance of a
/// generic class or interface gives no replacements, and so does a member
/// that the instance inherits from a parent, whose type parameters member
/// lookup replaces along the `extends` clauses.
pub(in crate::db) fn receiver_substitutions<'db>(
    db: &'db dyn ModuleDb,
    receiver: InferredTypeData<'db>,
) -> Vec<InferredTypeSubstitution<'db>> {
    let mut resolver = OnDemandMemberLookupResolver;
    let mut ty = resolver
        .resolve_type(db, receiver)
        .expand_canonical_global(db);
    if let InferredTypeData::Union(union) = ty {
        let mut members = union.types(db).iter().copied().filter(|member| {
            !matches!(member, InferredTypeData::Null | InferredTypeData::Undefined)
        });
        let (Some(member), None) = (members.next(), members.next()) else {
            return Vec::new();
        };
        ty = resolver
            .resolve_type(db, member)
            .expand_canonical_global(db);
    }
    if let Some(apparent) = apparent_type(db, &mut resolver, ty) {
        ty = apparent;
    }
    // A tuple gets the methods of an array of its elements.
    if let InferredTypeData::Tuple(tuple) = ty {
        let element = readonly_tuple_element_type(db, &mut resolver, tuple.elements(db));
        ty =
            InferredTypeData::instance_of(db, InferredTypeData::array_class(), Box::new([element]));
    }
    let InferredTypeData::InstanceOf(instance) = ty else {
        return Vec::new();
    };
    let target = resolver
        .resolve_type(db, instance.ty(db))
        .expand_canonical_global(db);
    substitutions_for_instance(db, target, instance.type_parameters(db), &[])
}

/// Collects replacements for an instance's generic parameters.
///
/// Arguments are substituted using the inherited replacements first. A new
/// replacement for the same parameter updates its entry rather than adding a
/// duplicate. The inherited list is left unchanged.
pub(in crate::db) fn substitutions_for_instance<'db>(
    db: &'db dyn ModuleDb,
    target: InferredTypeData<'db>,
    type_parameters: &[InferredTypeData<'db>],
    inherited: &[InferredTypeSubstitution<'db>],
) -> Vec<InferredTypeSubstitution<'db>> {
    let Some(declared_parameters) = declared_type_parameters(db, target) else {
        return inherited.to_vec();
    };
    if declared_parameters.is_empty() {
        return inherited.to_vec();
    }

    let mut substitutions = inherited.to_vec();
    for (declared, replacement) in declared_parameters.iter().zip(type_parameters) {
        let declared = *declared;
        if !declared.is_generic_reference(db) {
            continue;
        }
        let replacement = apply_substitutions(db, *replacement, inherited);
        let declared_instance = InferredTypeData::instance_of(db, declared, Box::default());
        for generic in [declared_instance, declared] {
            if let Some(substitution) = substitutions
                .iter_mut()
                .find(|substitution| substitution.generic == generic)
            {
                substitution.replacement = replacement;
            } else {
                substitutions.push(InferredTypeSubstitution {
                    generic,
                    replacement,
                });
            }
        }
    }

    substitutions
}

fn declared_type_parameters<'db>(
    db: &'db dyn ModuleDb,
    target: InferredTypeData<'db>,
) -> Option<&'db [InferredTypeData<'db>]> {
    match target {
        InferredTypeData::Class(class) => Some(class.type_parameters(db)),
        InferredTypeData::Function(function) => Some(function.type_parameters(db)),
        InferredTypeData::InstanceOf(instance) => Some(instance.type_parameters(db)),
        InferredTypeData::Interface(interface) => Some(interface.type_parameters(db)),
        InferredTypeData::Unknown
        | InferredTypeData::Global
        | InferredTypeData::GlobalType(_)
        | InferredTypeData::GlobalLocal(_)
        | InferredTypeData::BigInt
        | InferredTypeData::Boolean
        | InferredTypeData::Null
        | InferredTypeData::Number
        | InferredTypeData::String
        | InferredTypeData::Symbol
        | InferredTypeData::Undefined
        | InferredTypeData::Conditional
        | InferredTypeData::Constructor(_)
        | InferredTypeData::Module(_)
        | InferredTypeData::Namespace(_)
        | InferredTypeData::Object(_)
        | InferredTypeData::Tuple(_)
        | InferredTypeData::Generic(_)
        | InferredTypeData::Local(_)
        | InferredTypeData::Intersection(_)
        | InferredTypeData::Union(_)
        | InferredTypeData::TypeOperator(_)
        | InferredTypeData::IndexedAccess(_)
        | InferredTypeData::MappedType(_)
        | InferredTypeData::Extends(_)
        | InferredTypeData::Literal(_)
        | InferredTypeData::MergedReference(_)
        | InferredTypeData::TypeofExpression(_)
        | InferredTypeData::TypeofType(_)
        | InferredTypeData::TypeofValue(_)
        | InferredTypeData::AnyKeyword
        | InferredTypeData::NeverKeyword
        | InferredTypeData::ObjectKeyword
        | InferredTypeData::ThisKeyword
        | InferredTypeData::UnknownKeyword
        | InferredTypeData::VoidKeyword => None,
    }
}

/// Replaces each generic once without substituting inside its replacement.
pub(in crate::db) fn apply_substitutions<'db>(
    db: &'db dyn ModuleDb,
    ty: InferredTypeData<'db>,
    substitutions: &[InferredTypeSubstitution<'db>],
) -> InferredTypeData<'db> {
    if substitutions.is_empty() {
        return ty;
    }
    substitute_types(db, TypeSubstitutionInput::new(db, ty, substitutions))
}

pub(in crate::db) fn apply_substitutions_to_root_body<'db>(
    db: &'db dyn ModuleDb,
    ty: InferredTypeData<'db>,
    substitutions: &[InferredTypeSubstitution<'db>],
) -> InferredTypeData<'db> {
    if substitutions.is_empty() {
        return ty;
    }
    substitute_types_in_root_body(db, TypeSubstitutionInput::new(db, ty, substitutions))
}

fn class_side_type<'db>(db: &'db dyn ModuleDb, ty: InferredTypeData<'db>) -> InferredTypeData<'db> {
    match ty {
        InferredTypeData::InstanceOf(instance) => instance.ty(db),
        ty @ (InferredTypeData::Unknown
        | InferredTypeData::Global
        | InferredTypeData::GlobalType(_)
        | InferredTypeData::GlobalLocal(_)
        | InferredTypeData::BigInt
        | InferredTypeData::Boolean
        | InferredTypeData::Null
        | InferredTypeData::Number
        | InferredTypeData::String
        | InferredTypeData::Symbol
        | InferredTypeData::Undefined
        | InferredTypeData::Conditional
        | InferredTypeData::Class(_)
        | InferredTypeData::Constructor(_)
        | InferredTypeData::Function(_)
        | InferredTypeData::Interface(_)
        | InferredTypeData::Module(_)
        | InferredTypeData::Namespace(_)
        | InferredTypeData::Object(_)
        | InferredTypeData::Tuple(_)
        | InferredTypeData::Generic(_)
        | InferredTypeData::Local(_)
        | InferredTypeData::Intersection(_)
        | InferredTypeData::Union(_)
        | InferredTypeData::TypeOperator(_)
        | InferredTypeData::IndexedAccess(_)
        | InferredTypeData::MappedType(_)
        | InferredTypeData::Extends(_)
        | InferredTypeData::Literal(_)
        | InferredTypeData::MergedReference(_)
        | InferredTypeData::TypeofExpression(_)
        | InferredTypeData::TypeofType(_)
        | InferredTypeData::TypeofValue(_)
        | InferredTypeData::AnyKeyword
        | InferredTypeData::NeverKeyword
        | InferredTypeData::ObjectKeyword
        | InferredTypeData::ThisKeyword
        | InferredTypeData::UnknownKeyword
        | InferredTypeData::VoidKeyword) => ty,
    }
}

/// Finds a member defined directly on `ty` without traversing related types.
///
/// Named, computed, and index-signature members are filtered according to
/// `mode`. Index signatures, and computed members with a key type such as
/// `string`, count only when `index_signatures` is set. Modules and
/// namespaces accept members from either side. Getter members produce their
/// return type.
fn find_own_member_type<'db>(
    db: &'db dyn ModuleDb,
    ty: InferredTypeData<'db>,
    key: MemberLookupKey<'_, 'db>,
    mode: MemberLookupMode,
    index_signatures: bool,
) -> Option<OwnMember<'db>> {
    let find = |members, mode: MemberLookupMode, allow_index_signature: bool| {
        find_member_in_members(
            db,
            members,
            key,
            |kind| mode.allows_named_member(kind),
            index_signatures && allow_index_signature,
        )
    };

    match ty {
        InferredTypeData::Class(class) => {
            let mode = if matches!(mode, MemberLookupMode::Value) {
                MemberLookupMode::Class
            } else {
                mode
            };
            find(
                class.members(db),
                mode,
                matches!(mode, MemberLookupMode::Instance),
            )
        }
        InferredTypeData::Interface(interface) => {
            let mode = if matches!(mode, MemberLookupMode::Value) {
                MemberLookupMode::Instance
            } else {
                mode
            };
            find(interface.members(db), mode, mode.allows_index_signature())
        }
        InferredTypeData::Literal(literal) => match literal.literal(db) {
            InferredLiteral::Object(members) => {
                let mode = if matches!(mode, MemberLookupMode::Value) {
                    MemberLookupMode::Instance
                } else {
                    mode
                };
                find(members, mode, mode.allows_index_signature())
            }
            InferredLiteral::BigInt(_)
            | InferredLiteral::Boolean(_)
            | InferredLiteral::Number(_)
            | InferredLiteral::RegExp(_)
            | InferredLiteral::String(_)
            | InferredLiteral::Template(_) => None,
        },
        InferredTypeData::Module(module) => find(module.members(db), MemberLookupMode::Any, true),
        InferredTypeData::Namespace(namespace) => {
            find(namespace.members(db), MemberLookupMode::Any, true)
        }
        InferredTypeData::Object(object) => {
            let mode = if matches!(mode, MemberLookupMode::Value) {
                MemberLookupMode::Instance
            } else {
                mode
            };
            find(object.members(db), mode, mode.allows_index_signature())
        }
        InferredTypeData::Unknown
        | InferredTypeData::Global
        | InferredTypeData::GlobalType(_)
        | InferredTypeData::GlobalLocal(_)
        | InferredTypeData::BigInt
        | InferredTypeData::Boolean
        | InferredTypeData::Null
        | InferredTypeData::Number
        | InferredTypeData::String
        | InferredTypeData::Symbol
        | InferredTypeData::Undefined
        | InferredTypeData::Conditional
        | InferredTypeData::Constructor(_)
        | InferredTypeData::Function(_)
        | InferredTypeData::Tuple(_)
        | InferredTypeData::Generic(_)
        | InferredTypeData::Local(_)
        | InferredTypeData::Intersection(_)
        | InferredTypeData::Union(_)
        | InferredTypeData::TypeOperator(_)
        | InferredTypeData::IndexedAccess(_)
        | InferredTypeData::MappedType(_)
        | InferredTypeData::Extends(_)
        | InferredTypeData::InstanceOf(_)
        | InferredTypeData::MergedReference(_)
        | InferredTypeData::TypeofExpression(_)
        | InferredTypeData::TypeofType(_)
        | InferredTypeData::TypeofValue(_)
        | InferredTypeData::AnyKeyword
        | InferredTypeData::NeverKeyword
        | InferredTypeData::ObjectKeyword
        | InferredTypeData::ThisKeyword
        | InferredTypeData::UnknownKeyword
        | InferredTypeData::VoidKeyword => None,
    }
}

/// A member that a type has itself.
#[derive(Clone, Copy)]
struct OwnMember<'db> {
    ty: InferredTypeData<'db>,
    is_optional: bool,
    /// Whether the type declares the member by its name or symbol, rather than
    /// through an index signature or a computed key of type `string`.
    is_declared: bool,
}

fn find_member_in_members<'db>(
    db: &'db dyn ModuleDb,
    members: &[InferredTypeMember<'db>],
    key: MemberLookupKey<'_, 'db>,
    allows_named_member: impl Fn(&InferredTypeMemberKind<'db>) -> bool,
    allow_index_signature: bool,
) -> Option<OwnMember<'db>> {
    let name = match key {
        MemberLookupKey::Name(name) => name,
        MemberLookupKey::Symbol(symbol) => {
            return members.iter().find_map(|member| {
                if !allows_named_member(&member.kind) {
                    return None;
                }
                let computed = member.kind.computed_value_type();
                let key = computed.or_else(|| {
                    allow_index_signature
                        .then(|| member.kind.index_signature_type())
                        .flatten()
                })?;
                (key == symbol).then_some(OwnMember {
                    ty: member_value_type(db, member),
                    is_optional: member.kind.is_optional(),
                    is_declared: computed.is_some(),
                })
            });
        }
    };
    let named_member = members
        .iter()
        .find(|member| {
            allows_named_member(&member.kind)
                && member.kind.computed_name().is_none()
                && member.kind.has_name(name)
        })
        .map(|member| OwnMember {
            ty: member_value_type(db, member),
            is_optional: member.kind.is_optional(),
            is_declared: true,
        });
    if named_member.is_some() {
        return named_member;
    }

    let computed_member = members.iter().find_map(|member| {
        if !allows_named_member(&member.kind) {
            return None;
        }
        let ty = member.kind.computed_value_type()?;
        let is_declared = ty.is_string_literal_key(db, name);
        (is_declared || allow_index_signature && ty.is_string_key_type(db)).then_some(OwnMember {
            ty: member_value_type(db, member),
            is_optional: false,
            is_declared,
        })
    });
    if computed_member.is_some() {
        return computed_member;
    }

    allow_index_signature.then(|| {
        members.iter().find_map(|member| {
            member
                .kind
                .index_signature_type()
                .is_some_and(|ty| ty.is_string_key_type(db) || ty.is_string_literal_key(db, name))
                .then_some(OwnMember {
                    ty: member.ty,
                    is_optional: false,
                    is_declared: false,
                })
        })
    })?
}

fn member_value_type<'db>(
    db: &'db dyn ModuleDb,
    member: &InferredTypeMember<'db>,
) -> InferredTypeData<'db> {
    let ty = member.ty.expand_global_local(db);
    if matches!(
        member.kind,
        InferredTypeMemberKind::Getter(_) | InferredTypeMemberKind::ConstAssertedGetter(_)
    ) && let InferredTypeData::Function(function) = ty
        && let InferredReturnType::Type(return_ty) = function.return_type(db)
    {
        *return_ty
    } else {
        ty
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use biome_js_type_info::interned_types::{InternedGenericTypeParameter, InternedInterface};
    use biome_rowan::Text;

    #[salsa::db]
    #[derive(Default)]
    struct TestDb {
        storage: salsa::Storage<Self>,
        fs: biome_fs::MemoryFileSystem,
        resolver_paths: biome_resolver::ResolverPaths,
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
    impl biome_parser::db::ParseDb for TestDb {
        fn parse_source(&self, _source: biome_db::Source) -> biome_parser::db::SourceOutput {
            unreachable!("The database has no sources")
        }
    }

    #[salsa::db]
    impl biome_resolver::ResolverDb for TestDb {
        fn resolver_fs(&self) -> &dyn biome_resolver::ResolverFsProxy {
            &self.fs
        }

        fn resolver_paths(&self) -> &biome_resolver::ResolverPaths {
            &self.resolver_paths
        }
    }

    #[salsa::db]
    impl biome_js_type_info::TypeDb for TestDb {}

    #[salsa::db]
    impl biome_languages::LanguageDb for TestDb {
        fn source_from_index(&self, _index: usize) -> Option<biome_languages::DocumentFileSource> {
            None
        }
    }

    #[salsa::db]
    impl ModuleDb for TestDb {
        fn module_for_path(&self, _path: &camino::Utf8Path) -> Option<crate::ModuleInfo> {
            None
        }

        fn for_each_module(&self, _f: &mut dyn FnMut(crate::ModuleInfo)) {}
    }

    #[test]
    fn instance_substitutions_rebind_without_changing_other_branches() {
        let db = TestDb::default();
        let generic = InferredTypeData::Generic(InternedGenericTypeParameter::new(
            &db,
            false,
            None,
            None,
            Text::from("T"),
        ));
        let target = InferredTypeData::Interface(InternedInterface::new(
            &db,
            vec![generic].into_boxed_slice(),
            Box::default(),
            Box::default(),
            Text::from("Base"),
            None,
            0,
        ));
        let parent = substitutions_for_instance(&db, target, &[InferredTypeData::Number], &[]);
        let unchanged =
            substitutions_for_instance(&db, target, &[InferredTypeData::Number], &parent);
        let rebound = substitutions_for_instance(&db, target, &[InferredTypeData::Null], &parent);
        assert_eq!(parent, unchanged);
        assert_eq!(parent.len(), rebound.len());
        for reference in [
            generic,
            InferredTypeData::instance_of(&db, generic, Box::default()),
        ] {
            assert_eq!(
                apply_substitutions(&db, reference, &parent),
                InferredTypeData::Number
            );
            assert_eq!(
                apply_substitutions(&db, reference, &unchanged),
                InferredTypeData::Number
            );
            assert_eq!(
                apply_substitutions(&db, reference, &rebound),
                InferredTypeData::Null
            );
        }
        let reference = InferredTypeData::instance_of(&db, generic, Box::default());
        let alias = InferredTypeData::instance_of(&db, target, vec![reference].into_boxed_slice());
        let alias_bound =
            substitutions_for_instance(&db, alias, &[InferredTypeData::Null], &parent);
        assert_eq!(
            apply_substitutions(&db, generic, &alias_bound),
            InferredTypeData::Number
        );
        assert_eq!(
            apply_substitutions(&db, reference, &alias_bound),
            InferredTypeData::Null
        );
        let restored =
            substitutions_for_instance(&db, target, &[InferredTypeData::Number], &alias_bound);
        assert_eq!(
            apply_substitutions(&db, generic, &restored),
            InferredTypeData::Number
        );
        assert_eq!(
            apply_substitutions(&db, reference, &restored),
            InferredTypeData::Number
        );
    }

    #[test]
    fn instance_substitutions_resolve_arguments_before_rebinding_parameters() {
        let db = TestDb::default();
        let generic = |name| {
            InferredTypeData::Generic(InternedGenericTypeParameter::new(
                &db,
                false,
                None,
                None,
                Text::from(name),
            ))
        };
        let t = generic("T");
        let u = generic("U");
        let target = InferredTypeData::Interface(InternedInterface::new(
            &db,
            vec![t, u].into_boxed_slice(),
            Box::default(),
            Box::default(),
            Text::from("Pair"),
            None,
            0,
        ));
        let parent = substitutions_for_instance(
            &db,
            target,
            &[InferredTypeData::String, InferredTypeData::Number],
            &[],
        );
        let swapped = substitutions_for_instance(&db, target, &[u, t], &parent);
        assert_eq!(swapped.len(), parent.len());
        assert_eq!(
            apply_substitutions(&db, t, &swapped),
            InferredTypeData::Number
        );
        assert_eq!(
            apply_substitutions(&db, u, &swapped),
            InferredTypeData::String
        );
        let symbolic = substitutions_for_instance(&db, target, &[u, t], &[]);
        assert_eq!(apply_substitutions(&db, t, &symbolic), u);
        assert_eq!(apply_substitutions(&db, u, &symbolic), t);
    }

    #[test]
    fn recursive_instance_substitutions_stop_growing_after_unknown_indexed_access() {
        use biome_js_type_info::interned_types::InternedIndexedAccessType;

        let db = TestDb::default();
        let t = InferredTypeData::Generic(InternedGenericTypeParameter::new(
            &db,
            false,
            None,
            None,
            Text::from("T"),
        ));
        let target = InferredTypeData::Interface(InternedInterface::new(
            &db,
            vec![t].into_boxed_slice(),
            Box::default(),
            Box::default(),
            Text::from("Recursive"),
            None,
            0,
        ));
        let argument = InferredTypeData::IndexedAccess(InternedIndexedAccessType::new(
            &db,
            t,
            InferredTypeData::Unknown,
        ));
        let initial = substitutions_for_instance(&db, target, &[InferredTypeData::String], &[]);
        let first = substitutions_for_instance(&db, target, &[argument], &initial);
        let second = substitutions_for_instance(&db, target, &[argument], &first);

        assert_eq!(first, second);
        assert_eq!(
            apply_substitutions(&db, t, &first),
            InferredTypeData::Unknown
        );
    }

    #[test]
    fn member_lookup_state_ignores_substitution_order() {
        let mut first =
            MemberLookupState::new(InferredTypeData::ObjectKeyword, MemberLookupMode::Any);
        first.substitutions = vec![
            InferredTypeSubstitution {
                generic: InferredTypeData::String,
                replacement: InferredTypeData::Number,
            },
            InferredTypeSubstitution {
                generic: InferredTypeData::Boolean,
                replacement: InferredTypeData::BigInt,
            },
        ]
        .into();
        let mut second = first.clone();
        Rc::make_mut(&mut second.substitutions).reverse();
        assert_eq!(first, second);
        let mut seen = FxHashSet::default();
        assert!(seen.insert(first.clone()));
        assert!(!seen.insert(second));
        let mut rebound = first;
        Rc::make_mut(&mut rebound.substitutions)[0].replacement = InferredTypeData::Boolean;
        assert!(seen.insert(rebound));
    }
}
