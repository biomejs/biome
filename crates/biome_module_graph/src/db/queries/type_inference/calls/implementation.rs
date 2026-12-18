//! Call matching, argument expansion, and generic return substitution.
//!
//! Query entry points delegate to this module after Salsa has established their
//! incremental boundary. The algorithms here share bounded traversal state and
//! resolved argument representations with expression inference.

use super::resolve_callable_function_for_type;
use crate::db::type_inference::{
    apply_substitutions, apply_substitutions_to_root_body, collected_type_result,
    find_member_type_on_demand, resolve_local_type_on_demand, substitutions_for_instance,
};
use crate::module_graph::ModuleInfoKind;
use crate::{ModuleDb, module_for_key};
use biome_js_type_info::{
    RawTypeData, TypeReference, TypeResolverLevel, global_types,
    interned_types::{
        CallArgumentType as InferredCallArgumentType,
        FunctionParameter as InferredFunctionParameter, InternedConstructor as InferredConstructor,
        InternedFunction as InferredFunction, InternedInterface as InferredInterface,
        InternedMergedReference as InferredMergedReference, InternedTuple as InferredTuple,
        InternedTypeInstance as InferredTypeInstance, Literal as InferredLiteral,
        LocalTypeHandle as InferredLocalTypeHandle, LocalTypeId as InferredLocalTypeId,
        ModuleKey as InferredModuleKey, ReturnType, TupleElementType as InferredTupleElementType,
        TypeData as InferredTypeData, TypeMember as InferredTypeMember,
        TypeSubstitution as InferredTypeSubstitution, TypeTransformResult,
    },
};
use biome_rowan::Text;
use rustc_hash::FxHashSet;

const MAX_ARGUMENT_MATCH_STEPS: usize = 1024;
const MAX_ARGUMENT_SEQUENCE_STEPS: usize = 4096;
const MAX_ARGUMENT_TYPE_STEPS: usize = 1024;
const MAX_CALLABLE_UNWRAP_STEPS: usize = 64;
const MAX_LOCAL_EXTENDS_STEPS: usize = 1024;
const MAX_STRUCTURAL_MEMBER_STEPS: usize = 1024;

// #region CALL INFERENCE IMPLEMENTATION

/// Infers a call result from definite positional argument types.
pub(in crate::db) fn infer_call_expression_return_type<'db>(
    db: &'db dyn ModuleDb,
    callee: InferredTypeData<'db>,
    args: &[InferredTypeData<'db>],
) -> InferredTypeData<'db> {
    let args = args
        .iter()
        .copied()
        .map(ResolvedCallArgument::Argument)
        .collect::<Vec<_>>();
    infer_call_expression_return_type_from_args(db, callee, &args)
}

/// Infers a call result after optional and spread arguments are resolved.
///
/// A union of callable types produces a union of their return types. A `null`
/// or `undefined` member contributes `undefined`. Other non-callable members
/// are omitted. The result is `Unknown` when no supported callable member
/// remains.
///
/// In this example, the result is `string | number`.
///
/// ```ts
/// declare const read: (() => string) | (() => number);
/// const result = read();
/// ```
pub(in crate::db) fn infer_call_expression_return_type_from_args<'db>(
    db: &'db dyn ModuleDb,
    callee: InferredTypeData<'db>,
    args: &[ResolvedCallArgument<'db>],
) -> InferredTypeData<'db> {
    match callee {
        InferredTypeData::Union(union) => collected_type_result(
            db,
            union
                .types(db)
                .iter()
                .filter_map(|callee| {
                    if matches!(callee, InferredTypeData::Null | InferredTypeData::Undefined) {
                        Some(InferredTypeData::Undefined)
                    } else {
                        infer_function_call_type(db, *callee, args)
                    }
                })
                .collect(),
        )
        .unwrap_or(InferredTypeData::Unknown),
        callee => infer_function_call_type(db, callee, args).unwrap_or(InferredTypeData::Unknown),
    }
}

fn infer_function_call_type<'db>(
    db: &'db dyn ModuleDb,
    callee: InferredTypeData<'db>,
    args: &[ResolvedCallArgument<'db>],
) -> Option<InferredTypeData<'db>> {
    match callee {
        InferredTypeData::Function(function) => infer_function_return_type(db, function, args),
        InferredTypeData::InstanceOf(instance) => {
            let target = instance.ty(db);
            // A class's call signatures belong to its constructor value.
            if matches!(
                target.expand_canonical_global(db),
                InferredTypeData::Class(_)
            ) {
                return None;
            }
            let substitutions =
                substitutions_for_instance(db, target, instance.type_parameters(db), &[]);
            let target = apply_substitutions_to_root_body(db, target, &substitutions);
            infer_function_call_type(db, target, args)
        }
        InferredTypeData::Interface(interface) => {
            select_call_signature(db, interface.members(db), args)
                .and_then(|function| infer_function_return_type(db, function, args))
        }
        InferredTypeData::Class(class) => select_call_signature(db, class.members(db), args)
            .and_then(|function| infer_function_return_type(db, function, args)),
        InferredTypeData::Object(object) => select_call_signature(db, object.members(db), args)
            .and_then(|function| infer_function_return_type(db, function, args)),
        InferredTypeData::Union(union) => collected_type_result(
            db,
            union
                .types(db)
                .iter()
                .filter_map(|callee| {
                    if matches!(callee, InferredTypeData::Null | InferredTypeData::Undefined) {
                        Some(InferredTypeData::Undefined)
                    } else {
                        infer_function_call_type(db, *callee, args)
                    }
                })
                .collect(),
        ),
        InferredTypeData::TypeofType(typeof_type) => {
            infer_function_call_type(db, typeof_type.ty(db), args)
        }
        InferredTypeData::TypeofValue(typeof_value) => {
            infer_function_call_type(db, typeof_value.ty(db), args)
        }
        _ => None,
    }
}

fn select_call_signature<'db>(
    db: &'db dyn ModuleDb,
    members: &[InferredTypeMember<'db>],
    args: &[ResolvedCallArgument<'db>],
) -> Option<InferredFunction<'db>> {
    let mut signatures = members
        .iter()
        .filter(|member| member.kind.is_call_signature())
        .filter_map(|member| member.ty.expand_canonical_global(db).callable_function(db));
    let first = signatures.next()?;
    let Some(second) = signatures.next() else {
        return Some(first);
    };

    [first, second]
        .into_iter()
        .chain(signatures)
        .find(|function| signature_accepts_arguments(db, *function, args))
}

/// Expands tuple spreads and maps a source argument index to the expanded list.
///
/// Required tuple elements become positional arguments. Optional elements may
/// be absent, and tuple rest elements remain spreads. A non-tuple spread also
/// remains a spread. Cyclic or over-budget tuple branches become unknown
/// spreads.
///
/// In this example, `enabled` has source index 1 and expanded index 2 because
/// `args` contributes two entries.
///
/// ```ts
/// declare function run(
///     name: string,
///     countOrEnabled: number | boolean | undefined,
///     enabled?: boolean,
/// ): void;
/// const args: [string, number?] = ["task"];
/// const enabled = true;
/// run(...args, enabled);
/// ```
pub(in crate::db) fn resolved_call_arguments<'db>(
    db: &'db dyn ModuleDb,
    args: &[InferredCallArgumentType<'db>],
    argument_index: usize,
) -> (Vec<ResolvedCallArgument<'db>>, usize) {
    let mut resolved = Vec::new();
    let mut resolved_argument_index = argument_index;

    for (index, argument) in args.iter().enumerate() {
        if index == argument_index {
            resolved_argument_index = resolved.len();
        }
        match argument {
            InferredCallArgumentType::Argument(ty) => {
                resolved.push(ResolvedCallArgument::Argument(*ty));
            }
            InferredCallArgumentType::Spread(ty) => {
                push_resolved_spread_type(db, *ty, &mut resolved);
            }
        }
    }

    (resolved, resolved_argument_index)
}

fn resolve_tuple_instance<'db>(
    db: &'db dyn ModuleDb,
    instance: InferredTypeInstance<'db>,
    remaining_steps: &mut usize,
) -> TupleInstanceResolution<'db> {
    let mut ty = InferredTypeData::InstanceOf(instance);
    let mut seen = FxHashSet::default();

    loop {
        let InferredTypeData::InstanceOf(instance) = ty else {
            return match ty {
                InferredTypeData::Tuple(tuple) => TupleInstanceResolution::Tuple(tuple),
                _ => TupleInstanceResolution::NotTuple,
            };
        };
        if *remaining_steps == 0 || !seen.insert(instance) {
            return TupleInstanceResolution::Indeterminate;
        }
        *remaining_steps -= 1;

        let target = resolve_local_type_on_demand(db, instance.ty(db));
        let substitutions =
            substitutions_for_instance(db, target, instance.type_parameters(db), &[]);
        ty = apply_substitutions_to_root_body(db, target, &substitutions);
    }
}

fn tuple_expansion_item<'db>(
    element: &InferredTupleElementType<'db>,
    unallocated_steps: &mut usize,
    unallocated_rest_elements: &mut usize,
) -> TupleExpansionItem<'db> {
    if element.is_rest {
        let child_steps = unallocated_steps.div_ceil(*unallocated_rest_elements);
        *unallocated_steps -= child_steps;
        *unallocated_rest_elements -= 1;
        TupleExpansionItem::Type {
            ty: element.ty,
            remaining_steps: child_steps,
        }
    } else if element.is_optional {
        TupleExpansionItem::Element(ExpandedTupleElement::Optional(element.ty))
    } else {
        TupleExpansionItem::Element(ExpandedTupleElement::Required(element.ty))
    }
}

/// Expands nested tuple and tuple-alias elements into argument-order entries.
///
/// Required and optional tuple elements retain their order. Tuple rest
/// elements and non-tuple inputs remain variable-length spreads. A branch that
/// is cyclic or exceeds its expansion budget becomes an `Unknown` spread.
fn expanded_tuple_sequence<'db>(
    db: &'db dyn ModuleDb,
    ty: InferredTypeData<'db>,
) -> Vec<ExpandedTupleElement<'db>> {
    let mut expanded = Vec::new();
    let mut pending = Vec::from([TupleExpansionItem::Type {
        ty,
        remaining_steps: MAX_ARGUMENT_TYPE_STEPS,
    }]);
    let mut active = FxHashSet::default();

    while let Some(item) = pending.pop() {
        match item {
            TupleExpansionItem::Type {
                ty,
                mut remaining_steps,
            } => {
                if remaining_steps == 0 {
                    expanded.push(ExpandedTupleElement::Spread(InferredTypeData::Unknown));
                    continue;
                }
                remaining_steps -= 1;

                let tuple = match ty {
                    InferredTypeData::Tuple(tuple) => Some(tuple),
                    InferredTypeData::InstanceOf(instance) => {
                        match resolve_tuple_instance(db, instance, &mut remaining_steps) {
                            TupleInstanceResolution::Tuple(tuple) => Some(tuple),
                            TupleInstanceResolution::NotTuple => None,
                            TupleInstanceResolution::Indeterminate => {
                                expanded
                                    .push(ExpandedTupleElement::Spread(InferredTypeData::Unknown));
                                continue;
                            }
                        }
                    }
                    _ => None,
                };
                let Some(tuple) = tuple else {
                    expanded.push(ExpandedTupleElement::Spread(ty));
                    continue;
                };
                if !active.insert(ty) {
                    expanded.push(ExpandedTupleElement::Spread(InferredTypeData::Unknown));
                    continue;
                }

                let elements = tuple.elements(db);
                let scheduled_count = elements.len().min(remaining_steps);
                remaining_steps -= scheduled_count;
                let truncated = scheduled_count < elements.len();
                let prefix_count = if truncated {
                    scheduled_count / 2
                } else {
                    scheduled_count
                };
                let suffix_count = scheduled_count - prefix_count;
                let suffix_start = elements.len() - suffix_count;
                let mut unallocated_rest_elements = elements[..prefix_count]
                    .iter()
                    .chain(&elements[suffix_start..])
                    .filter(|element| element.is_rest)
                    .count();
                let mut scheduled = Vec::with_capacity(scheduled_count + usize::from(truncated));

                for element in &elements[..prefix_count] {
                    scheduled.push(tuple_expansion_item(
                        element,
                        &mut remaining_steps,
                        &mut unallocated_rest_elements,
                    ));
                }
                if truncated {
                    // Keeping both ends preserves fixed suffix parameters after
                    // the unknown middle of an over-budget tuple.
                    scheduled.push(TupleExpansionItem::Element(ExpandedTupleElement::Spread(
                        InferredTypeData::Unknown,
                    )));
                }
                for element in &elements[suffix_start..] {
                    scheduled.push(tuple_expansion_item(
                        element,
                        &mut remaining_steps,
                        &mut unallocated_rest_elements,
                    ));
                }

                pending.push(TupleExpansionItem::Exit(ty));
                pending.extend(scheduled.into_iter().rev());
            }
            TupleExpansionItem::Exit(ty) => {
                active.remove(&ty);
            }
            TupleExpansionItem::Element(element) => expanded.push(element),
        }
    }

    expanded
}

fn push_resolved_spread_type<'db>(
    db: &'db dyn ModuleDb,
    ty: InferredTypeData<'db>,
    resolved: &mut Vec<ResolvedCallArgument<'db>>,
) {
    let expanded = expanded_tuple_sequence(db, ty);
    resolved.extend(expanded.into_iter().map(|element| match element {
        ExpandedTupleElement::Required(ty) => ResolvedCallArgument::Argument(ty),
        ExpandedTupleElement::Optional(ty) => {
            let ty = InferredTypeData::union_from_types(
                db,
                Vec::from([ty, InferredTypeData::Undefined]),
            );
            ResolvedCallArgument::Optional(ty)
        }
        ExpandedTupleElement::Spread(ty) => ResolvedCallArgument::Spread(ty),
    }));
}

/// Infers the expected type of one argument in a function call.
///
/// When the function has overloads, the argument being examined is not used to
/// choose one. Its expected type is the result being inferred. The other
/// arguments must match an overload. Returns `None` when the called value is not
/// supported, a union branch cannot provide a type, no overload matches, or
/// inference reaches its work limit.
///
/// In the following example, the first argument selects the `sync` overload.
/// The expected type of the second argument is `() => void`.
///
/// ```ts
/// declare function schedule(kind: "sync", task: () => void): void;
/// declare function schedule(kind: "async", task: () => Promise<void>): void;
/// schedule("sync", async () => {});
/// ```
pub(in crate::db) fn infer_function_argument_type<'db>(
    db: &'db dyn ModuleDb,
    callee: InferredTypeData<'db>,
    args: &[ResolvedCallArgument<'db>],
    argument_index: usize,
) -> Option<InferredTypeData<'db>> {
    infer_argument_type(
        db,
        callee,
        args,
        argument_index,
        infer_callable_argument_type,
    )
}

fn infer_callable_argument_type<'db>(
    db: &'db dyn ModuleDb,
    callee: InferredTypeData<'db>,
    args: &[ResolvedCallArgument<'db>],
    argument_index: usize,
) -> Option<InferredTypeData<'db>> {
    match callee {
        InferredTypeData::Function(function) => {
            infer_single_signature_parameter_type(db, function, args, argument_index)
        }
        InferredTypeData::Interface(interface) => {
            infer_call_signature_argument_type(db, interface.members(db), args, argument_index)
        }
        InferredTypeData::Object(object) => {
            infer_call_signature_argument_type(db, object.members(db), args, argument_index)
        }
        _ => None,
    }
}

fn infer_call_signature_argument_type<'db>(
    db: &'db dyn ModuleDb,
    members: &[InferredTypeMember<'db>],
    args: &[ResolvedCallArgument<'db>],
    argument_index: usize,
) -> Option<InferredTypeData<'db>> {
    let mut signatures = members
        .iter()
        .filter(|member| member.kind.is_call_signature())
        .filter_map(|member| member.ty.expand_global_local(db).callable_function(db));
    let first = signatures.next()?;
    let Some(second) = signatures.next() else {
        return infer_single_signature_parameter_type(db, first, args, argument_index);
    };

    [first, second]
        .into_iter()
        .chain(signatures)
        .find_map(|function| infer_parameter_type_for_argument(db, function, args, argument_index))
}

/// Infers the expected type of one argument in a constructor call.
///
/// The value being constructed may be a class or another type that defines a
/// constructor. When it has overloads, the argument being examined is not used
/// to choose one. The other arguments must match an overload. Returns `None`
/// when the value cannot be constructed, a union branch cannot provide a type,
/// no overload matches, or inference reaches its work limit.
///
/// In the following example, the first argument selects the `sync` constructor.
/// The expected type of the second argument is `() => void`.
///
/// ```ts
/// declare const Job: {
///     new (kind: "sync", task: () => void): object;
///     new (kind: "async", task: () => Promise<void>): object;
/// };
/// new Job("sync", async () => {});
/// ```
pub(in crate::db) fn infer_constructor_argument_type<'db>(
    db: &'db dyn ModuleDb,
    callee: InferredTypeData<'db>,
    args: &[ResolvedCallArgument<'db>],
    argument_index: usize,
) -> Option<InferredTypeData<'db>> {
    infer_argument_type(
        db,
        callee,
        args,
        argument_index,
        infer_constructable_argument_type,
    )
}

fn infer_constructable_argument_type<'db>(
    db: &'db dyn ModuleDb,
    callee: InferredTypeData<'db>,
    args: &[ResolvedCallArgument<'db>],
    argument_index: usize,
) -> Option<InferredTypeData<'db>> {
    match callee {
        InferredTypeData::Class(class) => {
            select_constructor_argument_type(db, class.members(db), args, argument_index)
        }
        InferredTypeData::Interface(interface) => {
            select_constructor_argument_type(db, interface.members(db), args, argument_index)
        }
        InferredTypeData::Object(object) => {
            select_constructor_argument_type(db, object.members(db), args, argument_index)
        }
        InferredTypeData::Constructor(constructor) => {
            let parameters = ResolvedParameters::from_constructor(db, constructor);
            infer_single_signature_resolved_parameter_type(
                db,
                parameters.as_slice(),
                args,
                argument_index,
            )
        }
        _ => None,
    }
}

fn infer_argument_type<'db>(
    db: &'db dyn ModuleDb,
    callee: InferredTypeData<'db>,
    args: &[ResolvedCallArgument<'db>],
    argument_index: usize,
    infer_direct: ArgumentTypeInference<'db>,
) -> Option<InferredTypeData<'db>> {
    let mut pending = Vec::from([ArgumentTypeItem::Type(callee)]);
    let mut results = Vec::new();

    for _ in 0..MAX_ARGUMENT_TYPE_STEPS {
        let Some(item) = pending.pop() else {
            let result = results.pop()?;
            return results.is_empty().then_some(result);
        };

        match item {
            ArgumentTypeItem::Type(callee) => match callee {
                InferredTypeData::GlobalType(id) => {
                    pending.push(ArgumentTypeItem::Type(global_types(db).get(id)));
                }
                InferredTypeData::GlobalLocal(local) => {
                    pending.push(ArgumentTypeItem::Type(local.expand(db)));
                }
                InferredTypeData::InstanceOf(instance) => {
                    let target = resolve_local_type_on_demand(db, instance.ty(db));
                    let substitutions =
                        substitutions_for_instance(db, target, instance.type_parameters(db), &[]);
                    pending.push(ArgumentTypeItem::Type(apply_substitutions_to_root_body(
                        db,
                        target,
                        &substitutions,
                    )));
                }
                InferredTypeData::Local(_) => {
                    let resolved = resolve_local_type_on_demand(db, callee);
                    if resolved == callee {
                        return None;
                    }
                    pending.push(ArgumentTypeItem::Type(resolved));
                }
                InferredTypeData::Union(union) => {
                    let types = union.types(db);
                    pending.push(ArgumentTypeItem::CollectUnion(types.len()));
                    pending.extend(types.iter().rev().copied().map(ArgumentTypeItem::Type));
                }
                InferredTypeData::TypeofType(typeof_type) => {
                    pending.push(ArgumentTypeItem::Type(typeof_type.ty(db)));
                }
                InferredTypeData::TypeofValue(typeof_value) => {
                    pending.push(ArgumentTypeItem::Type(typeof_value.ty(db)));
                }
                callee => {
                    results.push(infer_direct(db, callee, args, argument_index)?);
                }
            },
            ArgumentTypeItem::CollectUnion(type_count) => {
                let start = results.len().checked_sub(type_count)?;
                let types = results.split_off(start);
                results.push(collected_type_result(db, types)?);
            }
        }
    }

    None
}

/// Selects a constructor and returns the requested parameter type.
///
/// A type with one constructor uses that constructor directly. Overloaded
/// constructors are checked in declaration order. The argument being examined
/// is ignored during that check, while every other argument must match. Returns
/// the first matching parameter type, or `None` if no constructor matches.
///
/// In the following example, `"named"` selects the second constructor. The
/// expected type of the second argument is `string`.
///
/// ```ts
/// declare const Entry: {
///     new (kind: "indexed", value: number): object;
///     new (kind: "named", value: string): object;
/// };
/// const value: string = "item";
/// new Entry("named", value);
/// ```
fn select_constructor_argument_type<'db>(
    db: &'db dyn ModuleDb,
    members: &[InferredTypeMember<'db>],
    args: &[ResolvedCallArgument<'db>],
    argument_index: usize,
) -> Option<InferredTypeData<'db>> {
    let mut signatures = members
        .iter()
        .filter(|member| member.kind.is_constructor())
        .filter_map(|member| {
            ResolvedParameters::from_constructor_signature(db, member.ty.expand_global_local(db))
        });
    let first = signatures.next()?;
    let Some(second) = signatures.next() else {
        return infer_single_signature_resolved_parameter_type(
            db,
            first.as_slice(),
            args,
            argument_index,
        );
    };

    [first, second]
        .into_iter()
        .chain(signatures)
        .find_map(|parameters| {
            infer_parameter_type_for_resolved_argument(
                db,
                parameters.as_slice(),
                args,
                argument_index,
            )
        })
}

fn signature_accepts_arguments<'db>(
    db: &'db dyn ModuleDb,
    function: InferredFunction<'db>,
    args: &[ResolvedCallArgument<'db>],
) -> bool {
    let parameters = ResolvedParameters::from_function(db, function);
    let parameters = parameters.as_slice();
    if parameters
        .iter()
        .all(|parameter| matches!(parameter, ResolvedParameter::Required(_)))
        && args.iter().all(|argument| {
            matches!(
                argument,
                ResolvedCallArgument::Argument(_) | ResolvedCallArgument::ConstArgument { .. }
            )
        })
    {
        return parameters.len() == args.len()
            && parameters
                .iter()
                .zip(args)
                .all(|(parameter, argument)| argument.matches_parameter(db, parameter.ty()));
    }

    matched_parameter_types(db, parameters, args, None).is_some()
}

/// Finds an expected argument type without requiring a valid complete call.
///
/// A single signature does not need overload selection, so a missing later
/// argument must not suppress the expected type of an earlier argument:
///
/// ```ts
/// declare function consume(callback: () => void, marker: number): void;
/// consume(async () => {});
/// ```
///
/// Fixed-position arguments map directly to parameters. A preceding optional
/// or spread argument can shift that mapping, so those cases still use the
/// sequence matcher to find every viable parameter position.
fn infer_single_signature_parameter_type<'db>(
    db: &'db dyn ModuleDb,
    function: InferredFunction<'db>,
    args: &[ResolvedCallArgument<'db>],
    argument_index: usize,
) -> Option<InferredTypeData<'db>> {
    let parameters = ResolvedParameters::from_function(db, function);
    infer_single_signature_resolved_parameter_type(db, parameters.as_slice(), args, argument_index)
}

fn infer_single_signature_resolved_parameter_type<'db>(
    db: &'db dyn ModuleDb,
    parameters: &[ResolvedParameter<'db>],
    args: &[ResolvedCallArgument<'db>],
    argument_index: usize,
) -> Option<InferredTypeData<'db>> {
    args.get(argument_index)?;
    if args[..argument_index].iter().all(|argument| {
        matches!(
            argument,
            ResolvedCallArgument::Argument(_) | ResolvedCallArgument::ConstArgument { .. }
        )
    }) && let Some(parameter) = parameters.get(argument_index)
        && parameters
            .iter()
            .take(argument_index + 1)
            .all(|parameter| matches!(parameter, ResolvedParameter::Required(_)))
    {
        return Some(parameter.ty());
    }

    infer_parameter_type_for_resolved_argument(db, parameters, args, argument_index)
}

fn infer_parameter_type_for_argument<'db>(
    db: &'db dyn ModuleDb,
    function: InferredFunction<'db>,
    args: &[ResolvedCallArgument<'db>],
    argument_index: usize,
) -> Option<InferredTypeData<'db>> {
    let parameters = ResolvedParameters::from_function(db, function);
    infer_parameter_type_for_resolved_argument(db, parameters.as_slice(), args, argument_index)
}

/// Finds the parameter that receives one call argument and returns its type.
///
/// Arguments and parameters usually match by position. Optional parameters and
/// spread values can shift that position, so every possible match is checked.
/// If the argument can reach several parameters, their types are combined. The
/// argument being examined is ignored while the remaining arguments are
/// checked.
///
/// In the following example, the second and third arguments both map to the
/// `values` rest parameter. Their expected type is `number`.
///
/// ```ts
/// declare function record(label: string, ...values: number[]): void;
/// record("total", 1, 2);
/// ```
fn infer_parameter_type_for_resolved_argument<'db>(
    db: &'db dyn ModuleDb,
    parameters: &[ResolvedParameter<'db>],
    args: &[ResolvedCallArgument<'db>],
    argument_index: usize,
) -> Option<InferredTypeData<'db>> {
    if parameters
        .iter()
        .all(|parameter| matches!(parameter, ResolvedParameter::Required(_)))
        && args.iter().all(|argument| {
            matches!(
                argument,
                ResolvedCallArgument::Argument(_) | ResolvedCallArgument::ConstArgument { .. }
            )
        })
    {
        let parameter = parameters.get(argument_index)?;
        args.get(argument_index)?;
        return (parameters.len() == args.len()
            && parameters
                .iter()
                .zip(args)
                .enumerate()
                .all(|(index, (parameter, argument))| {
                    index == argument_index || argument.matches_parameter(db, parameter.ty())
                }))
        .then(|| parameter.ty());
    }

    collected_type_result(
        db,
        matched_parameter_types(db, parameters, args, Some(argument_index))?,
    )
}

/// Matches optional and spread argument sequences against a parameter list.
///
/// With `ignored_argument_index`, the result contains every parameter type
/// that the source argument can occupy in a complete call. Without it, an
/// empty result means the full argument sequence can be accepted. Returns
/// `None` if the sequence cannot be matched within the work budget.
fn matched_parameter_types<'db>(
    db: &'db dyn ModuleDb,
    parameters: &[ResolvedParameter<'db>],
    args: &[ResolvedCallArgument<'db>],
    ignored_argument_index: Option<usize>,
) -> Option<Vec<InferredTypeData<'db>>> {
    let mut pending = Vec::from([ArgumentSequenceState::default()]);
    let mut seen = FxHashSet::default();
    let mut matched_parameter_types = Vec::new();
    let mut suffix_accepts_zero = vec![true; parameters.len() + 1];
    for index in (0..parameters.len()).rev() {
        suffix_accepts_zero[index] =
            parameters[index].accepts_zero() && suffix_accepts_zero[index + 1];
    }

    for _ in 0..MAX_ARGUMENT_SEQUENCE_STEPS {
        let Some(state) = pending.pop() else {
            return (!matched_parameter_types.is_empty()).then_some(matched_parameter_types);
        };
        if !seen.insert(state) {
            continue;
        }

        let Some(argument) = args.get(state.argument_index).copied() else {
            if suffix_accepts_zero
                .get(state.parameter_index)
                .copied()
                .unwrap_or(true)
            {
                let Some(ignored_argument_index) = ignored_argument_index else {
                    return Some(Vec::new());
                };
                if state.argument_index > ignored_argument_index
                    && let Some(parameter_index) = state.matched_parameter_index
                    && let Some(parameter) = parameters.get(parameter_index)
                    && let ty = parameter.ty()
                    && !matched_parameter_types.contains(&ty)
                {
                    matched_parameter_types.push(ty);
                }
            }
            continue;
        };

        let Some(parameter) = parameters.get(state.parameter_index).copied() else {
            if argument.accepts_zero() {
                pending.push(state.next_argument());
            }
            continue;
        };

        if parameter.accepts_zero() {
            pending.push(state.next_parameter());
        }
        if argument.accepts_zero() {
            pending.push(state.next_argument());
        }

        if ignored_argument_index == Some(state.argument_index) {
            push_consumed_sequence_states(
                state.new_matched_parameter(),
                parameter.is_spread(),
                argument.is_spread(),
                &mut pending,
            );
            continue;
        }

        let matches = if argument.is_spread() {
            ArgumentTypeCompatibility::new(parameter.ty(), spread_element_type(db, argument.ty()))
                .is_satisfied(db)
        } else {
            argument.matches_parameter(db, parameter.ty())
        };
        if matches {
            push_consumed_sequence_states(
                state,
                parameter.is_spread(),
                argument.is_spread(),
                &mut pending,
            );
        }
    }

    None
}

fn push_consumed_sequence_states(
    state: ArgumentSequenceState,
    parameter_is_spread: bool,
    argument_is_spread: bool,
    pending: &mut Vec<ArgumentSequenceState>,
) {
    match (parameter_is_spread, argument_is_spread) {
        (false, false) => pending.push(state.next_parameter().next_argument()),
        (true, false) => pending.push(state.next_argument()),
        (false, true) => pending.push(state.next_parameter()),
        (true, true) => {
            pending.push(state.next_argument());
            pending.push(state.next_parameter());
        }
    }
}

fn spread_element_type<'db>(
    db: &'db dyn ModuleDb,
    arg_ty: InferredTypeData<'db>,
) -> InferredTypeData<'db> {
    match arg_ty {
        InferredTypeData::InstanceOf(instance)
            if instance.ty(db).is_array_class(db) && !instance.type_parameters(db).is_empty() =>
        {
            instance.type_parameters(db)[0]
        }
        InferredTypeData::Tuple(tuple) => collected_type_result(
            db,
            tuple
                .elements(db)
                .iter()
                .map(|element| element.ty)
                .collect(),
        )
        .unwrap_or(InferredTypeData::Unknown),
        InferredTypeData::AnyKeyword
        | InferredTypeData::Unknown
        | InferredTypeData::UnknownKeyword => InferredTypeData::Unknown,
        ty => ty,
    }
}

fn merged_reference_targets<'db>(
    db: &'db dyn ModuleDb,
    reference: InferredMergedReference<'db>,
) -> Vec<InferredTypeData<'db>> {
    [
        reference.namespace_ty(db),
        reference.value_ty(db),
        reference.ty(db),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// Returns whether `ty` resolves only to `null` or `undefined`.
fn is_nullish_type<'db>(db: &'db dyn ModuleDb, ty: InferredTypeData<'db>) -> bool {
    if matches!(ty, InferredTypeData::Null | InferredTypeData::Undefined) {
        return true;
    }
    if !matches!(
        ty,
        InferredTypeData::Local(_)
            | InferredTypeData::Union(_)
            | InferredTypeData::GlobalType(_)
            | InferredTypeData::GlobalLocal(_)
    ) {
        return false;
    }

    let resolved = resolve_local_type_on_demand(db, ty).expand_structural_global(db);
    if matches!(
        resolved,
        InferredTypeData::Null | InferredTypeData::Undefined
    ) {
        return true;
    }
    let InferredTypeData::Union(union) = resolved else {
        return false;
    };
    let members = union.types(db);
    if members.is_empty() {
        return false;
    }
    if members
        .iter()
        .all(|member| matches!(member, InferredTypeData::Null | InferredTypeData::Undefined))
    {
        return true;
    }
    if members.iter().any(|member| {
        !matches!(
            member,
            InferredTypeData::Null
                | InferredTypeData::Undefined
                | InferredTypeData::Local(_)
                | InferredTypeData::Union(_)
                | InferredTypeData::GlobalType(_)
                | InferredTypeData::GlobalLocal(_)
        )
    }) {
        return false;
    }

    let mut pending = members.to_vec();
    let mut seen = FxHashSet::default();
    seen.insert(resolved);
    let mut steps = 1;

    while let Some(current) = pending.pop() {
        if matches!(
            current,
            InferredTypeData::Null | InferredTypeData::Undefined
        ) {
            continue;
        }
        if steps >= MAX_CALLABLE_UNWRAP_STEPS {
            return false;
        }
        steps += 1;

        let resolved = resolve_local_type_on_demand(db, current).expand_structural_global(db);
        if !seen.insert(resolved) {
            return false;
        }
        match resolved {
            InferredTypeData::Null | InferredTypeData::Undefined => {}
            InferredTypeData::Union(union) => {
                let members = union.types(db);
                if members.is_empty() {
                    return false;
                }
                pending.extend(members.iter().copied());
            }
            _ => return false,
        }
    }

    true
}

fn single_call_signature<'db>(
    members: &[InferredTypeMember<'db>],
) -> Option<InferredTypeData<'db>> {
    let mut signatures = members
        .iter()
        .filter(|member| member.kind.is_call_signature());
    let signature = signatures.next()?;
    signatures.next().is_none().then_some(signature.ty)
}

fn interface_callable_target<'db>(
    db: &'db dyn ModuleDb,
    interface: InferredInterface<'db>,
) -> Option<InferredTypeData<'db>> {
    let mut signatures = interface
        .members(db)
        .iter()
        .filter(|member| member.kind.is_call_signature());
    if let Some(signature) = signatures.next() {
        signatures.next().is_none().then_some(signature.ty)
    } else {
        let [extends] = interface.extends(db).as_ref() else {
            return None;
        };
        Some(*extends)
    }
}

fn instance_alias_target_may_be_callable<'db>(
    db: &'db dyn ModuleDb,
    instance: InferredTypeInstance<'db>,
) -> bool {
    let inner_target =
        resolve_local_type_on_demand(db, instance.ty(db)).expand_structural_global(db);
    match inner_target {
        InferredTypeData::Function(_)
        | InferredTypeData::Union(_)
        | InferredTypeData::InstanceOf(_)
        | InferredTypeData::TypeofType(_)
        | InferredTypeData::TypeofValue(_)
        | InferredTypeData::Local(_)
        | InferredTypeData::GlobalLocal(_) => true,
        InferredTypeData::Interface(interface) => {
            interface_callable_target(db, interface).is_some()
        }
        InferredTypeData::Object(object) => single_call_signature(object.members(db)).is_some(),
        InferredTypeData::Literal(literal) => matches!(
            literal.literal(db),
            InferredLiteral::Object(members) if single_call_signature(members).is_some()
        ),
        _ => false,
    }
}

/// Computes the result of [`super::resolve_callable_function`].
pub(super) fn resolve_callable_function_impl<'db>(
    db: &'db dyn ModuleDb,
    mut ty: InferredTypeData<'db>,
) -> Option<InferredFunction<'db>> {
    let mut first_seen: Option<InferredTypeData<'db>> = None;
    let mut seen: Option<FxHashSet<InferredTypeData<'db>>> = None;

    for _ in 0..MAX_CALLABLE_UNWRAP_STEPS {
        if let InferredTypeData::Function(function) = ty {
            return Some(function);
        }
        ty = resolve_local_type_on_demand(db, ty).expand_structural_global(db);
        if let InferredTypeData::Function(function) = ty {
            return Some(function);
        }

        match ty {
            InferredTypeData::Union(_)
            | InferredTypeData::InstanceOf(_)
            | InferredTypeData::Interface(_)
            | InferredTypeData::Object(_)
            | InferredTypeData::Literal(_)
            | InferredTypeData::TypeofType(_)
            | InferredTypeData::TypeofValue(_) => {}
            _ => return None,
        }

        if let Some(seen) = seen.as_mut() {
            if !seen.insert(ty) {
                return None;
            }
        } else if let Some(first) = first_seen {
            if first == ty {
                return None;
            }
            let mut set = FxHashSet::default();
            set.insert(first);
            set.insert(ty);
            seen = Some(set);
        } else {
            first_seen = Some(ty);
        }

        match ty {
            InferredTypeData::Union(union) => {
                let mut non_nullish = union
                    .types(db)
                    .iter()
                    .copied()
                    .filter(|member| !is_nullish_type(db, *member));
                let single = non_nullish.next()?;
                if non_nullish.next().is_some() {
                    return None;
                }
                ty = single;
            }
            InferredTypeData::InstanceOf(instance) => {
                let target =
                    resolve_local_type_on_demand(db, instance.ty(db)).expand_structural_global(db);
                match target {
                    InferredTypeData::Function(function) => {
                        if instance.type_parameters(db).is_empty()
                            || function.type_parameters(db).is_empty()
                        {
                            return Some(function);
                        }
                        let substitutions = substitutions_for_instance(
                            db,
                            target,
                            instance.type_parameters(db),
                            &[],
                        );
                        ty = apply_substitutions_to_root_body(db, target, &substitutions);
                    }
                    InferredTypeData::Interface(interface) => {
                        let next_ty = interface_callable_target(db, interface)?;
                        let substitutions = substitutions_for_instance(
                            db,
                            target,
                            instance.type_parameters(db),
                            &[],
                        );
                        ty = apply_substitutions(db, next_ty, &substitutions);
                    }
                    InferredTypeData::Object(object) => {
                        ty = single_call_signature(object.members(db))?;
                    }
                    InferredTypeData::Literal(literal) => {
                        let InferredLiteral::Object(members) = literal.literal(db) else {
                            return None;
                        };
                        ty = single_call_signature(members)?;
                    }
                    InferredTypeData::InstanceOf(alias) => {
                        if !instance_alias_target_may_be_callable(db, alias) {
                            return None;
                        }
                        let substitutions = substitutions_for_instance(
                            db,
                            target,
                            instance.type_parameters(db),
                            &[],
                        );
                        ty = apply_substitutions_to_root_body(db, target, &substitutions);
                    }
                    InferredTypeData::Union(_)
                    | InferredTypeData::TypeofType(_)
                    | InferredTypeData::TypeofValue(_) => {
                        ty = target;
                    }
                    _ => return None,
                }
            }
            InferredTypeData::Interface(interface) => {
                ty = interface_callable_target(db, interface)?;
            }
            InferredTypeData::Object(object) => {
                ty = single_call_signature(object.members(db))?;
            }
            InferredTypeData::Literal(literal) => {
                let InferredLiteral::Object(members) = literal.literal(db) else {
                    return None;
                };
                ty = single_call_signature(members)?;
            }
            InferredTypeData::TypeofType(typeof_type) => {
                ty = typeof_type.ty(db);
            }
            InferredTypeData::TypeofValue(typeof_value) => {
                ty = typeof_value.ty(db);
            }
            _ => return None,
        }
    }

    None
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PromiseLikeKind {
    Promise,
    PromiseLike,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct PromiseLikeAlternative<'db> {
    original: InferredTypeData<'db>,
    promise_instance: InferredTypeInstance<'db>,
    kind: PromiseLikeKind,
    is_derived: bool,
}

#[inline]
fn may_contain_promise_like(ty: InferredTypeData<'_>) -> bool {
    matches!(
        ty,
        InferredTypeData::InstanceOf(_)
            | InferredTypeData::Union(_)
            | InferredTypeData::Local(_)
            | InferredTypeData::GlobalType(_)
            | InferredTypeData::GlobalLocal(_)
            | InferredTypeData::Class(_)
            | InferredTypeData::Interface(_)
    )
}

fn direct_promise_like_target_kind<'db>(
    db: &'db dyn ModuleDb,
    target: InferredTypeData<'db>,
) -> Option<PromiseLikeKind> {
    if target.is_promise_class(db) {
        Some(PromiseLikeKind::Promise)
    } else if target.is_builtin_promise_like_interface(db) {
        Some(PromiseLikeKind::PromiseLike)
    } else {
        None
    }
}

fn is_promise_or_promise_like_target<'db>(
    db: &'db dyn ModuleDb,
    ty: InferredTypeData<'db>,
) -> bool {
    let ty = resolve_local_type_on_demand(db, ty).expand_structural_global(db);
    direct_promise_like_target_kind(db, ty).is_some()
}

fn promise_like_target_accepts_kind<'db>(
    db: &'db dyn ModuleDb,
    param_target: InferredTypeData<'db>,
    arg_kind: PromiseLikeKind,
) -> bool {
    let param_target = resolve_local_type_on_demand(db, param_target).expand_structural_global(db);
    match direct_promise_like_target_kind(db, param_target) {
        Some(PromiseLikeKind::Promise) => arg_kind == PromiseLikeKind::Promise,
        Some(PromiseLikeKind::PromiseLike) => true,
        None => false,
    }
}

fn push_inherited_bases<'db>(
    db: &'db dyn ModuleDb,
    target: InferredTypeData<'db>,
    type_arguments: &[InferredTypeData<'db>],
    pending: &mut Vec<InferredTypeData<'db>>,
) {
    match target {
        InferredTypeData::Class(class) => {
            let extends = class.extends(db);
            let implements = class.implements(db);
            if extends.is_none() && implements.is_empty() {
                return;
            }
            let substitutions = if type_arguments.is_empty() {
                Vec::new()
            } else {
                substitutions_for_instance(db, target, type_arguments, &[])
            };
            for &base in implements.iter().rev() {
                pending.push(apply_substitutions(db, base, &substitutions));
            }
            if let Some(extends) = extends {
                pending.push(apply_substitutions(db, extends, &substitutions));
            }
        }
        InferredTypeData::Interface(interface) => {
            let extends = interface.extends(db);
            if extends.is_empty() {
                return;
            }
            let substitutions = if type_arguments.is_empty() {
                Vec::new()
            } else {
                substitutions_for_instance(db, target, type_arguments, &[])
            };
            for &base in extends.iter().rev() {
                pending.push(apply_substitutions(db, base, &substitutions));
            }
        }
        _ => {}
    }
}

fn classify_inherited_promise_like<'db>(
    db: &'db dyn ModuleDb,
    original: InferredTypeData<'db>,
    root_target: InferredTypeData<'db>,
    root_type_arguments: &[InferredTypeData<'db>],
) -> Option<PromiseLikeAlternative<'db>> {
    let mut pending = Vec::new();
    push_inherited_bases(db, root_target, root_type_arguments, &mut pending);
    if pending.is_empty() {
        return None;
    }

    let mut seen = FxHashSet::default();
    seen.insert(original);
    let mut best_promise_like: Option<InferredTypeInstance<'db>> = None;
    let mut steps = 0;

    while let Some(current) = pending.pop() {
        if steps >= MAX_CALLABLE_UNWRAP_STEPS {
            break;
        }
        steps += 1;

        let resolved = resolve_local_type_on_demand(db, current).expand_structural_global(db);
        if !seen.insert(resolved) {
            continue;
        }

        match resolved {
            InferredTypeData::InstanceOf(instance) => {
                let target =
                    resolve_local_type_on_demand(db, instance.ty(db)).expand_structural_global(db);
                match direct_promise_like_target_kind(db, target) {
                    Some(PromiseLikeKind::Promise) => {
                        return Some(PromiseLikeAlternative {
                            original,
                            promise_instance: instance,
                            kind: PromiseLikeKind::Promise,
                            is_derived: true,
                        });
                    }
                    Some(PromiseLikeKind::PromiseLike) => {
                        if best_promise_like.is_none() {
                            best_promise_like = Some(instance);
                        }
                    }
                    None => {
                        if let Some(expanded) = expand_return_alias_instance(db, instance) {
                            pending.push(expanded);
                        } else {
                            push_inherited_bases(
                                db,
                                target,
                                instance.type_parameters(db),
                                &mut pending,
                            );
                        }
                    }
                }
            }
            InferredTypeData::Class(_) | InferredTypeData::Interface(_) => {
                push_inherited_bases(db, resolved, &[], &mut pending);
            }
            _ => {}
        }
    }

    best_promise_like.map(|promise_instance| PromiseLikeAlternative {
        original,
        promise_instance,
        kind: PromiseLikeKind::PromiseLike,
        is_derived: true,
    })
}

fn classify_promise_like_type<'db>(
    db: &'db dyn ModuleDb,
    resolved: InferredTypeData<'db>,
) -> Option<PromiseLikeAlternative<'db>> {
    match resolved {
        InferredTypeData::InstanceOf(instance) => {
            let target =
                resolve_local_type_on_demand(db, instance.ty(db)).expand_structural_global(db);
            if let Some(kind) = direct_promise_like_target_kind(db, target) {
                return Some(PromiseLikeAlternative {
                    original: resolved,
                    promise_instance: instance,
                    kind,
                    is_derived: false,
                });
            }
            match target {
                InferredTypeData::Class(class)
                    if class.extends(db).is_some() || !class.implements(db).is_empty() =>
                {
                    classify_inherited_promise_like(
                        db,
                        resolved,
                        target,
                        instance.type_parameters(db),
                    )
                }
                InferredTypeData::Interface(interface) if !interface.extends(db).is_empty() => {
                    classify_inherited_promise_like(
                        db,
                        resolved,
                        target,
                        instance.type_parameters(db),
                    )
                }
                _ => None,
            }
        }
        InferredTypeData::Class(class)
            if class.extends(db).is_some() || !class.implements(db).is_empty() =>
        {
            classify_inherited_promise_like(db, resolved, resolved, &[])
        }
        InferredTypeData::Interface(interface) if !interface.extends(db).is_empty() => {
            classify_inherited_promise_like(db, resolved, resolved, &[])
        }
        _ => None,
    }
}

struct ReturnAlternatives<'db> {
    promise_like: Vec<PromiseLikeAlternative<'db>>,
    other: Vec<InferredTypeData<'db>>,
}

impl<'db> ReturnAlternatives<'db> {
    fn is_all_promise_like(&self) -> bool {
        !self.promise_like.is_empty() && self.other.is_empty()
    }

    fn is_mixed(&self) -> bool {
        !self.promise_like.is_empty() && !self.other.is_empty()
    }
}

fn expand_return_alias_instance<'db>(
    db: &'db dyn ModuleDb,
    instance: InferredTypeInstance<'db>,
) -> Option<InferredTypeData<'db>> {
    let target = resolve_local_type_on_demand(db, instance.ty(db)).expand_structural_global(db);
    match target {
        InferredTypeData::Union(_) => Some(target),
        InferredTypeData::InstanceOf(alias) => {
            let declared_parameters = alias.type_parameters(db);
            let has_generic_parameters = declared_parameters
                .iter()
                .any(|parameter| parameter.is_generic_reference(db));
            if !has_generic_parameters {
                return Some(target);
            }
            let substitutions =
                substitutions_for_instance(db, target, instance.type_parameters(db), &[]);
            Some(apply_substitutions(db, alias.ty(db), &substitutions))
        }
        _ => None,
    }
}

enum ReturnAlternativesResult<'db> {
    Resolved(ReturnAlternatives<'db>),
    Empty,
    BudgetExhausted,
}

/// Flattens a function return type into its Promise-like and non-Promise
/// alternatives within a bounded step budget.
fn collect_return_alternatives<'db>(
    db: &'db dyn ModuleDb,
    ty: InferredTypeData<'db>,
) -> ReturnAlternativesResult<'db> {
    let mut promise_like = Vec::new();
    let mut other = Vec::new();
    let mut pending = Vec::from([ty]);
    let mut seen: Option<FxHashSet<InferredTypeData<'db>>> = None;
    let mut steps = 0;

    while let Some(current) = pending.pop() {
        if steps >= MAX_CALLABLE_UNWRAP_STEPS {
            return ReturnAlternativesResult::BudgetExhausted;
        }
        steps += 1;

        let resolved = resolve_local_type_on_demand(db, current).expand_structural_global(db);
        match resolved {
            InferredTypeData::Union(union) => {
                if !seen.get_or_insert_with(FxHashSet::default).insert(resolved) {
                    continue;
                }
                let members = union.types(db);
                if members.is_empty() {
                    return ReturnAlternativesResult::Empty;
                }
                pending.extend(members.iter().rev().copied());
            }
            _ => {
                if let Some(promise_alt) = classify_promise_like_type(db, resolved) {
                    if !promise_like.contains(&promise_alt) {
                        promise_like.push(promise_alt);
                    }
                } else if let InferredTypeData::InstanceOf(instance) = resolved
                    && let Some(expanded) = expand_return_alias_instance(db, instance)
                {
                    if !seen.get_or_insert_with(FxHashSet::default).insert(resolved) {
                        continue;
                    }
                    pending.push(expanded);
                } else if !other.contains(&resolved) {
                    other.push(resolved);
                }
            }
        }
    }

    if promise_like.is_empty() && other.is_empty() {
        return ReturnAlternativesResult::Empty;
    }

    ReturnAlternativesResult::Resolved(ReturnAlternatives {
        promise_like,
        other,
    })
}

fn is_all_promise_like_type<'db>(db: &'db dyn ModuleDb, ty: InferredTypeData<'db>) -> bool {
    if !may_contain_promise_like(ty) {
        return false;
    }

    let resolved = resolve_local_type_on_demand(db, ty).expand_structural_global(db);
    if classify_promise_like_type(db, resolved).is_some() {
        return true;
    }

    let mut pending = Vec::new();
    let mut seen = FxHashSet::default();
    match resolved {
        InferredTypeData::Union(union) => {
            let members = union.types(db);
            if members.is_empty() {
                return false;
            }
            seen.insert(resolved);
            pending.extend(members.iter().rev().copied());
        }
        InferredTypeData::InstanceOf(instance) => {
            let Some(expanded) = expand_return_alias_instance(db, instance) else {
                return false;
            };
            seen.insert(resolved);
            pending.push(expanded);
        }
        _ => return false,
    }

    let mut has_promise_like = false;
    let mut steps = 1;

    while let Some(current) = pending.pop() {
        if steps >= MAX_CALLABLE_UNWRAP_STEPS {
            return false;
        }
        steps += 1;

        let resolved = resolve_local_type_on_demand(db, current).expand_structural_global(db);
        match resolved {
            InferredTypeData::Union(union) => {
                if !seen.insert(resolved) {
                    continue;
                }
                let members = union.types(db);
                if members.is_empty() {
                    return false;
                }
                pending.extend(members.iter().rev().copied());
            }
            _ => {
                if classify_promise_like_type(db, resolved).is_some() {
                    has_promise_like = true;
                } else if let InferredTypeData::InstanceOf(instance) = resolved
                    && let Some(expanded) = expand_return_alias_instance(db, instance)
                {
                    if !seen.insert(resolved) {
                        continue;
                    }
                    pending.push(expanded);
                } else {
                    return false;
                }
            }
        }
    }

    has_promise_like
}

fn returns_promise_like<'db>(db: &'db dyn ModuleDb, function: InferredFunction<'db>) -> bool {
    let ReturnType::Type(ty) = function.return_type(db) else {
        return false;
    };
    is_all_promise_like_type(db, *ty)
}

fn promise_like_value_type<'db>(
    db: &'db dyn ModuleDb,
    instance: InferredTypeInstance<'db>,
) -> InferredTypeData<'db> {
    instance
        .type_parameters(db)
        .first()
        .copied()
        .unwrap_or(InferredTypeData::Unknown)
}

fn sync_alternative_accepts_promise_like<'db>(
    db: &'db dyn ModuleDb,
    param_other: InferredTypeData<'db>,
    arg_promise: PromiseLikeAlternative<'db>,
    arg_expanded: InferredTypeData<'db>,
) -> bool {
    let structural_param = match param_other {
        InferredTypeData::InstanceOf(instance) => {
            resolve_local_type_on_demand(db, instance.ty(db)).expand_canonical_global(db)
        }
        ty => ty.expand_canonical_global(db),
    };
    match structural_param {
        InferredTypeData::Interface(_) | InferredTypeData::Object(_) => {
            let Some(required_names) = required_structural_member_names(db, param_other) else {
                return true;
            };
            let arg_instance = arg_promise.original;
            required_names.iter().all(|name| {
                let Some(arg_member) = find_member_type_on_demand(db, arg_instance, name.text())
                    .or_else(|| find_member_type_on_demand(db, arg_expanded, name.text()))
                else {
                    return false;
                };
                let Some(param_member) = find_member_type_on_demand(db, param_other, name.text())
                else {
                    return true;
                };
                ArgumentTypeCompatibility::new(param_member, arg_member).may_match(db)
            })
        }
        _ => ArgumentTypeCompatibility::new(structural_param, arg_expanded).may_match(db),
    }
}

fn promise_like_alternative_compatible<'db>(
    db: &'db dyn ModuleDb,
    param_promise: PromiseLikeAlternative<'db>,
    arg_promise: PromiseLikeAlternative<'db>,
) -> bool {
    let kind_compatible = match param_promise.kind {
        PromiseLikeKind::Promise => arg_promise.kind == PromiseLikeKind::Promise,
        PromiseLikeKind::PromiseLike => true,
    };
    if !kind_compatible {
        return false;
    }

    if param_promise.is_derived
        && !ArgumentTypeCompatibility::new(param_promise.original, arg_promise.original)
            .may_match(db)
    {
        return false;
    }

    let param_inner = promise_like_value_type(db, param_promise.promise_instance);
    let arg_inner = promise_like_value_type(db, arg_promise.promise_instance);
    ArgumentTypeCompatibility::new(param_inner, arg_inner).may_match(db)
}

fn promise_like_matches_return_alternatives<'db>(
    db: &'db dyn ModuleDb,
    parameter_alternatives: &ReturnAlternatives<'db>,
    arg_promise: PromiseLikeAlternative<'db>,
) -> bool {
    if parameter_alternatives
        .promise_like
        .iter()
        .any(|&param_promise| promise_like_alternative_compatible(db, param_promise, arg_promise))
    {
        return true;
    }

    let arg_expanded = match arg_promise.original {
        InferredTypeData::InstanceOf(instance) => {
            resolve_local_type_on_demand(db, instance.ty(db)).expand_canonical_global(db)
        }
        ty => ty.expand_canonical_global(db),
    };
    parameter_alternatives.other.iter().any(|&param_other| {
        sync_alternative_accepts_promise_like(db, param_other, arg_promise, arg_expanded)
    })
}

fn non_promise_matches_return_alternatives<'db>(
    db: &'db dyn ModuleDb,
    parameter_alternatives: &ReturnAlternatives<'db>,
    arg_other: InferredTypeData<'db>,
) -> bool {
    if parameter_alternatives
        .other
        .iter()
        .any(|&param_other| ArgumentTypeCompatibility::new(param_other, arg_other).may_match(db))
    {
        return true;
    }

    let arg_is_class = matches!(arg_other, InferredTypeData::Class(_))
        || matches!(
            arg_other,
            InferredTypeData::InstanceOf(instance)
                if matches!(
                    resolve_local_type_on_demand(db, instance.ty(db)).expand_canonical_global(db),
                    InferredTypeData::Class(_)
                )
        );
    parameter_alternatives
        .promise_like
        .iter()
        .any(|&param_promise| {
            let param_expanded = match param_promise.original {
                InferredTypeData::InstanceOf(instance) => {
                    resolve_local_type_on_demand(db, instance.ty(db)).expand_canonical_global(db)
                }
                ty => ty.expand_canonical_global(db),
            };
            if arg_is_class && matches!(param_expanded, InferredTypeData::Interface(_)) {
                find_member_type_on_demand(db, arg_other, "then").is_some()
            } else {
                ArgumentTypeCompatibility::new(param_expanded, arg_other).may_match(db)
            }
        })
}

fn non_promise_matches_promise_like_alternative<'db>(
    db: &'db dyn ModuleDb,
    param_promise: PromiseLikeAlternative<'db>,
    arg_other: InferredTypeData<'db>,
) -> bool {
    if param_promise.kind != PromiseLikeKind::PromiseLike || param_promise.is_derived {
        return false;
    }
    let Some(arg_then) = find_member_type_on_demand(db, arg_other, "then") else {
        return false;
    };
    let param_expanded = match param_promise.original {
        InferredTypeData::InstanceOf(instance) => {
            resolve_local_type_on_demand(db, instance.ty(db)).expand_canonical_global(db)
        }
        ty => ty.expand_canonical_global(db),
    };
    if let Some(param_then) = find_member_type_on_demand(db, param_promise.original, "then")
        .or_else(|| find_member_type_on_demand(db, param_expanded, "then"))
    {
        ArgumentTypeCompatibility::new(param_then, arg_then).may_match(db)
    } else {
        matches!(arg_then, InferredTypeData::AnyKeyword)
            || resolve_callable_function_for_type(db, arg_then).is_some()
    }
}

/// Checks whether `argument_function`'s return alternatives are compatible with
/// a mixed sync/Promise-like parameter return union such as
/// `string | PromiseLike<number>` or `T | PromiseLike<T>`.
fn mixed_return_union_accepts_argument<'db>(
    db: &'db dyn ModuleDb,
    parameter_alternatives: &ReturnAlternatives<'db>,
    argument_function: InferredFunction<'db>,
) -> bool {
    let ReturnType::Type(argument_return_ty) = argument_function.return_type(db) else {
        return true;
    };
    let ReturnAlternativesResult::Resolved(argument_alternatives) =
        collect_return_alternatives(db, *argument_return_ty)
    else {
        return true;
    };

    argument_alternatives
        .promise_like
        .iter()
        .all(|&arg_promise| {
            promise_like_matches_return_alternatives(db, parameter_alternatives, arg_promise)
        })
        && argument_alternatives.other.iter().all(|&arg_other| {
            non_promise_matches_return_alternatives(db, parameter_alternatives, arg_other)
        })
}

fn all_promise_like_param_accepts_argument<'db>(
    db: &'db dyn ModuleDb,
    parameter_alternatives: &ReturnAlternatives<'db>,
    argument_function: InferredFunction<'db>,
) -> bool {
    let ReturnType::Type(argument_return_ty) = argument_function.return_type(db) else {
        return false;
    };
    if matches!(
        *argument_return_ty,
        InferredTypeData::AnyKeyword | InferredTypeData::NeverKeyword
    ) {
        return true;
    }
    let ReturnAlternativesResult::Resolved(argument_alternatives) =
        collect_return_alternatives(db, *argument_return_ty)
    else {
        return true;
    };
    if argument_alternatives
        .other
        .iter()
        .any(|ty| matches!(ty, InferredTypeData::AnyKeyword))
    {
        return true;
    }
    if argument_alternatives.other.iter().any(|&ty| {
        !matches!(ty, InferredTypeData::NeverKeyword)
            && !parameter_alternatives
                .promise_like
                .iter()
                .any(|&param_promise| {
                    non_promise_matches_promise_like_alternative(db, param_promise, ty)
                })
    }) {
        return false;
    }
    argument_alternatives
        .promise_like
        .iter()
        .all(|&arg_promise| {
            promise_like_matches_return_alternatives(db, parameter_alternatives, arg_promise)
        })
}

fn single_promise_like_param_accepts_argument<'db>(
    db: &'db dyn ModuleDb,
    param_promise: PromiseLikeAlternative<'db>,
    argument_function: InferredFunction<'db>,
) -> bool {
    let ReturnType::Type(argument_return_ty) = argument_function.return_type(db) else {
        return false;
    };
    if matches!(
        *argument_return_ty,
        InferredTypeData::AnyKeyword | InferredTypeData::NeverKeyword
    ) {
        return true;
    }
    let resolved_arg =
        resolve_local_type_on_demand(db, *argument_return_ty).expand_structural_global(db);
    if matches!(
        resolved_arg,
        InferredTypeData::AnyKeyword | InferredTypeData::NeverKeyword
    ) {
        return true;
    }
    if let Some(arg_promise) = classify_promise_like_type(db, resolved_arg) {
        return promise_like_alternative_compatible(db, param_promise, arg_promise);
    }
    if !matches!(
        resolved_arg,
        InferredTypeData::Union(_) | InferredTypeData::InstanceOf(_)
    ) {
        return non_promise_matches_promise_like_alternative(db, param_promise, resolved_arg);
    }

    let parameter_alternatives = ReturnAlternatives {
        promise_like: Vec::from([param_promise]),
        other: Vec::new(),
    };
    all_promise_like_param_accepts_argument(db, &parameter_alternatives, argument_function)
}

fn callback_return_types_compatible<'db>(
    db: &'db dyn ModuleDb,
    parameter_function: InferredFunction<'db>,
    argument_function: InferredFunction<'db>,
) -> bool {
    let ReturnType::Type(parameter_return_ty) = parameter_function.return_type(db) else {
        return !returns_promise_like(db, argument_function);
    };
    let parameter_return_ty = *parameter_return_ty;

    if matches!(
        parameter_return_ty,
        InferredTypeData::VoidKeyword
            | InferredTypeData::AnyKeyword
            | InferredTypeData::Unknown
            | InferredTypeData::UnknownKeyword
    ) {
        return true;
    }
    if !may_contain_promise_like(parameter_return_ty) {
        return !returns_promise_like(db, argument_function);
    }

    let resolved_param =
        resolve_local_type_on_demand(db, parameter_return_ty).expand_structural_global(db);
    if matches!(
        resolved_param,
        InferredTypeData::VoidKeyword
            | InferredTypeData::AnyKeyword
            | InferredTypeData::Unknown
            | InferredTypeData::UnknownKeyword
    ) {
        return true;
    }
    if !matches!(
        resolved_param,
        InferredTypeData::Union(_)
            | InferredTypeData::InstanceOf(_)
            | InferredTypeData::Class(_)
            | InferredTypeData::Interface(_)
    ) {
        return !returns_promise_like(db, argument_function);
    }
    if !matches!(resolved_param, InferredTypeData::Union(_)) {
        if let Some(param_promise) = classify_promise_like_type(db, resolved_param) {
            return single_promise_like_param_accepts_argument(
                db,
                param_promise,
                argument_function,
            );
        }
        let is_expandable_alias = matches!(
            resolved_param,
            InferredTypeData::InstanceOf(instance)
                if expand_return_alias_instance(db, instance).is_some()
        );
        if !is_expandable_alias {
            return !returns_promise_like(db, argument_function);
        }
    }

    let parameter_alternatives = match collect_return_alternatives(db, resolved_param) {
        ReturnAlternativesResult::Resolved(alternatives) => alternatives,
        ReturnAlternativesResult::BudgetExhausted => return true,
        ReturnAlternativesResult::Empty => return !returns_promise_like(db, argument_function),
    };

    if parameter_alternatives.other.iter().any(|ty| {
        matches!(
            ty,
            InferredTypeData::AnyKeyword
                | InferredTypeData::Unknown
                | InferredTypeData::UnknownKeyword
        )
    }) {
        return true;
    }

    if parameter_alternatives.is_mixed() {
        return mixed_return_union_accepts_argument(db, &parameter_alternatives, argument_function);
    }

    if parameter_alternatives.is_all_promise_like() {
        return all_promise_like_param_accepts_argument(
            db,
            &parameter_alternatives,
            argument_function,
        );
    }

    !returns_promise_like(db, argument_function)
}

/// A directional relation between an expected parameter type and an actual argument type.
///
/// Union and intersection decomposition depend on which side contains the
/// compound type, so callers must preserve this ordering.
#[derive(Clone, Copy)]
struct ArgumentTypeCompatibility<'db> {
    const_inference: bool,
    parameter_ty: InferredTypeData<'db>,
    argument_ty: InferredTypeData<'db>,
}

impl<'db> ArgumentTypeCompatibility<'db> {
    fn new(parameter_ty: InferredTypeData<'db>, argument_ty: InferredTypeData<'db>) -> Self {
        Self {
            const_inference: false,
            parameter_ty,
            argument_ty,
        }
    }

    /// Returns whether `argument_ty` remains viable for `parameter_ty` during
    /// overload selection.
    ///
    /// Unsupported relations and work-budget exhaustion remain viable.
    /// Callable types must also agree on whether they return a Promise, unless
    /// the parameter discards its return value by declaring `void`.
    fn is_satisfied(self, db: &'db dyn ModuleDb) -> bool {
        if !self.may_match(db) {
            return false;
        }

        let Some(parameter_function) = resolve_callable_function_for_type(db, self.parameter_ty)
        else {
            return true;
        };
        let Some(argument_function) = resolve_callable_function_for_type(db, self.argument_ty)
        else {
            return true;
        };
        callback_return_types_compatible(db, parameter_function, argument_function)
    }

    fn with_types(
        self,
        parameter_ty: InferredTypeData<'db>,
        argument_ty: InferredTypeData<'db>,
    ) -> Self {
        Self {
            const_inference: self.const_inference,
            parameter_ty,
            argument_ty,
        }
    }

    /// Returns whether an argument may satisfy a parameter during overload search.
    ///
    /// The check rejects only type relationships that this inference layer can
    /// prove incompatible. Unknown and unsupported shapes remain viable so a
    /// partial type model does not discard an otherwise usable overload. Budget
    /// exhaustion also keeps the overload viable.
    fn may_match(self, db: &'db dyn ModuleDb) -> bool {
        let (mut requirements, root) = ArgumentMatchRequirements::new(self);
        let mut pending = Vec::from([Some(root)]);
        let mut remaining_steps = MAX_ARGUMENT_MATCH_STEPS;

        while let Some(requirement_id) = pending.pop() {
            let Some(requirement_id) = requirement_id else {
                return true;
            };
            if remaining_steps == 0 {
                return true;
            }
            remaining_steps -= 1;

            let requirement = requirements.get(requirement_id);
            let compatibility = requirement.compatibility;
            let continuation = requirement.next;

            if compatibility.parameter_ty == compatibility.argument_ty {
                pending.push(continuation);
                continue;
            }

            // Resolving aliases here keeps them off the work budget. Spending
            // one iteration per alias would let a long chain exhaust the loop,
            // and exhaustion leaves every overload viable.
            let compatibility = compatibility.with_types(
                resolve_local_type_on_demand(db, compatibility.parameter_ty),
                resolve_local_type_on_demand(db, compatibility.argument_ty),
            );
            if compatibility.parameter_ty == compatibility.argument_ty {
                pending.push(continuation);
                continue;
            }

            if let (InferredTypeData::Literal(parameter), InferredTypeData::Literal(argument)) =
                (compatibility.parameter_ty, compatibility.argument_ty)
                && !matches!(parameter.literal(db), InferredLiteral::Object(_))
                && !matches!(argument.literal(db), InferredLiteral::Object(_))
            {
                continue;
            }

            let compatibility = compatibility.with_types(
                literal_base_type(db, compatibility.parameter_ty)
                    .unwrap_or(compatibility.parameter_ty),
                literal_base_type(db, compatibility.argument_ty)
                    .unwrap_or(compatibility.argument_ty),
            );

            if compatibility.parameter_ty == compatibility.argument_ty {
                pending.push(continuation);
                continue;
            }

            compatibility
                .action(db)
                .schedule(continuation, &mut requirements, &mut pending);
        }

        false
    }

    /// Decomposes a nontrivial relation into conjunctive or alternative requirements.
    fn action(self, db: &'db dyn ModuleDb) -> ArgumentMatchAction<'db> {
        match (self.parameter_ty, self.argument_ty) {
            (InferredTypeData::Generic(generic), arg_ty) => {
                generic
                    .constraint(db)
                    .map_or(ArgumentMatchAction::Match, |constraint| {
                        ArgumentMatchAction::All(Vec::from([self.with_types(constraint, arg_ty)]))
                    })
            }
            (
                InferredTypeData::AnyKeyword
                | InferredTypeData::Unknown
                | InferredTypeData::UnknownKeyword
                | InferredTypeData::ThisKeyword,
                _,
            )
            | (
                _,
                InferredTypeData::AnyKeyword
                | InferredTypeData::Unknown
                | InferredTypeData::UnknownKeyword
                | InferredTypeData::Generic(_)
                | InferredTypeData::ThisKeyword
                | InferredTypeData::NeverKeyword,
            ) => ArgumentMatchAction::Match,
            (InferredTypeData::NeverKeyword, _) => ArgumentMatchAction::Mismatch,
            (InferredTypeData::Local(parameter), _) => {
                match self.argument_extends_local_parameter(db, parameter) {
                    Some(true) => ArgumentMatchAction::Match,
                    Some(false) => ArgumentMatchAction::Mismatch,
                    None => ArgumentMatchAction::Match,
                }
            }
            (_, InferredTypeData::Local(argument)) => {
                match self.local_argument_extends_parameter(db, argument) {
                    Some(true) => ArgumentMatchAction::Match,
                    Some(false) => ArgumentMatchAction::Mismatch,
                    None => ArgumentMatchAction::Match,
                }
            }
            (InferredTypeData::Class(_), InferredTypeData::Class(_)) => {
                if self.argument_extends_parameter(db) {
                    ArgumentMatchAction::Match
                } else {
                    ArgumentMatchAction::Mismatch
                }
            }
            (InferredTypeData::Union(union), arg_ty) => ArgumentMatchAction::Any(
                union
                    .types(db)
                    .iter()
                    .map(|parameter_ty| self.with_types(*parameter_ty, arg_ty))
                    .collect(),
            ),
            (parameter_ty, InferredTypeData::Union(union)) => ArgumentMatchAction::All(
                union
                    .types(db)
                    .iter()
                    .map(|arg_ty| self.with_types(parameter_ty, *arg_ty))
                    .collect(),
            ),
            (InferredTypeData::Intersection(intersection), arg_ty) => ArgumentMatchAction::All(
                intersection
                    .types(db)
                    .iter()
                    .map(|parameter_ty| self.with_types(*parameter_ty, arg_ty))
                    .collect(),
            ),
            (parameter_ty, InferredTypeData::Intersection(intersection)) => {
                ArgumentMatchAction::Any(
                    intersection
                        .types(db)
                        .iter()
                        .map(|arg_ty| self.with_types(parameter_ty, *arg_ty))
                        .collect(),
                )
            }
            (InferredTypeData::TypeOperator(parameter), arg_ty)
                if self.const_inference
                    && parameter.operator(db) == biome_js_type_info::TypeOperator::Readonly =>
            {
                let arg_ty = match arg_ty {
                    InferredTypeData::TypeOperator(argument)
                        if argument.operator(db) == biome_js_type_info::TypeOperator::Readonly =>
                    {
                        argument.ty(db)
                    }
                    ty => ty,
                };
                ArgumentMatchAction::All(Vec::from([self.with_types(parameter.ty(db), arg_ty)]))
            }
            (parameter_ty, InferredTypeData::TypeOperator(argument))
                if self.const_inference
                    && argument.operator(db) == biome_js_type_info::TypeOperator::Readonly =>
            {
                // Const candidates must not satisfy mutable array requirements,
                // including requirements reached through unions or object members.
                let mutable_array = matches!(parameter_ty, InferredTypeData::Tuple(_))
                    || parameter_ty.is_array_class(db)
                    || matches!(parameter_ty, InferredTypeData::InstanceOf(instance) if instance.ty(db).is_array_class(db));
                if mutable_array {
                    ArgumentMatchAction::Mismatch
                } else {
                    ArgumentMatchAction::All(Vec::from([
                        self.with_types(parameter_ty, argument.ty(db))
                    ]))
                }
            }
            (InferredTypeData::InstanceOf(parameter), InferredTypeData::InstanceOf(argument)) => {
                let mut pairs = Vec::from([self.with_types(parameter.ty(db), argument.ty(db))]);
                pairs.extend(
                    parameter
                        .type_parameters(db)
                        .iter()
                        .zip(argument.type_parameters(db))
                        .map(|(parameter_ty, arg_ty)| self.with_types(*parameter_ty, *arg_ty)),
                );
                ArgumentMatchAction::All(pairs)
            }
            (InferredTypeData::InstanceOf(parameter), arg_ty) => {
                ArgumentMatchAction::All(Vec::from([self.with_types(parameter.ty(db), arg_ty)]))
            }
            (parameter_ty, InferredTypeData::InstanceOf(argument)) => ArgumentMatchAction::All(
                Vec::from([self.with_types(parameter_ty, argument.ty(db))]),
            ),
            (InferredTypeData::MergedReference(reference), arg_ty) => ArgumentMatchAction::Any(
                merged_reference_targets(db, reference)
                    .into_iter()
                    .map(|parameter_ty| self.with_types(parameter_ty, arg_ty))
                    .collect(),
            ),
            (parameter_ty, InferredTypeData::MergedReference(reference)) => {
                ArgumentMatchAction::Any(
                    merged_reference_targets(db, reference)
                        .into_iter()
                        .map(|arg_ty| self.with_types(parameter_ty, arg_ty))
                        .collect(),
                )
            }
            (InferredTypeData::TypeofType(parameter), arg_ty) => {
                ArgumentMatchAction::All(Vec::from([self.with_types(parameter.ty(db), arg_ty)]))
            }
            (parameter_ty, InferredTypeData::TypeofType(argument)) => ArgumentMatchAction::All(
                Vec::from([self.with_types(parameter_ty, argument.ty(db))]),
            ),
            (InferredTypeData::TypeofValue(parameter), arg_ty) => {
                ArgumentMatchAction::All(Vec::from([self.with_types(parameter.ty(db), arg_ty)]))
            }
            (parameter_ty, InferredTypeData::TypeofValue(argument)) => ArgumentMatchAction::All(
                Vec::from([self.with_types(parameter_ty, argument.ty(db))]),
            ),
            (
                InferredTypeData::Interface(_) | InferredTypeData::Object(_),
                InferredTypeData::Interface(_)
                | InferredTypeData::Object(_)
                | InferredTypeData::Literal(_),
            ) => self.structural_object_action(db),
            (
                InferredTypeData::BigInt
                | InferredTypeData::Boolean
                | InferredTypeData::Null
                | InferredTypeData::Number
                | InferredTypeData::String
                | InferredTypeData::Symbol
                | InferredTypeData::Undefined
                | InferredTypeData::VoidKeyword,
                InferredTypeData::BigInt
                | InferredTypeData::Boolean
                | InferredTypeData::Null
                | InferredTypeData::Number
                | InferredTypeData::String
                | InferredTypeData::Symbol
                | InferredTypeData::Undefined
                | InferredTypeData::VoidKeyword,
            ) => ArgumentMatchAction::Mismatch,
            (
                InferredTypeData::Conditional
                | InferredTypeData::Global
                | InferredTypeData::GlobalType(_)
                | InferredTypeData::GlobalLocal(_)
                | InferredTypeData::Literal(_)
                | InferredTypeData::ObjectKeyword
                | InferredTypeData::TypeOperator(_)
                | InferredTypeData::IndexedAccess(_)
                | InferredTypeData::MappedType(_)
                | InferredTypeData::Extends(_)
                | InferredTypeData::TypeofExpression(_),
                _,
            )
            | (
                _,
                InferredTypeData::Conditional
                | InferredTypeData::Global
                | InferredTypeData::GlobalType(_)
                | InferredTypeData::GlobalLocal(_)
                | InferredTypeData::Literal(_)
                | InferredTypeData::ObjectKeyword
                | InferredTypeData::TypeOperator(_)
                | InferredTypeData::IndexedAccess(_)
                | InferredTypeData::MappedType(_)
                | InferredTypeData::Extends(_)
                | InferredTypeData::TypeofExpression(_),
            )
            | (
                InferredTypeData::Class(_)
                | InferredTypeData::Constructor(_)
                | InferredTypeData::Function(_)
                | InferredTypeData::Interface(_)
                | InferredTypeData::Module(_)
                | InferredTypeData::Namespace(_)
                | InferredTypeData::Object(_)
                | InferredTypeData::Tuple(_),
                InferredTypeData::Class(_)
                | InferredTypeData::Constructor(_)
                | InferredTypeData::Function(_)
                | InferredTypeData::Interface(_)
                | InferredTypeData::Module(_)
                | InferredTypeData::Namespace(_)
                | InferredTypeData::Object(_)
                | InferredTypeData::Tuple(_),
            ) => ArgumentMatchAction::Match,
            (
                InferredTypeData::Class(_)
                | InferredTypeData::Constructor(_)
                | InferredTypeData::Function(_)
                | InferredTypeData::Interface(_)
                | InferredTypeData::Module(_)
                | InferredTypeData::Namespace(_)
                | InferredTypeData::Object(_)
                | InferredTypeData::Tuple(_),
                InferredTypeData::BigInt
                | InferredTypeData::Boolean
                | InferredTypeData::Null
                | InferredTypeData::Number
                | InferredTypeData::String
                | InferredTypeData::Symbol
                | InferredTypeData::Undefined
                | InferredTypeData::VoidKeyword,
            )
            | (
                InferredTypeData::BigInt
                | InferredTypeData::Boolean
                | InferredTypeData::Null
                | InferredTypeData::Number
                | InferredTypeData::String
                | InferredTypeData::Symbol
                | InferredTypeData::Undefined
                | InferredTypeData::VoidKeyword,
                InferredTypeData::Class(_)
                | InferredTypeData::Constructor(_)
                | InferredTypeData::Function(_)
                | InferredTypeData::Interface(_)
                | InferredTypeData::Module(_)
                | InferredTypeData::Namespace(_)
                | InferredTypeData::Object(_)
                | InferredTypeData::Tuple(_),
            ) => ArgumentMatchAction::Mismatch,
        }
    }

    /// Turns an object relation into one requirement per member the parameter
    /// requires.
    ///
    /// A parameter whose required members cannot be listed matches, because
    /// nothing about the argument can be disproved. An empty list of
    /// requirements also matches: the parameter asks for nothing.
    ///
    /// A required member missing from the argument rejects the relation only
    /// when the argument lists every member it has. An object literal whose
    /// spread inference could not expand, or a type carrying an index
    /// signature, may hold the name without saying so, so its absence proves
    /// nothing and the relation stays viable.
    ///
    /// A member the parameter declares but that cannot be looked up is skipped
    /// instead of becoming a requirement no argument could meet.
    ///
    /// Here the first overload is rejected because `{}` lists every member it
    /// has and `initial` is not among them, so the call returns `boolean`:
    ///
    /// ```ts
    /// declare function query(options: { initial: string }): { isPending: false };
    /// declare function query(options: { initial?: string }): { isPending: boolean };
    ///
    /// const { isPending } = query({});
    /// ```
    fn structural_object_action(self, db: &'db dyn ModuleDb) -> ArgumentMatchAction<'db> {
        let Some(required_names) = required_structural_member_names(db, self.parameter_ty) else {
            return ArgumentMatchAction::Match;
        };
        let argument_lists_every_member = lists_every_member(db, self.argument_ty);
        let mut requirements = Vec::with_capacity(required_names.len());
        for name in required_names {
            let Some(parameter_member) =
                find_member_type_on_demand(db, self.parameter_ty, name.text())
            else {
                continue;
            };
            match find_member_type_on_demand(db, self.argument_ty, name.text()) {
                Some(argument_member) => {
                    requirements.push(self.with_types(parameter_member, argument_member));
                }
                None if argument_lists_every_member => return ArgumentMatchAction::Mismatch,
                None => {}
            }
        }
        ArgumentMatchAction::All(requirements)
    }

    fn argument_extends_local_parameter(
        self,
        db: &'db dyn ModuleDb,
        parameter: InferredLocalTypeHandle<'db>,
    ) -> Option<bool> {
        let argument_ty = self.argument_ty;
        let parameter_ty = InferredTypeData::Local(parameter);
        if argument_ty == parameter_ty {
            return Some(true);
        }
        let mut seen = FxHashSet::default();
        let mut pending = Vec::from([argument_ty]);
        let mut resolved_known_type = false;

        for _ in 0..MAX_LOCAL_EXTENDS_STEPS {
            let Some(ty) = pending.pop() else {
                return resolved_known_type.then_some(false);
            };
            if ty == parameter_ty {
                return Some(true);
            }
            if !seen.insert(ty) {
                continue;
            }

            match ty {
                InferredTypeData::Class(class) => {
                    resolved_known_type = true;
                    if class.name(db).as_ref().is_some_and(|argument_name| {
                        raw_local_class_name_matches(db, parameter, argument_name.text())
                    }) {
                        return Some(true);
                    }
                    if let Some(extends) = class.extends(db) {
                        pending.push(extends);
                    }
                }
                InferredTypeData::InstanceOf(instance) => pending.push(instance.ty(db)),
                InferredTypeData::Local(local) => {
                    if local == parameter {
                        return Some(true);
                    }
                    resolved_known_type = true;
                    if let Some(extends) = raw_local_class_extends(db, local) {
                        pending.push(InferredTypeData::Local(extends));
                    }
                }
                InferredTypeData::BigInt
                | InferredTypeData::Boolean
                | InferredTypeData::Null
                | InferredTypeData::Number
                | InferredTypeData::String
                | InferredTypeData::Symbol
                | InferredTypeData::Undefined
                | InferredTypeData::VoidKeyword => return Some(false),
                _ => {}
            }
        }

        None
    }

    fn local_argument_extends_parameter(
        self,
        db: &'db dyn ModuleDb,
        argument: InferredLocalTypeHandle<'db>,
    ) -> Option<bool> {
        let parameter_ty = self.parameter_ty;
        match parameter_ty {
            InferredTypeData::Class(parameter) => {
                let parameter_name = parameter.name(db).as_ref()?.text();
                Some(raw_local_extends_class_name(db, argument, parameter_name))
            }
            InferredTypeData::BigInt
            | InferredTypeData::Boolean
            | InferredTypeData::Null
            | InferredTypeData::Number
            | InferredTypeData::String
            | InferredTypeData::Symbol
            | InferredTypeData::Undefined
            | InferredTypeData::VoidKeyword => Some(false),
            _ => None,
        }
    }

    fn argument_extends_parameter(self, db: &'db dyn ModuleDb) -> bool {
        let argument_ty = self.argument_ty;
        let parameter_ty = self.parameter_ty;
        if argument_ty == parameter_ty {
            return true;
        }

        let mut seen = FxHashSet::default();
        let mut pending = Vec::from([argument_ty]);

        for _ in 0..MAX_LOCAL_EXTENDS_STEPS {
            let Some(ty) = pending.pop() else {
                return false;
            };
            if ty == parameter_ty {
                return true;
            }
            if !seen.insert(ty) {
                continue;
            }

            match ty {
                InferredTypeData::Class(class) => {
                    if let Some(extends) = class.extends(db) {
                        pending.push(extends);
                    }
                }
                InferredTypeData::InstanceOf(instance) => pending.push(instance.ty(db)),
                InferredTypeData::Local(local) => {
                    if let InferredTypeData::Class(parameter) = parameter_ty
                        && let Some(parameter_name) = parameter.name(db).as_ref()
                        && raw_local_extends_class_name(db, local, parameter_name.text())
                    {
                        return true;
                    }
                }
                _ => {}
            }
        }

        false
    }
}

/// Lists the names a value must carry to be usable as `ty`, in declaration
/// order.
///
/// Optional and static members are left out because neither has to be present
/// on a value. Inherited names are included: an interface's `extends` clauses
/// and an object's prototype are traversed as well.
///
/// The result is `None` when `ty` is not a shape whose members can be listed,
/// or when the traversal exceeds its work limit. Both mean the requirements are
/// unknown, not that there are none.
fn required_structural_member_names<'db>(
    db: &'db dyn ModuleDb,
    ty: InferredTypeData<'db>,
) -> Option<Vec<Text>> {
    let mut names = Vec::new();
    let mut collected_names = FxHashSet::default();
    let mut seen_types = FxHashSet::default();
    let mut pending = Vec::from([ty]);

    for _ in 0..MAX_STRUCTURAL_MEMBER_STEPS {
        let Some(ty) = pending.pop() else {
            return Some(names);
        };
        let ty = resolve_local_type_on_demand(db, ty);
        if !seen_types.insert(ty) {
            continue;
        }

        let members = match ty {
            InferredTypeData::Interface(interface) => {
                pending.extend(interface.extends(db).iter().copied());
                interface.members(db)
            }
            InferredTypeData::InstanceOf(instance) => {
                pending.push(instance.ty(db));
                continue;
            }
            InferredTypeData::Object(object) => {
                if let Some(prototype) = object.prototype(db) {
                    pending.push(prototype);
                }
                object.members(db)
            }
            _ => return None,
        };

        for member in members {
            if member.kind.is_optional() || member.kind.is_static() {
                continue;
            }
            if let Some(name) = member.kind.name()
                && collected_names.insert(name.clone())
            {
                names.push(name);
            }
        }
    }

    None
}

/// Returns whether the members of `ty` can be enumerated in full.
///
/// A missing name proves that a value of this type lacks the name only when
/// this returns `true`. Three things make the answer `false`: an object literal
/// that inference could only model in part, such as one built with a spread; a
/// member keyed by anything other than a fixed name, which can answer a lookup
/// for any name; and a shape this traversal does not support, including a type
/// alias that could not be resolved. Exhausting the work limit also answers
/// `false`, since the unvisited part may hold either.
fn lists_every_member<'db>(db: &'db dyn ModuleDb, ty: InferredTypeData<'db>) -> bool {
    let mut seen_types = FxHashSet::default();
    let mut pending = Vec::from([ty]);

    for _ in 0..MAX_STRUCTURAL_MEMBER_STEPS {
        let Some(ty) = pending.pop() else {
            return true;
        };
        let ty = resolve_local_type_on_demand(db, ty);
        if !seen_types.insert(ty) {
            continue;
        }

        let members = match ty {
            InferredTypeData::Interface(interface) => {
                pending.extend(interface.extends(db).iter().copied());
                interface.members(db)
            }
            InferredTypeData::InstanceOf(instance) => {
                pending.push(instance.ty(db));
                continue;
            }
            InferredTypeData::Object(object) => {
                if object.has_unknown_members(db) {
                    return false;
                }
                if let Some(prototype) = object.prototype(db) {
                    pending.push(prototype);
                }
                object.members(db)
            }
            InferredTypeData::Literal(literal) => match literal.literal(db) {
                InferredLiteral::Object(members) => members,
                _ => return false,
            },
            _ => return false,
        };

        // A call signature carries no name to look up, but every other nameless
        // member is keyed by a computed value or an index signature and can
        // stand in for any name.
        if members
            .iter()
            .any(|member| member.kind.name().is_none() && !member.kind.is_call_signature())
        {
            return false;
        }
    }

    false
}

fn raw_local_extends_class_name<'db>(
    db: &'db dyn ModuleDb,
    local: InferredLocalTypeHandle<'db>,
    parameter_name: &str,
) -> bool {
    let mut seen = FxHashSet::default();
    let mut pending = Vec::from([local]);

    for _ in 0..MAX_LOCAL_EXTENDS_STEPS {
        let Some(local) = pending.pop() else {
            return false;
        };
        if !seen.insert(local) {
            continue;
        }

        if raw_local_class_name_matches(db, local, parameter_name) {
            return true;
        }
        if let Some(extends) = raw_local_class_extends(db, local) {
            pending.push(extends);
        }
    }

    false
}

fn raw_local_class_name_matches<'db>(
    db: &'db dyn ModuleDb,
    local: InferredLocalTypeHandle<'db>,
    expected_name: &str,
) -> bool {
    let module_key = local.module(db);
    let Some(current) = module_for_key(db, module_key) else {
        return false;
    };
    let ModuleInfoKind::Js(js_info) = current.kind(db) else {
        return false;
    };
    let Some(RawTypeData::Class(class)) = js_info.raw_types.get(local.type_id(db).index()) else {
        return false;
    };
    class
        .name
        .as_ref()
        .is_some_and(|name| name.text() == expected_name)
}

fn raw_local_class_extends<'db>(
    db: &'db dyn ModuleDb,
    local: InferredLocalTypeHandle<'db>,
) -> Option<InferredLocalTypeHandle<'db>> {
    let module_key = local.module(db);
    let current = module_for_key(db, module_key)?;
    let ModuleInfoKind::Js(js_info) = current.kind(db) else {
        return None;
    };
    let RawTypeData::Class(class) = js_info.raw_types.get(local.type_id(db).index())? else {
        return None;
    };
    local_handle_from_reference(db, module_key, class.extends.as_ref()?)
}

fn local_handle_from_reference<'db>(
    db: &'db dyn ModuleDb,
    module_key: InferredModuleKey,
    reference: &TypeReference,
) -> Option<InferredLocalTypeHandle<'db>> {
    let TypeReference::Resolved(resolved) = reference else {
        return None;
    };
    if resolved.level() != TypeResolverLevel::Thin {
        return None;
    }

    Some(InferredLocalTypeHandle::new(
        db,
        module_key,
        InferredLocalTypeId::new(resolved.index()),
    ))
}

fn literal_base_type<'db>(
    db: &'db dyn ModuleDb,
    ty: InferredTypeData<'db>,
) -> Option<InferredTypeData<'db>> {
    let InferredTypeData::Literal(literal) = ty else {
        return None;
    };

    match literal.literal(db) {
        InferredLiteral::BigInt(_) => Some(InferredTypeData::BigInt),
        InferredLiteral::Boolean(_) => Some(InferredTypeData::Boolean),
        InferredLiteral::Number(_) => Some(InferredTypeData::Number),
        InferredLiteral::String(_) | InferredLiteral::Template(_) => Some(InferredTypeData::String),
        InferredLiteral::Object(_) | InferredLiteral::RegExp(_) => None,
    }
}

fn infer_function_return_type<'db>(
    db: &'db dyn ModuleDb,
    function: InferredFunction<'db>,
    args: &[ResolvedCallArgument<'db>],
) -> Option<InferredTypeData<'db>> {
    match function.return_type(db) {
        ReturnType::Type(ty) => {
            Some(infer_generic_return_type(db, function, *ty, args).expand_structural_global(db))
        }
        ReturnType::Predicate(_) | ReturnType::Asserts(_) => Some(InferredTypeData::Boolean),
    }
}

/// Substitutes generic references in a function's return type.
///
/// A direct generic parameter is inferred from its argument. A generic in a
/// callback return type is inferred from the callback's return type. An
/// unbound parameter uses its declared default. Defaults are processed in
/// declaration order, so a default may refer to an earlier parameter.
/// Parameters with no inferred value or default remain generic. A failed type
/// transformation returns `Unknown`.
///
/// In this example, `value` is `number` because `T` is inferred from the
/// callback's return type.
///
/// ```ts
/// declare function produce<T>(callback: () => T): T;
/// const value = produce(() => 1);
/// ```
///
/// In this example, both tuple elements are `string`. `T` uses its default,
/// then the default for `U` resolves through `T`.
///
/// ```ts
/// declare function defaults<T = string, U = T>(): [T, U];
/// const value = defaults();
/// ```
fn infer_generic_return_type<'db>(
    db: &'db dyn ModuleDb,
    function: InferredFunction<'db>,
    mut return_ty: InferredTypeData<'db>,
    args: &[ResolvedCallArgument<'db>],
) -> InferredTypeData<'db> {
    let mut substitutions: Vec<InferredTypeSubstitution<'db>> = Vec::new();
    for (index, parameter) in function.parameters(db).iter().enumerate() {
        let parameter_ty = parameter.ty();
        let const_parameter = matches!(parameter_ty, InferredTypeData::Generic(generic) if generic.is_const(db))
            || matches!(parameter_ty, InferredTypeData::InstanceOf(instance) if matches!(instance.ty(db), InferredTypeData::Generic(generic) if generic.is_const(db)));
        let arg = if parameter.is_rest() && const_parameter {
            let remaining = args.get(index..).unwrap_or_default();
            let tuple = |const_inference| {
                InferredTypeData::Tuple(InferredTuple::new(
                    db,
                    remaining
                        .iter()
                        .map(|arg| InferredTupleElementType {
                            name: None,
                            ty: if const_inference {
                                match arg {
                                    ResolvedCallArgument::ConstArgument { const_ty, .. } => {
                                        *const_ty
                                    }
                                    _ => arg.ty(),
                                }
                            } else {
                                arg.ty()
                            },
                            is_optional: matches!(arg, ResolvedCallArgument::Optional(_)),
                            is_rest: matches!(arg, ResolvedCallArgument::Spread(_)),
                        })
                        .collect::<Box<[_]>>(),
                    false,
                ))
            };
            ResolvedCallArgument::ConstArgument {
                ty: tuple(false),
                const_ty: InferredTypeData::TypeOperator(
                    biome_js_type_info::interned_types::InternedTypeOperatorType::new(
                        db,
                        tuple(true),
                        biome_js_type_info::TypeOperator::Readonly,
                    ),
                ),
            }
            .for_parameter(db, parameter_ty)
        } else if let Some(arg) = args.get(index) {
            arg.for_parameter(db, parameter_ty)
        } else {
            continue;
        };
        if parameter_ty.is_generic_reference(db) {
            let substitution = InferredTypeSubstitution {
                generic: parameter_ty,
                replacement: arg,
            };
            let TypeTransformResult::Transformed(substituted) =
                return_ty.substitute_type(db, substitution)
            else {
                return InferredTypeData::Unknown;
            };
            return_ty = substituted;
            substitutions.push(substitution);
            continue;
        }

        let Some(parameter_function) = resolve_callable_function_for_type(db, parameter_ty) else {
            continue;
        };
        let ReturnType::Type(parameter_return_ty) = parameter_function.return_type(db) else {
            continue;
        };
        let Some(argument_function) = resolve_callable_function_for_type(db, arg) else {
            continue;
        };
        let ReturnType::Type(argument_return_ty) = argument_function.return_type(db) else {
            continue;
        };

        let Some(callback_substitutions) =
            collect_callback_return_replacements(db, *parameter_return_ty, *argument_return_ty)
        else {
            return InferredTypeData::Unknown;
        };
        for substitution in callback_substitutions {
            let TypeTransformResult::Transformed(substituted) =
                return_ty.substitute_type(db, substitution)
            else {
                return InferredTypeData::Unknown;
            };
            return_ty = substituted;
            substitutions.push(substitution);
        }
    }

    for type_parameter in function.type_parameters(db) {
        let Some(type_parameter) = substitutions
            .iter()
            .try_fold(*type_parameter, |ty, substitution| {
                ty.substitute_type(db, *substitution).map_or(None, Some)
            })
        else {
            return InferredTypeData::Unknown;
        };
        let (generic, alternate) = match type_parameter {
            InferredTypeData::Generic(generic) => (
                Some(generic),
                Some(InferredTypeData::instance_of(
                    db,
                    type_parameter,
                    Box::default(),
                )),
            ),
            InferredTypeData::InstanceOf(instance) => match instance.ty(db) {
                ty @ InferredTypeData::Generic(generic) => (Some(generic), Some(ty)),
                _ => (None, None),
            },
            _ => (None, None),
        };
        if substitutions.iter().any(|substitution| {
            substitution.generic == type_parameter || alternate == Some(substitution.generic)
        }) {
            continue;
        }
        if let Some(default) = generic.and_then(|generic| generic.default(db)) {
            let Some(replacement) = substitutions.iter().try_fold(default, |ty, substitution| {
                ty.substitute_type(db, *substitution).map_or(None, Some)
            }) else {
                return InferredTypeData::Unknown;
            };
            let substitution = InferredTypeSubstitution {
                generic: type_parameter,
                replacement,
            };
            let TypeTransformResult::Transformed(substituted) =
                return_ty.substitute_type(db, substitution)
            else {
                return InferredTypeData::Unknown;
            };
            return_ty = substituted;
            substitutions.push(substitution);
            if let Some(alternate) = alternate
                && alternate != type_parameter
            {
                let substitution = InferredTypeSubstitution {
                    generic: alternate,
                    replacement,
                };
                let TypeTransformResult::Transformed(substituted) =
                    return_ty.substitute_type(db, substitution)
                else {
                    return InferredTypeData::Unknown;
                };
                return_ty = substituted;
                substitutions.push(substitution);
            }
        }
    }

    return_ty
}

/// Determines the value produced by a callback with a generic return type.
///
/// When a callback may return either `T` or `Promise<T>` / `PromiseLike<T>`, a
/// Promise-like result uses its inner value. In this example, `value` is
/// `number` rather than `Promise<number>`.
///
/// ```ts
/// declare function unwrap<T>(callback: () => T | PromiseLike<T>): T;
/// const value = unwrap(async () => 1);
/// ```
fn unwrap_generic_reference<'db>(
    db: &'db dyn ModuleDb,
    ty: InferredTypeData<'db>,
) -> Option<InferredTypeData<'db>> {
    match ty {
        InferredTypeData::Generic(_) => Some(ty),
        InferredTypeData::InstanceOf(instance)
            if matches!(instance.ty(db), InferredTypeData::Generic(_)) =>
        {
            Some(instance.ty(db))
        }
        _ => None,
    }
}

fn same_generic_reference<'db>(
    db: &'db dyn ModuleDb,
    left: InferredTypeData<'db>,
    right: InferredTypeData<'db>,
) -> bool {
    left == right
        || matches!(
            (
                unwrap_generic_reference(db, left),
                unwrap_generic_reference(db, right),
            ),
            (Some(left), Some(right)) if left == right
        )
}

fn combine_generic_replacements<'db>(
    db: &'db dyn ModuleDb,
    replacements: Vec<InferredTypeSubstitution<'db>>,
) -> Vec<InferredTypeSubstitution<'db>> {
    let mut grouped: Vec<(InferredTypeData<'db>, Vec<InferredTypeData<'db>>)> = Vec::new();
    for substitution in replacements {
        if let Some((_, values)) = grouped
            .iter_mut()
            .find(|(generic, _)| *generic == substitution.generic)
        {
            values.push(substitution.replacement);
        } else {
            grouped.push((substitution.generic, Vec::from([substitution.replacement])));
        }
    }

    grouped
        .into_iter()
        .map(|(generic, values)| InferredTypeSubstitution {
            generic,
            replacement: if values.len() == 1 {
                values[0]
            } else {
                InferredTypeData::union_from_types(db, values)
            },
        })
        .collect()
}

pub(in crate::db) fn collect_callback_return_replacements<'db>(
    db: &'db dyn ModuleDb,
    parameter_return_ty: InferredTypeData<'db>,
    argument_return_ty: InferredTypeData<'db>,
) -> Option<Vec<InferredTypeSubstitution<'db>>> {
    let parameter_members: &[InferredTypeData<'db>] = match parameter_return_ty {
        InferredTypeData::Union(union) => {
            let members = union.types(db);
            if !members
                .iter()
                .any(|ty| matches!(ty, InferredTypeData::InstanceOf(_)))
            {
                return parameter_return_ty.collect_generic_replacements(db, argument_return_ty);
            }
            members
        }
        InferredTypeData::InstanceOf(instance)
            if is_promise_or_promise_like_target(db, instance.ty(db)) =>
        {
            std::slice::from_ref(&parameter_return_ty)
        }
        _ => return parameter_return_ty.collect_generic_replacements(db, argument_return_ty),
    };

    let promise_wrapped_generic = parameter_members
        .iter()
        .copied()
        .find(|ty| ty.is_generic_reference(db))
        .filter(|generic| {
            parameter_members.iter().any(|ty| {
                matches!(
                    ty,
                    InferredTypeData::InstanceOf(instance)
                        if is_promise_or_promise_like_target(db, instance.ty(db))
                            && instance
                                .type_parameters(db)
                                .iter()
                                .any(|param| same_generic_reference(db, *param, *generic))
                )
            })
        });

    if promise_wrapped_generic.is_none() && !may_contain_promise_like(argument_return_ty) {
        return parameter_return_ty.collect_generic_replacements(db, argument_return_ty);
    }

    if let ReturnAlternativesResult::Resolved(argument_alternatives) =
        collect_return_alternatives(db, argument_return_ty)
    {
        let mut collected = Vec::new();
        let mut matched_all = true;

        for &arg_promise in &argument_alternatives.promise_like {
            let arg_promise_ty = InferredTypeData::InstanceOf(arg_promise.promise_instance);
            let mut matched = false;
            for &parameter in parameter_members {
                let InferredTypeData::InstanceOf(parameter_instance) = parameter else {
                    continue;
                };
                if !promise_like_target_accepts_kind(
                    db,
                    parameter_instance.ty(db),
                    arg_promise.kind,
                ) {
                    continue;
                }
                let replacements = parameter.collect_generic_replacements(db, arg_promise_ty)?;
                if !replacements.is_empty() {
                    collected.extend(replacements);
                    matched = true;
                    break;
                }
            }
            if !matched {
                if let Some(generic) = promise_wrapped_generic {
                    collected.push(InferredTypeSubstitution {
                        generic,
                        replacement: arg_promise.original,
                    });
                    matched = true;
                } else if parameter_members.iter().any(|&parameter| {
                    !parameter.is_generic_reference(db)
                        && ArgumentTypeCompatibility::new(parameter, arg_promise.original)
                            .may_match(db)
                }) {
                    matched = true;
                }
            }
            if !matched {
                matched_all = false;
            }
        }

        for &arg_other in &argument_alternatives.other {
            let mut matched = false;
            if let InferredTypeData::InstanceOf(arg_instance) = arg_other {
                for &parameter in parameter_members {
                    let InferredTypeData::InstanceOf(parameter_instance) = parameter else {
                        continue;
                    };
                    if parameter_instance.ty(db) == arg_instance.ty(db) {
                        let replacements = parameter.collect_generic_replacements(db, arg_other)?;
                        if !replacements.is_empty() {
                            collected.extend(replacements);
                            matched = true;
                            break;
                        }
                    }
                }
            }
            if !matched {
                if let Some(generic) = promise_wrapped_generic {
                    collected.push(InferredTypeSubstitution {
                        generic,
                        replacement: arg_other,
                    });
                    matched = true;
                } else if parameter_members.iter().any(|&parameter| {
                    !parameter.is_generic_reference(db)
                        && ArgumentTypeCompatibility::new(parameter, arg_other).may_match(db)
                }) {
                    matched = true;
                }
            }
            if !matched {
                matched_all = false;
            }
        }

        if matched_all && !collected.is_empty() {
            return Some(combine_generic_replacements(db, collected));
        }
    }

    if let Some(generic) = promise_wrapped_generic {
        return Some(Vec::from([InferredTypeSubstitution {
            generic,
            replacement: argument_return_ty,
        }]));
    }

    parameter_return_ty.collect_generic_replacements(db, argument_return_ty)
}

enum TupleInstanceResolution<'db> {
    Tuple(InferredTuple<'db>),
    NotTuple,
    Indeterminate,
}

#[derive(Clone, Copy, Debug)]
enum ExpandedTupleElement<'db> {
    Required(InferredTypeData<'db>),
    Optional(InferredTypeData<'db>),
    Spread(InferredTypeData<'db>),
}

enum TupleExpansionItem<'db> {
    Type {
        ty: InferredTypeData<'db>,
        remaining_steps: usize,
    },
    Exit(InferredTypeData<'db>),
    Element(ExpandedTupleElement<'db>),
}

/// One entry in an argument sequence after tuple spreads are expanded.
#[derive(Clone, Copy, Debug)]
pub(in crate::db) enum ResolvedCallArgument<'db> {
    /// A required argument that consumes one parameter position.
    Argument(InferredTypeData<'db>),
    /// An inline literal with a separate candidate for const generic inference.
    ConstArgument {
        ty: InferredTypeData<'db>,
        const_ty: InferredTypeData<'db>,
    },
    /// An argument that may be absent and consumes at most one position.
    Optional(InferredTypeData<'db>),
    /// An argument that may consume zero or more parameter positions.
    Spread(InferredTypeData<'db>),
}

impl<'db> ResolvedCallArgument<'db> {
    fn accepts_zero(self) -> bool {
        !matches!(self, Self::Argument(_) | Self::ConstArgument { .. })
    }

    fn is_spread(self) -> bool {
        matches!(self, Self::Spread(_))
    }

    pub(in crate::db) fn ty(self) -> InferredTypeData<'db> {
        match self {
            Self::Argument(ty) | Self::Optional(ty) | Self::Spread(ty) => ty,
            Self::ConstArgument { ty, .. } => ty,
        }
    }

    fn matches_parameter(self, db: &'db dyn ModuleDb, parameter: InferredTypeData<'db>) -> bool {
        if ArgumentTypeCompatibility::new(parameter, self.ty()).is_satisfied(db) {
            return true;
        }
        let is_const = matches!(parameter, InferredTypeData::Generic(generic) if generic.is_const(db))
            || matches!(parameter, InferredTypeData::InstanceOf(instance) if matches!(instance.ty(db), InferredTypeData::Generic(generic) if generic.is_const(db)));
        if is_const && let Self::ConstArgument { const_ty, .. } = self {
            return ArgumentTypeCompatibility {
                const_inference: true,
                parameter_ty: parameter,
                argument_ty: const_ty,
            }
            .is_satisfied(db);
        }
        false
    }

    pub(in crate::db) fn for_parameter(
        self,
        db: &'db dyn ModuleDb,
        parameter: InferredTypeData<'db>,
    ) -> InferredTypeData<'db> {
        let generic = match parameter {
            InferredTypeData::Generic(generic) => Some(generic),
            InferredTypeData::InstanceOf(instance) => match instance.ty(db) {
                InferredTypeData::Generic(generic) => Some(generic),
                _ => None,
            },
            _ => None,
        };
        if let Some(generic) = generic
            && generic.is_const(db)
            && let Self::ConstArgument { const_ty, .. } = self
        {
            if let Some(constraint) = generic.constraint(db) {
                let constraint = resolve_local_type_on_demand(db, constraint);
                if !(ArgumentTypeCompatibility {
                    const_inference: true,
                    parameter_ty: constraint,
                    argument_ty: const_ty,
                })
                .is_satisfied(db)
                {
                    return constraint;
                }
            }
            return const_ty;
        }
        self.ty()
    }
}

#[derive(Clone, Copy, Debug)]
enum ResolvedParameter<'db> {
    Required(InferredTypeData<'db>),
    Optional(InferredTypeData<'db>),
    Spread(InferredTypeData<'db>),
}

impl<'db> ResolvedParameter<'db> {
    fn accepts_zero(self) -> bool {
        !matches!(self, Self::Required(_))
    }

    fn is_spread(self) -> bool {
        matches!(self, Self::Spread(_))
    }

    fn ty(self) -> InferredTypeData<'db> {
        match self {
            Self::Required(ty) | Self::Optional(ty) | Self::Spread(ty) => ty,
        }
    }
}

/// Positional parameters after formal tuple rests are expanded.
///
/// Entries retain whether they consume exactly one, at most one, or any number
/// of argument positions.
#[derive(Debug)]
struct ResolvedParameters<'db>(Vec<ResolvedParameter<'db>>);

impl<'db> ResolvedParameters<'db> {
    /// Returns parameters for a constructor signature.
    fn from_constructor_signature(
        db: &'db dyn ModuleDb,
        ty: InferredTypeData<'db>,
    ) -> Option<Self> {
        match ty.expand_canonical_global(db) {
            InferredTypeData::Constructor(constructor) => {
                Some(Self::from_constructor(db, constructor))
            }
            _ => None,
        }
    }

    fn from_function(db: &'db dyn ModuleDb, function: InferredFunction<'db>) -> Self {
        let parameters = function.parameters(db);
        let mut resolved = Self::with_capacity(parameters.len());
        for parameter in parameters {
            resolved.push_parameter(db, parameter);
        }
        resolved
    }

    fn from_constructor(db: &'db dyn ModuleDb, constructor: InferredConstructor<'db>) -> Self {
        let parameters = constructor.parameters(db);
        let mut resolved = Self::with_capacity(parameters.len());
        for parameter in parameters {
            resolved.push_parameter(db, &parameter.parameter);
        }
        resolved
    }

    fn with_capacity(capacity: usize) -> Self {
        Self(Vec::with_capacity(capacity))
    }

    fn push_parameter(
        &mut self,
        db: &'db dyn ModuleDb,
        parameter: &InferredFunctionParameter<'db>,
    ) {
        if parameter.is_rest() {
            self.push_rest_parameter(db, parameter.ty());
        } else if parameter.is_optional() {
            self.0.push(ResolvedParameter::Optional(parameter.ty()));
        } else {
            self.0.push(ResolvedParameter::Required(parameter.ty()));
        }
    }

    fn push_rest_parameter(&mut self, db: &'db dyn ModuleDb, ty: InferredTypeData<'db>) {
        let expanded = expanded_tuple_sequence(db, ty);
        self.0
            .extend(expanded.into_iter().map(|element| match element {
                ExpandedTupleElement::Required(ty) => ResolvedParameter::Required(ty),
                ExpandedTupleElement::Optional(ty) => ResolvedParameter::Optional(ty),
                ExpandedTupleElement::Spread(ty) => {
                    ResolvedParameter::Spread(spread_element_type(db, ty))
                }
            }));
    }

    fn as_slice(&self) -> &[ResolvedParameter<'db>] {
        &self.0
    }
}

type ArgumentTypeInference<'db> = fn(
    &'db dyn ModuleDb,
    InferredTypeData<'db>,
    &[ResolvedCallArgument<'db>],
    usize,
) -> Option<InferredTypeData<'db>>;

enum ArgumentTypeItem<'db> {
    Type(InferredTypeData<'db>),
    CollectUnion(usize),
}

#[derive(Clone, Copy, Default, Eq, Hash, PartialEq)]
struct ArgumentSequenceState {
    parameter_index: usize,
    argument_index: usize,
    matched_parameter_index: Option<usize>,
}

impl ArgumentSequenceState {
    fn new_matched_parameter(mut self) -> Self {
        self.matched_parameter_index = Some(self.parameter_index);
        self
    }

    fn next_parameter(mut self) -> Self {
        self.parameter_index += 1;
        self
    }

    fn next_argument(mut self) -> Self {
        self.argument_index += 1;
        self
    }
}

#[derive(Clone, Copy)]
struct ArgumentMatchRequirementId(usize);

#[derive(Clone, Copy)]
struct ArgumentMatchRequirement<'db> {
    compatibility: ArgumentTypeCompatibility<'db>,
    next: Option<ArgumentMatchRequirementId>,
}

/// Arena of immutable compatibility-requirement nodes.
///
/// Node IDs remain valid for the lifetime of a search because nodes are never
/// removed.
struct ArgumentMatchRequirements<'db>(Vec<ArgumentMatchRequirement<'db>>);

impl<'db> ArgumentMatchRequirements<'db> {
    fn new(compatibility: ArgumentTypeCompatibility<'db>) -> (Self, ArgumentMatchRequirementId) {
        let mut requirements = Self(Vec::new());
        let root = requirements.prepend(None, compatibility);
        (requirements, root)
    }

    fn get(&self, id: ArgumentMatchRequirementId) -> ArgumentMatchRequirement<'db> {
        self.0[id.0]
    }

    fn prepend(
        &mut self,
        next: Option<ArgumentMatchRequirementId>,
        compatibility: ArgumentTypeCompatibility<'db>,
    ) -> ArgumentMatchRequirementId {
        let id = ArgumentMatchRequirementId(self.0.len());
        self.0.push(ArgumentMatchRequirement {
            compatibility,
            next,
        });
        id
    }

    fn prepend_all(
        &mut self,
        mut next: Option<ArgumentMatchRequirementId>,
        compatibilities: impl IntoIterator<Item = ArgumentTypeCompatibility<'db>>,
    ) -> Option<ArgumentMatchRequirementId> {
        for compatibility in compatibilities {
            next = Some(self.prepend(next, compatibility));
        }
        next
    }
}

/// Boolean requirements produced by decomposing one compatibility relation.
///
/// `All` is a conjunction and `Any` is a disjunction. `Match` resumes the
/// current conjunction, while `Mismatch` abandons its branch.
enum ArgumentMatchAction<'db> {
    Match,
    Mismatch,
    All(Vec<ArgumentTypeCompatibility<'db>>),
    Any(Vec<ArgumentTypeCompatibility<'db>>),
}

impl<'db> ArgumentMatchAction<'db> {
    fn schedule(
        self,
        continuation: Option<ArgumentMatchRequirementId>,
        requirements: &mut ArgumentMatchRequirements<'db>,
        pending: &mut Vec<Option<ArgumentMatchRequirementId>>,
    ) {
        match self {
            Self::Match => pending.push(continuation),
            Self::Mismatch => {}
            Self::All(compatibilities) => {
                pending.push(requirements.prepend_all(continuation, compatibilities));
            }
            Self::Any(compatibilities) => {
                // Requirement nodes are immutable, so every alternative can
                // share the same continuation.
                for compatibility in compatibilities.into_iter().rev() {
                    pending.push(Some(requirements.prepend(continuation, compatibility)));
                }
            }
        }
    }
}

// #endregion
