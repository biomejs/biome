//! On-demand type lookup queries.
//!
//! Each tracked query resolves one expression, binding, or local-type entry
//! from a module's raw inference tables. Member and callable lookups use the
//! same local-handle resolution path, allowing callers to inspect one type
//! without resolving every type collected for the module.

use super::{
    BindingTypeInput, BindingTypeWithImportBudgetInput, ExpressionTypeInput, FlowSubjectRootInput,
    FlowSubjectTypeInput, LocalTypeInput, LocalTypeWithImportBudgetInput, PropertyInput,
    TypeSubstitutionInput, substitute_types,
};
use crate::ModuleDb;
use crate::db::type_inference::{
    ImportResolution, MemberSelection, ResolutionCtx,
    find_member_type_on_demand as find_member_type_impl,
    find_value_member_type_on_demand as find_value_member_type_impl, flow_binding_baseline,
    flow_expression_type, flow_subject_states, flow_subject_type, resolve_local_type_on_demand,
    resolve_local_with, substitutions_for_instance,
};
use crate::js_module_info::flow::FlowNodeId;
use crate::module_graph::ModuleInfoKind;
use crate::type_inference::profiling::{
    TypeInferenceProfileOrigin, TypeInferenceQueryKind, execute_query,
};
use biome_js_type_info::{InferredType, TypeId, interned_types::TypeData as InferredTypeData};

pub(crate) type SemanticLookup<'db> = (InferredTypeData<'db>, Option<TypeSubstitutionInput<'db>>);

// #region LOOKUP QUERIES

/// Infers the type collected for one expression.
///
/// Returns `None` when the module does not support inference or the expression
/// was not collected. An inference cycle returns `Unknown`.
///
/// Requesting the `promise` expression in the expression statement infers
/// `Promise<number>`.
///
/// ```ts
/// const promise = Promise.resolve(1);
/// promise;
/// ```
#[salsa::tracked(returns(copy), cycle_result=infer_expression_type_cycle_result)]
pub fn infer_expression_type<'db>(
    db: &'db dyn ModuleDb,
    input: ExpressionTypeInput<'db>,
) -> Option<InferredTypeData<'db>> {
    let module = input.module(db);
    let expression = input.expression(db);
    execute_query(
        TypeInferenceQueryKind::Lookups,
        TypeInferenceProfileOrigin::exact(module, expression),
        "infer_expression_type",
        || infer_expression_type_impl(db, input, false).map(|(ty, _)| ty),
    )
}

/// Resolves an expression while retaining handles for declared receivers.
/// Structural consumers never populate this cache.
#[salsa::tracked(returns(copy), cycle_result=semantic_expression_cycle_result)]
pub(crate) fn infer_semantic_expression_type<'db>(
    db: &'db dyn ModuleDb,
    input: ExpressionTypeInput<'db>,
) -> Option<SemanticLookup<'db>> {
    execute_query(
        TypeInferenceQueryKind::Lookups,
        TypeInferenceProfileOrigin::exact(input.module(db), input.expression(db)),
        "infer_semantic_expression_type",
        || infer_expression_type_impl(db, input, true),
    )
}

#[salsa::tracked(returns(copy), cycle_result=infer_expression_type_cycle_result)]
fn infer_flow_expression_type_impl<'db>(
    db: &'db dyn ModuleDb,
    input: ExpressionTypeInput<'db>,
) -> Option<InferredTypeData<'db>> {
    let module = input.module(db);
    let expression = input.expression(db);
    execute_query(
        TypeInferenceQueryKind::Lookups,
        TypeInferenceProfileOrigin::exact(module, expression),
        "infer_flow_expression_type_impl",
        || {
            let ModuleInfoKind::Js(info) = module.kind(db) else {
                return None;
            };
            if !info.infer_types || !info.raw_expressions.contains_key(&expression) {
                return None;
            }
            flow_expression_type(db, module, info, expression)
        },
    )
}

/// Resolves the type that flow refinement starts from, shared by every read of
/// a binding.
///
/// Returns `None` when the module does not support inference, the binding has
/// no collected type, or no supported runtime test can change its type. The
/// last case applies when the type contains `any` or an undetermined
/// (`Unknown`) member, because either one absorbs the whole union and narrowing
/// leaves both unchanged; TypeScript's `unknown` can still narrow.
///
/// `Unknown` means the type exceeds the refinement budget or a query cycle
/// passes through this lookup; a relevant test then produces an `Unknown`
/// override.
#[salsa::tracked(returns(copy), cycle_result=infer_flow_binding_baseline_cycle_result)]
pub(crate) fn infer_flow_binding_baseline<'db>(
    db: &'db dyn ModuleDb,
    input: BindingTypeInput<'db>,
) -> Option<InferredTypeData<'db>> {
    let module = input.module(db);
    let range = input.range(db);
    execute_query(
        TypeInferenceQueryKind::Lookups,
        TypeInferenceProfileOrigin::exact(module, range),
        "infer_flow_binding_baseline",
        || {
            let ModuleInfoKind::Js(info) = module.kind(db) else {
                return None;
            };
            if !info.infer_types {
                return None;
            }
            flow_binding_baseline(db, module, info, range)
        },
    )
}

/// Solves one subject at every point where an execution root reads it, so
/// reads at different points share one walk over the root's flow.
///
/// The key carries the type that narrowing starts from, so reads share the
/// walk only when they start from the same type.
///
/// Returns each read point that collection recorded for the subject, sorted
/// by point, with the subject's type there. The type is `never` at a read
/// that no path reaches.
///
/// Returns `None` for an unavailable root, a subject that the root never
/// reads, a subject whose type no test can change or whose starting type is
/// `Unknown`, and when the shared walk exceeds the flow work limit or passes
/// through a query cycle. [`infer_flow_subject_type`] then solves each point
/// on its own, so no read loses precision to the shared limit.
#[salsa::tracked(returns(as_deref), cycle_result=infer_flow_subject_states_cycle_result)]
pub(crate) fn infer_flow_subject_states<'db>(
    db: &'db dyn ModuleDb,
    input: FlowSubjectRootInput<'db>,
) -> Option<Box<[(FlowNodeId, InferredTypeData<'db>)]>> {
    let module = input.module(db);
    execute_query(
        TypeInferenceQueryKind::Lookups,
        flow_subject_origin(db, input),
        "infer_flow_subject_states",
        || {
            let ModuleInfoKind::Js(info) = module.kind(db) else {
                return None;
            };
            if !info.infer_types {
                return None;
            }
            flow_subject_states(db, module, info, input)
        },
    )
}

/// Narrows one subject at a collected flow point, shared by its reads there
/// that start from the same type.
///
/// Takes the subject's type at the point from [`infer_flow_subject_states`],
/// or solves the point on its own when that query has no result.
///
/// Returns `None` for unavailable roots or points, a subject whose type no
/// test can change, or an unchanged type. A starting type of `Unknown`, cycles,
/// and incomplete flow evaluation return an `Unknown` override rather than
/// allowing the raw lookup to take over.
#[salsa::tracked(returns(copy), cycle_result=infer_flow_subject_type_cycle_result)]
pub(crate) fn infer_flow_subject_type<'db>(
    db: &'db dyn ModuleDb,
    input: FlowSubjectTypeInput<'db>,
) -> Option<InferredTypeData<'db>> {
    let states = input.states(db);
    let module = states.module(db);
    execute_query(
        TypeInferenceQueryKind::Lookups,
        flow_subject_origin(db, states),
        "infer_flow_subject_type",
        || {
            let ModuleInfoKind::Js(info) = module.kind(db) else {
                return None;
            };
            if !info.infer_types {
                return None;
            }
            flow_subject_type(db, module, info, input)
        },
    )
}

/// Attributes the flow queries of a subject to the declaration of the
/// variable that its path starts at, or to the whole module for a path on
/// `this` and when collection has no such subject.
fn flow_subject_origin(
    db: &dyn ModuleDb,
    input: FlowSubjectRootInput<'_>,
) -> TypeInferenceProfileOrigin {
    let module = input.module(db);
    let ModuleInfoKind::Js(info) = module.kind(db) else {
        return TypeInferenceProfileOrigin::document(module);
    };
    match info
        .flow
        .root(input.root(db))
        .and_then(|root| root.subject_binding(input.subject(db)))
    {
        Some(range) => TypeInferenceProfileOrigin::exact(module, range),
        None => TypeInferenceProfileOrigin::document(module),
    }
}

/// Infers the type collected for one binding range.
///
/// Returns `None` when the module does not support inference or the range has
/// no collected binding. An inference cycle returns `Unknown`.
///
/// Requesting the declaration binding for `value` infers the numeric literal
/// type `1`.
///
/// ```ts
/// const value = 1;
/// ```
#[salsa::tracked(returns(copy), cycle_result=infer_binding_type_cycle_result)]
pub fn infer_binding_type<'db>(
    db: &'db dyn ModuleDb,
    input: BindingTypeInput<'db>,
) -> Option<InferredTypeData<'db>> {
    let module = input.module(db);
    let range = input.range(db);
    execute_query(
        TypeInferenceQueryKind::Lookups,
        TypeInferenceProfileOrigin::exact(module, range),
        "infer_binding_type",
        || {
            infer_binding_type_impl(db, input, ImportResolution::on_demand(), false)
                .map(|(ty, _)| ty)
        },
    )
}

/// Infers one entry from a module's local type table.
///
/// Returns `None` when the module does not support inference or the ID is out
/// of bounds. An inference cycle returns `Unknown`.
///
/// Requesting the local type for `Value` infers an interface with a `field`
/// member of type `string`.
///
/// ```ts
/// interface Value {
///     field: string;
/// }
/// ```
#[salsa::tracked(returns(copy), cycle_result=infer_local_type_cycle_result)]
pub fn infer_local_type<'db>(
    db: &'db dyn ModuleDb,
    input: LocalTypeInput<'db>,
) -> Option<InferredTypeData<'db>> {
    let module = input.module(db);
    execute_query(
        TypeInferenceQueryKind::Lookups,
        TypeInferenceProfileOrigin::document(module),
        "infer_local_type",
        || infer_local_type_impl(db, input, ImportResolution::on_demand(), false),
    )
}

#[salsa::tracked(returns(copy), cycle_result=infer_binding_type_with_import_budget_cycle_result)]
pub(crate) fn infer_binding_type_with_import_budget<'db>(
    db: &'db dyn ModuleDb,
    input: BindingTypeWithImportBudgetInput<'db>,
) -> Option<InferredTypeData<'db>> {
    let lookup = input.lookup(db);
    let remaining = input.remaining(db);
    execute_query(
        TypeInferenceQueryKind::Lookups,
        TypeInferenceProfileOrigin::exact(lookup.module(db), lookup.range(db)),
        "infer_binding_type_with_import_budget",
        || {
            infer_binding_type_impl(db, lookup, ImportResolution::OnDemand { remaining }, false)
                .map(|(ty, _)| ty)
        },
    )
}

#[salsa::tracked(returns(copy), cycle_result=infer_local_type_with_import_budget_cycle_result)]
pub(crate) fn infer_local_type_with_import_budget<'db>(
    db: &'db dyn ModuleDb,
    input: LocalTypeWithImportBudgetInput<'db>,
) -> Option<InferredTypeData<'db>> {
    let lookup = input.lookup(db);
    let remaining = input.remaining(db);
    execute_query(
        TypeInferenceQueryKind::Lookups,
        TypeInferenceProfileOrigin::document(lookup.module(db)),
        "infer_local_type_with_import_budget",
        || infer_local_type_impl(db, lookup, ImportResolution::OnDemand { remaining }, false),
    )
}

/// Resolves a declaration body without discarding nested source handles.
#[salsa::tracked(returns(copy), cycle_result=infer_local_type_cycle_result)]
pub(crate) fn infer_semantic_local_type<'db>(
    db: &'db dyn ModuleDb,
    input: LocalTypeInput<'db>,
) -> Option<InferredTypeData<'db>> {
    execute_query(
        TypeInferenceQueryKind::Lookups,
        TypeInferenceProfileOrigin::document(input.module(db)),
        "infer_semantic_local_type",
        || infer_local_type_impl(db, input, ImportResolution::on_demand(), true),
    )
}

/// Carries the import depth budget across source-preserving binding lookups.
#[salsa::tracked(returns(copy), cycle_result=semantic_binding_cycle_result)]
pub(crate) fn infer_semantic_import_type<'db>(
    db: &'db dyn ModuleDb,
    input: BindingTypeWithImportBudgetInput<'db>,
) -> Option<SemanticLookup<'db>> {
    let lookup = input.lookup(db);
    let remaining = input.remaining(db);
    execute_query(
        TypeInferenceQueryKind::Lookups,
        TypeInferenceProfileOrigin::exact(lookup.module(db), lookup.range(db)),
        "infer_semantic_import_type",
        || infer_binding_type_impl(db, lookup, ImportResolution::OnDemand { remaining }, true),
    )
}

/// Selects the instantiated property type and its source candidates together.
/// Missing properties return `None`. An unsupported or unevaluated branch
/// marks the selection incomplete even when other branches supply a type.
/// No syntax tree or symbol handle is stored in the query result.
#[salsa::tracked]
pub(crate) fn select_property<'db>(
    db: &'db dyn ModuleDb,
    input: PropertyInput<'db>,
) -> Option<(InferredTypeData<'db>, MemberSelection<'db>)> {
    let module = input.module(db);
    execute_query(
        TypeInferenceQueryKind::Lookups,
        TypeInferenceProfileOrigin::document(module),
        "select_property",
        || {
            let info = module.kind(db).as_js_module_info()?;
            let mut ctx = ResolutionCtx::new(db, module, info, ImportResolution::on_demand());
            ctx.retain_declarations = true;
            let mut selection = MemberSelection {
                inherited: input.captured(db),
                ..Default::default()
            };
            let ty =
                ctx.resolve_member(input.receiver(db), input.name(db), Some(&mut selection))?;
            Some((ty, selection))
        },
    )
}

fn infer_expression_type_impl<'db>(
    db: &'db dyn ModuleDb,
    input: ExpressionTypeInput<'db>,
    retain_declarations: bool,
) -> Option<SemanticLookup<'db>> {
    let module = input.module(db);
    let expression = input.expression(db);
    let ModuleInfoKind::Js(js_info) = module.kind(db) else {
        return None;
    };
    if !js_info.infer_types {
        return None;
    }

    let reference = js_info.raw_expressions.get(&expression)?;
    if let Some(ty) = infer_flow_expression_type(db, input) {
        return Some((ty, None));
    }
    let mut ctx = ResolutionCtx::new(db, module, js_info, ImportResolution::on_demand());
    ctx.retain_declarations = retain_declarations;
    let ty = ctx.resolve(reference);
    Some((ty, ctx.expression_capture(reference)))
}

fn infer_binding_type_impl<'db>(
    db: &'db dyn ModuleDb,
    input: BindingTypeInput<'db>,
    import_resolution: ImportResolution<'_>,
    retain_declarations: bool,
) -> Option<SemanticLookup<'db>> {
    let module = input.module(db);
    let range = input.range(db);
    let ModuleInfoKind::Js(js_info) = module.kind(db) else {
        return None;
    };
    if !js_info.infer_types {
        return None;
    }

    let reference = js_info.raw_binding_types.get(&range)?.clone();
    let mut ctx = ResolutionCtx::new(db, module, js_info, import_resolution);
    ctx.retain_declarations = retain_declarations;
    let ty = ctx.resolve(&reference);
    // Build a declaration graph only when the selected lookup crosses an
    // import cycle. Local and acyclic lookups stay on the ordinary tracked
    // query path.
    if ctx.encountered_inference_cycle() {
        Some((ctx.resolve_root_binding(range), None))
    } else {
        Some((ty, ctx.expression_capture(&reference)))
    }
}

fn infer_local_type_impl<'db>(
    db: &'db dyn ModuleDb,
    input: LocalTypeInput<'db>,
    import_resolution: ImportResolution<'_>,
    retain_declarations: bool,
) -> Option<InferredTypeData<'db>> {
    let module = input.module(db);
    let ModuleInfoKind::Js(js_info) = module.kind(db) else {
        return None;
    };
    let type_id = input.type_id(db);
    if !js_info.infer_types || type_id.index() >= js_info.raw_types.len() {
        return None;
    }

    let type_id = TypeId::new(type_id.index());
    let mut ctx = ResolutionCtx::new(db, module, js_info, import_resolution);
    ctx.retain_declarations = retain_declarations;
    let ty = ctx.resolve_raw_type_id(type_id);
    // The initial pass preserves the cheaper lookup path. A cycle activates a
    // root retry that can distinguish an import cycle from a dependency cycle.
    Some(if ctx.encountered_inference_cycle() {
        ctx.resolve_root_declaration(type_id)
    } else {
        ty
    })
}

// #endregion

// #region CYCLE RESULTS

fn semantic_binding_cycle_result<'db>(
    _db: &'db dyn ModuleDb,
    _id: salsa::Id,
    _input: BindingTypeWithImportBudgetInput<'db>,
) -> Option<SemanticLookup<'db>> {
    Some((InferredTypeData::Unknown, None))
}

fn semantic_expression_cycle_result<'db>(
    _db: &'db dyn ModuleDb,
    _id: salsa::Id,
    _input: ExpressionTypeInput<'db>,
) -> Option<SemanticLookup<'db>> {
    Some((InferredTypeData::Unknown, None))
}

fn infer_expression_type_cycle_result<'db>(
    _db: &'db dyn ModuleDb,
    _id: salsa::Id,
    _input: ExpressionTypeInput<'db>,
) -> Option<InferredTypeData<'db>> {
    Some(InferredTypeData::Unknown)
}

fn infer_flow_binding_baseline_cycle_result<'db>(
    _db: &'db dyn ModuleDb,
    _id: salsa::Id,
    _input: BindingTypeInput<'db>,
) -> Option<InferredTypeData<'db>> {
    Some(InferredTypeData::Unknown)
}

fn infer_flow_subject_states_cycle_result<'db>(
    _db: &'db dyn ModuleDb,
    _id: salsa::Id,
    _input: FlowSubjectRootInput<'db>,
) -> Option<Box<[(FlowNodeId, InferredTypeData<'db>)]>> {
    None
}

fn infer_flow_subject_type_cycle_result<'db>(
    _db: &'db dyn ModuleDb,
    _id: salsa::Id,
    _input: FlowSubjectTypeInput<'db>,
) -> Option<InferredTypeData<'db>> {
    Some(InferredTypeData::Unknown)
}

fn infer_binding_type_cycle_result<'db>(
    _db: &'db dyn ModuleDb,
    _id: salsa::Id,
    _input: BindingTypeInput<'db>,
) -> Option<InferredTypeData<'db>> {
    Some(InferredTypeData::Unknown)
}

fn infer_local_type_cycle_result<'db>(
    _db: &'db dyn ModuleDb,
    _id: salsa::Id,
    _input: LocalTypeInput<'db>,
) -> Option<InferredTypeData<'db>> {
    Some(InferredTypeData::Unknown)
}

fn infer_binding_type_with_import_budget_cycle_result<'db>(
    _db: &'db dyn ModuleDb,
    _id: salsa::Id,
    _input: BindingTypeWithImportBudgetInput<'db>,
) -> Option<InferredTypeData<'db>> {
    Some(InferredTypeData::Unknown)
}

fn infer_local_type_with_import_budget_cycle_result<'db>(
    _db: &'db dyn ModuleDb,
    _id: salsa::Id,
    _input: LocalTypeWithImportBudgetInput<'db>,
) -> Option<InferredTypeData<'db>> {
    Some(InferredTypeData::Unknown)
}

// #endregion

// #region TYPE HELPERS

/// Returns an occurrence-sensitive result when runtime flow affects an expression.
///
/// Expressions that collection did not mark as flow candidates avoid the
/// occurrence query entirely. `None` preserves the raw lookup path when no
/// supported refinement applies. Cycles or incomplete flow evaluation return
/// `Unknown`, not a raw fallback.
pub(crate) fn infer_flow_expression_type<'db>(
    db: &'db dyn ModuleDb,
    input: ExpressionTypeInput<'db>,
) -> Option<InferredTypeData<'db>> {
    let ModuleInfoKind::Js(info) = input.module(db).kind(db) else {
        return None;
    };
    if !info.flow.is_candidate(input.expression(db)) {
        return None;
    }
    infer_flow_expression_type_impl(db, input)
}

/// Finds a named member on either the class or instance side of `ty`.
///
/// Lookup follows inheritance, prototypes, generic constraints, and compound
/// types. Generic arguments are substituted into the result. Members found on
/// multiple union, intersection, or merged-reference branches are combined.
/// The returned type is not normalized and may contain unresolved local handles
/// or structural wrappers. Call [`super::normalize_type`] when normalized output
/// is required.
/// Traversal is bounded. Reaching the work limit returns `Unknown`. `None` means
/// a completed traversal found no supported member.
///
/// For this class, lookup may find either `create` or `value`.
///
/// ```ts
/// class Counter {
///     static create(): Counter {
///         return new Counter();
///     }
///     value = 0;
/// }
/// ```
pub fn find_member_type<'db>(
    db: &'db dyn ModuleDb,
    ty: InferredTypeData<'db>,
    name: &str,
) -> Option<InferredTypeData<'db>> {
    find_member_type_impl(db, ty, name)
}

/// Finds a named member available on a value of type `ty`.
///
/// A class value exposes static members, while a class instance exposes
/// instance members. Lookup otherwise follows the same inheritance, compound
/// type, generic substitution, work-limit, and normalization rules as
/// [`find_member_type`].
///
/// In this example, the value `Counter` exposes `create`, and `counter` exposes
/// `value`.
///
/// ```ts
/// class Counter {
///     static create(): Counter {
///         return new Counter();
///     }
///     value = 0;
/// }
/// const counter = Counter.create();
/// ```
pub fn find_value_member_type<'db>(
    db: &'db dyn ModuleDb,
    ty: InferredTypeData<'db>,
    name: &str,
) -> Option<InferredTypeData<'db>> {
    find_value_member_type_impl(db, ty, name)
}

/// Follows the same unique callable path as [resolve_callable_type], retaining
/// local handles and the type arguments supplied by callable interfaces.
pub(crate) fn semantic_return_type<'db>(
    db: &'db dyn ModuleDb,
    ty: InferredTypeData<'db>,
    captured: Option<TypeSubstitutionInput<'db>>,
) -> Option<SemanticLookup<'db>> {
    let mut substitutions = captured.map_or_default(|input| input.substitutions(db).to_vec());
    let callable = InferredType::new(db, ty).callable_type_with(|ty| {
        let ty = resolve_local_with(db, ty, infer_semantic_local_type).expand_structural_global(db);
        if let InferredTypeData::InstanceOf(instance) = ty {
            let target = resolve_local_with(db, instance.ty(db), infer_semantic_local_type);
            substitutions = substitutions_for_instance(
                db,
                target,
                instance.type_parameters(db),
                &substitutions,
            );
        }
        ty
    })?;
    let function = callable.callable_function(db)?;
    let biome_js_type_info::interned_types::ReturnType::Type(result) = function.return_type(db)
    else {
        return None;
    };
    if substitutions.is_empty() {
        return Some((*result, None));
    }
    let input = TypeSubstitutionInput::new(db, *result, substitutions.into_boxed_slice());
    let result = substitute_types(db, input);
    Some((
        result,
        matches!(result, InferredTypeData::Local(_)).then_some(input),
    ))
}

/// Resolves only the wrappers needed to reach one unambiguous callable type.
///
/// An interface or object must have exactly one call signature. An interface
/// without an own call signature may extend exactly one type. Returns `None`
/// for ambiguous, recursive, unresolved, or over-budget traversal.
///
/// In this example, resolving `Formatter` reaches its single call signature.
///
/// ```ts
/// interface Formatter {
///     (value: number): string;
/// }
/// ```
pub fn resolve_callable_type<'db>(
    db: &'db dyn ModuleDb,
    ty: InferredTypeData<'db>,
) -> Option<InferredTypeData<'db>> {
    InferredType::new(db, ty)
        .callable_type_with(|ty| resolve_local_type_on_demand(db, ty).expand_structural_global(db))
}

// #endregion
