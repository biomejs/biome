//! Answers narrow Promise-related questions from raw expression types.
//!
//! Callers ask whether an expression, a function return, or an awaited value has
//! a particular Promise shape. Answering that question usually needs only the
//! references and selected members along one path. The classifier follows that
//! path in the raw type graph instead of inferring sibling object members and
//! function parameters.
//!
//! A classification state identifies the module that owns a raw reference, the
//! value or instance side used for member lookup, and the unconsumed member
//! path. Named-member traversal examines only members declared directly on the
//! current type. A member available only from a base type is therefore
//! indeterminate. A pending member path may cross a non-generic concrete class
//! created by `new` without inspecting its constructor arguments.
//! Function-return classification has one narrower inheritance case: an
//! interface with no call signature may follow its single base interface.
//! Promise instance checks follow a single base without inspecting its type
//! arguments or unrelated members.
//! Traversal visits at most 1024 distinct classification states. Unsupported
//! expression forms, ambiguous exports, cycles, and an exhausted
//! work limit are indeterminate.

use super::{
    ImportResolution, ResolutionCtx, find_value_member_type_on_demand, resolve_local_type_on_demand,
};
use crate::db::queries::{
    function_returns_promise, is_array_of_promise_type, is_promise_type, resolved_export_origin,
};
use crate::js_module_info::TsBindingReferenceExt;
use crate::module_graph::{ModuleInfo, ModuleInfoKind};
use crate::{JsExport, JsImport, JsModuleInfo, JsOwnExport, ModuleDb, SymbolFromModuleInfo};
use biome_js_type_info::{
    GlobalTypeId, ImportSymbol, Literal, RawTypeData, RawTypeId, ScopeId, TypeId, TypeMember,
    TypeReference, TypeReferenceQualifier, TypeResolverLevel, TypeofExpression, global_types,
    interned_types::{
        InternedFunction as InferredFunction, ReturnType, TypeData as InferredTypeData,
        TypeMember as InferredTypeMember, TypeSubstitution, TypeTransformResult,
    },
};
use biome_rowan::Text;

const MAX_PROMISE_CLASSIFICATION_STATES: usize = 1024;

/// Result of a narrow Promise-related classification.
///
/// The question may concern the expression itself, a function return, an array
/// element, or a value after `await`. The variant names are shared by all of
/// these questions and must be read as yes, no, or unknown for the requested
/// classification.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::db) enum PromiseClassification {
    /// The requested Promise shape is present.
    ReturnsPromise,
    /// The requested Promise shape is conclusively absent.
    DoesNotReturnPromise,
    /// Selective traversal cannot answer the question.
    Indeterminate,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
enum MemberLookupMode {
    /// Selects static members when the target is a class value.
    Value,
    /// Selects instance members when the target is a class.
    Instance,
    /// Selects a constructed instance after consuming its value-side members.
    Constructed { remaining: usize },
}

impl MemberLookupMode {
    fn prepend_constructed_members(self, count: usize) -> Self {
        match self {
            Self::Constructed { remaining } => Self::Constructed {
                remaining: remaining.saturating_add(count),
            },
            mode @ (Self::Value | Self::Instance) => mode,
        }
    }

    fn after_member(self) -> Self {
        match self {
            Self::Value | Self::Instance | Self::Constructed { remaining: 0 } => Self::Value,
            Self::Constructed { remaining } => Self::Constructed {
                remaining: remaining - 1,
            },
        }
    }

    fn after_namespace_member(self) -> Option<Self> {
        match self {
            Self::Constructed { remaining: 0 } => None,
            Self::Constructed { remaining } => Some(Self::Constructed {
                remaining: remaining - 1,
            }),
            mode @ (Self::Value | Self::Instance) => Some(mode),
        }
    }
}

/// The Promise-related property requested from the current target.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
enum Projection {
    /// Whether an expression evaluates to a Promise-like value.
    Promise,
    /// Whether an instance target represents `Promise` or `PromiseLike`.
    PromiseTarget,
    /// Whether a callable returns a Promise-like value.
    FunctionReturn,
    /// Whether an expression evaluates to an array of Promise-like values.
    ArrayPromise,
    /// Whether a callable returns an array of Promise-like values.
    ArrayFunctionReturn,
    /// Whether awaiting an expression produces an array of Promise-like values.
    AwaitedArrayPromise,
    /// Whether awaiting a callable's return produces an array of Promise-like values.
    AwaitedArrayFunctionReturn,
}

/// A location in the raw type graph that has not yet been classified.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
enum ClassificationTarget {
    /// A raw type reference owned by the state's current module.
    Reference(TypeReference),
    /// An entry in the current module's raw local type table.
    Local(TypeId),
    /// A symbol imported from another module.
    Import(JsImport),
    /// An export name owned by the state's current module.
    Export(Text),
}

/// One position in the raw projection.
///
/// `members` stores the property names still to consume, in access order. An
/// empty path applies the current projection directly to `target`.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
struct ClassificationState {
    module: ModuleInfo,
    target: ClassificationTarget,
    mode: MemberLookupMode,
    members: Box<[Text]>,
    projection: Projection,
}

impl ClassificationState {
    fn select_member(
        &self,
        js_info: &JsModuleInfo,
        member: &TypeMember,
        remaining: &[Text],
    ) -> Option<Self> {
        let ty = if member.is_getter() {
            // Check the declared return type before normalization erases `typeof` aliases.
            if !remaining.is_empty() || !matches!(self.projection, Projection::Promise) {
                return None;
            }
            let TypeReference::Resolved(RawTypeId::Local(id)) = &member.ty else {
                return None;
            };
            let RawTypeData::Function(getter) = js_info.raw_types.get(id.index())? else {
                return None;
            };
            getter.return_type.as_type()?
        } else {
            &member.ty
        };
        Some(Self {
            module: self.module,
            target: ClassificationTarget::Reference(ty.clone()),
            mode: self.mode.after_member(),
            members: remaining.into(),
            projection: self.projection,
        })
    }
}

/// Classifies a raw expression's Promise shape without inferring all module tables.
///
/// The projection follows lexical bindings, imports, exports, aliases, `this`,
/// calls, non-generic class instances created by `new`, and own named members.
/// Unsupported expression forms remain indeterminate instead of entering
/// complete expression inference.
pub(in crate::db) fn classify_expression_promise(
    db: &dyn ModuleDb,
    module: ModuleInfo,
    reference: TypeReference,
) -> PromiseClassification {
    classify_expression(db, module, reference, Projection::Promise, true)
}

/// Classifies whether a raw expression is an array of Promise-like values.
pub(in crate::db) fn classify_expression_array_promise(
    db: &dyn ModuleDb,
    module: ModuleInfo,
    reference: TypeReference,
) -> PromiseClassification {
    classify_expression(db, module, reference, Projection::ArrayPromise, true)
}

/// Classifies a raw expression's function return without inferring all module tables.
///
/// The projection follows lexical bindings, imports, exports, aliases, `this`,
/// and own named members. Only the selected function's return reference enters
/// regular inferred-type resolution. Sibling members and function parameters
/// are not resolved.
pub(in crate::db) fn classify_expression_function_return(
    db: &dyn ModuleDb,
    module: ModuleInfo,
    reference: TypeReference,
) -> PromiseClassification {
    classify_expression(db, module, reference, Projection::FunctionReturn, false)
}

fn classify_expression(
    db: &dyn ModuleDb,
    module: ModuleInfo,
    reference: TypeReference,
    projection: Projection,
    allow_new_instance_members: bool,
) -> PromiseClassification {
    use PromiseClassification::{DoesNotReturnPromise, Indeterminate, ReturnsPromise};

    let mut state = ClassificationState {
        module,
        target: ClassificationTarget::Reference(reference),
        mode: MemberLookupMode::Value,
        members: Box::default(),
        projection,
    };
    // The successor of a classification state is a pure function of that state,
    // so revisiting a state means the traversal cycles forever and the answer is
    // indeterminate. Brent's cycle detection finds such a loop by comparing the
    // current state against a checkpoint that is refreshed at exponentially
    // growing intervals, which avoids hashing and storing every visited state.
    let mut checkpoint = state.clone();
    let mut checkpoint_interval = 1usize;
    let mut steps_since_checkpoint = 0usize;

    for _ in 0..MAX_PROMISE_CLASSIFICATION_STATES {
        db.unwind_if_revision_cancelled();

        state = match state.target {
            ClassificationTarget::Reference(reference) => match reference {
                TypeReference::Resolved(resolved) => match resolved.level() {
                    TypeResolverLevel::Thin => ClassificationState {
                        target: ClassificationTarget::Local(resolved.id()),
                        ..state
                    },
                    TypeResolverLevel::Global if state.members.is_empty() => {
                        let Some(id) = GlobalTypeId::try_from_type_id(resolved.id()) else {
                            return Indeterminate;
                        };
                        let ty = match state.projection {
                            Projection::Promise => global_types(db).get(id),
                            Projection::PromiseTarget => {
                                let target = global_types(db).get(id);
                                InferredTypeData::instance_of(db, target, Box::default())
                            }
                            Projection::FunctionReturn => {
                                let ty = global_types(db).get(id);
                                let Some(function) = ty.callable_function(db) else {
                                    return DoesNotReturnPromise;
                                };
                                let ReturnType::Type(return_ty) = function.return_type(db) else {
                                    return DoesNotReturnPromise;
                                };
                                *return_ty
                            }
                            Projection::ArrayPromise => global_types(db).get(id),
                            Projection::ArrayFunctionReturn => {
                                let ty = global_types(db).get(id);
                                let Some(function) = ty.callable_function(db) else {
                                    return DoesNotReturnPromise;
                                };
                                let ReturnType::Type(return_ty) = function.return_type(db) else {
                                    return DoesNotReturnPromise;
                                };
                                *return_ty
                            }
                            Projection::AwaitedArrayPromise => global_types(db).get(id),
                            Projection::AwaitedArrayFunctionReturn => {
                                let ty = global_types(db).get(id);
                                let Some(function) = ty.callable_function(db) else {
                                    return DoesNotReturnPromise;
                                };
                                let ReturnType::Type(return_ty) = function.return_type(db) else {
                                    return DoesNotReturnPromise;
                                };
                                let ModuleInfoKind::Js(js_info) = state.module.kind(db) else {
                                    return Indeterminate;
                                };
                                let mut ctx = ResolutionCtx::new(
                                    db,
                                    state.module,
                                    js_info,
                                    ImportResolution::on_demand(),
                                );
                                let Some(awaited) = ctx.resolve_await_expression(*return_ty) else {
                                    return Indeterminate;
                                };
                                return match is_array_of_promise_type(db, awaited) {
                                    Some(true) => ReturnsPromise,
                                    Some(false) => DoesNotReturnPromise,
                                    None => Indeterminate,
                                };
                            }
                        };
                        let result = match state.projection {
                            Projection::Promise
                            | Projection::PromiseTarget
                            | Projection::FunctionReturn => is_promise_type(db, ty),
                            Projection::ArrayPromise
                            | Projection::ArrayFunctionReturn
                            | Projection::AwaitedArrayPromise => is_array_of_promise_type(db, ty),
                            Projection::AwaitedArrayFunctionReturn => unreachable!(),
                        };
                        return match result {
                            Some(true) => ReturnsPromise,
                            Some(false) => DoesNotReturnPromise,
                            None => Indeterminate,
                        };
                    }
                    TypeResolverLevel::Global
                    | TypeResolverLevel::Full
                    | TypeResolverLevel::Import => return Indeterminate,
                },
                TypeReference::Qualifier(qualifier) => {
                    let mut qualifier_path = qualifier.path.iter();
                    let Some(identifier) = qualifier_path.next() else {
                        return Indeterminate;
                    };
                    let mode = state
                        .mode
                        .prepend_constructed_members(qualifier.path.len().saturating_sub(1));
                    let members: Box<[Text]> = qualifier_path
                        .cloned()
                        .chain(state.members.iter().cloned())
                        .collect();
                    let ModuleInfoKind::Js(js_info) = state.module.kind(db) else {
                        return Indeterminate;
                    };
                    let mut scope = js_info.semantic_model.scope_from_id(qualifier.scope_id);

                    loop {
                        let binding = scope
                            .get_binding_reference(identifier.text())
                            .and_then(|reference| {
                                reference.get_binding_id_for_qualifier(&qualifier)
                            })
                            .and_then(|id| {
                                js_info
                                    .semantic_model
                                    .binding_by_id(id)
                                    .map(|binding| (id, binding))
                            });
                        if let Some((binding_id, binding)) = binding {
                            if !qualifier.type_parameters.is_empty()
                                && matches!(
                                    state.projection,
                                    Projection::FunctionReturn
                                        | Projection::ArrayFunctionReturn
                                        | Projection::AwaitedArrayFunctionReturn
                                )
                            {
                                return Indeterminate;
                            }
                            if matches!(
                                state.projection,
                                Projection::FunctionReturn
                                    | Projection::ArrayFunctionReturn
                                    | Projection::AwaitedArrayFunctionReturn
                            ) && scope
                                .overload_sets()
                                .iter()
                                .any(|set| set.contains(&binding_id))
                            {
                                return Indeterminate;
                            }
                            if binding.is_imported() {
                                let Some(import) = js_info.static_imports.get(identifier.text())
                                else {
                                    return Indeterminate;
                                };
                                break ClassificationState {
                                    module: state.module,
                                    target: ClassificationTarget::Import(import.clone()),
                                    mode,
                                    members: members.clone(),
                                    projection: state.projection,
                                };
                            }
                            let binding_range = binding.range();
                            let Some(reference) = js_info.raw_binding_types.get(&binding_range)
                            else {
                                return Indeterminate;
                            };
                            break ClassificationState {
                                module: state.module,
                                target: ClassificationTarget::Reference(reference.clone()),
                                mode,
                                members: members.clone(),
                                projection: state.projection,
                            };
                        }
                        if let Some(parent) = scope.parent() {
                            scope = parent;
                            continue;
                        }

                        if matches!(mode, MemberLookupMode::Constructed { .. }) {
                            return Indeterminate;
                        }
                        if matches!(state.projection, Projection::PromiseTarget) {
                            // Check local bindings first so a shadowed Promise stays local.
                            return if members.is_empty() && qualifier.is_promise() {
                                ReturnsPromise
                            } else {
                                Indeterminate
                            };
                        }
                        let mut ctx = ResolutionCtx::new(
                            db,
                            state.module,
                            js_info,
                            ImportResolution::on_demand(),
                        );
                        let mut ty = ctx.resolve_qualifier(&qualifier);
                        for member in &members {
                            let Some(member_ty) =
                                find_value_member_type_on_demand(db, ty, member.text())
                            else {
                                return Indeterminate;
                            };
                            ty = member_ty;
                        }
                        return match state.projection {
                            Projection::Promise => match is_promise_type(db, ty) {
                                Some(true) => ReturnsPromise,
                                Some(false) => DoesNotReturnPromise,
                                None => Indeterminate,
                            },
                            Projection::FunctionReturn => {
                                ty = ty.expand_canonical_global(db);
                                let result = function_returns_promise(db, ty);
                                match result {
                                    Some(true) => ReturnsPromise,
                                    Some(false) => DoesNotReturnPromise,
                                    None => Indeterminate,
                                }
                            }
                            Projection::ArrayPromise => match is_array_of_promise_type(db, ty) {
                                Some(true) => ReturnsPromise,
                                Some(false) => DoesNotReturnPromise,
                                None => Indeterminate,
                            },
                            Projection::ArrayFunctionReturn => classify_callee_return(
                                db,
                                ty.expand_canonical_global(db),
                                |function, return_ty| {
                                    match is_array_of_promise_type(db, return_ty) {
                                        // An instance of an unrelated class is not an
                                        // array, whatever its type arguments are.
                                        Some(false)
                                            if depends_on_type_parameters(
                                                db, function, return_ty,
                                            ) && !is_non_array_class_instance(db, return_ty) =>
                                        {
                                            None
                                        }
                                        result => result,
                                    }
                                },
                            ),
                            Projection::AwaitedArrayPromise => {
                                let Some(awaited) = ctx.resolve_await_expression(ty) else {
                                    return Indeterminate;
                                };
                                match is_array_of_promise_type(db, awaited) {
                                    Some(true) => ReturnsPromise,
                                    Some(false) => DoesNotReturnPromise,
                                    None => Indeterminate,
                                }
                            }
                            Projection::AwaitedArrayFunctionReturn => classify_callee_return(
                                db,
                                ty.expand_canonical_global(db),
                                |function, return_ty| {
                                    let awaited = ctx.resolve_await_expression(return_ty)?;
                                    match is_array_of_promise_type(db, awaited) {
                                        Some(false)
                                            if depends_on_type_parameters(
                                                db, function, return_ty,
                                            ) =>
                                        {
                                            None
                                        }
                                        result => result,
                                    }
                                },
                            ),
                            Projection::PromiseTarget => unreachable!(),
                        };
                    }
                }
                TypeReference::Import(import) => ClassificationState {
                    module: state.module,
                    target: ClassificationTarget::Import(JsImport {
                        specifier: import.specifier.as_ref().clone(),
                        symbol: import.symbol.clone(),
                    }),
                    mode: state.mode,
                    members: state.members,
                    projection: state.projection,
                },
            },
            ClassificationTarget::Local(type_id) => {
                let ModuleInfoKind::Js(js_info) = state.module.kind(db) else {
                    return Indeterminate;
                };
                let Some(raw) = js_info.raw_types.get(type_id.index()) else {
                    return Indeterminate;
                };
                if matches!(state.mode, MemberLookupMode::Constructed { remaining: 0 })
                    && !(matches!(
                        raw,
                        RawTypeData::Class(_)
                            | RawTypeData::Reference(_)
                            | RawTypeData::TypeofType(_)
                            | RawTypeData::TypeofValue(_)
                    ) || matches!(
                        raw,
                        RawTypeData::TypeofExpression(expression)
                            if matches!(
                                expression.as_ref(),
                                TypeofExpression::StaticMember(_)
                                    | TypeofExpression::OptionalChainStaticMember(_)
                            )
                    ))
                {
                    return Indeterminate;
                }

                match raw {
                    RawTypeData::Function(function) => {
                        if !state.members.is_empty() {
                            return Indeterminate;
                        }
                        if matches!(
                            state.projection,
                            Projection::Promise
                                | Projection::PromiseTarget
                                | Projection::ArrayPromise
                                | Projection::AwaitedArrayPromise
                        ) {
                            return DoesNotReturnPromise;
                        }
                        if function.is_async {
                            match state.projection {
                                Projection::FunctionReturn => return ReturnsPromise,
                                Projection::ArrayFunctionReturn => return DoesNotReturnPromise,
                                Projection::AwaitedArrayFunctionReturn => {}
                                Projection::Promise
                                | Projection::PromiseTarget
                                | Projection::ArrayPromise
                                | Projection::AwaitedArrayPromise => unreachable!(),
                            };
                        }
                        let Some(return_ty) = function.return_type.as_type() else {
                            return DoesNotReturnPromise;
                        };
                        // Only function-return projections can follow a returned call. The next
                        // target is the call expression itself, so map them to their equivalent
                        // expression projections while retaining whether the result is awaited.
                        // Other projections classify values rather than function returns; `None`
                        // leaves them on the regular resolution path.
                        let returned_call_projection = match state.projection {
                            Projection::FunctionReturn => Some(Projection::Promise),
                            Projection::ArrayFunctionReturn => Some(Projection::ArrayPromise),
                            Projection::AwaitedArrayFunctionReturn => {
                                Some(Projection::AwaitedArrayPromise)
                            }
                            Projection::Promise
                            | Projection::PromiseTarget
                            | Projection::ArrayPromise
                            | Projection::AwaitedArrayPromise => None,
                        };
                        if let Some(projection) = returned_call_projection
                            && let Some(returned_call) =
                                returned_call_reference(js_info, return_ty, function.is_async)
                        {
                            ClassificationState {
                                module: state.module,
                                target: ClassificationTarget::Reference(returned_call),
                                mode: MemberLookupMode::Value,
                                members: Box::default(),
                                projection,
                            }
                        } else {
                            let mut ctx = ResolutionCtx::new(
                                db,
                                state.module,
                                js_info,
                                ImportResolution::on_demand(),
                            );
                            let ty = ctx.resolve(return_ty);
                            let result = match state.projection {
                                Projection::FunctionReturn => is_promise_type(db, ty),
                                Projection::ArrayFunctionReturn => is_array_of_promise_type(db, ty),
                                Projection::AwaitedArrayFunctionReturn => {
                                    let Some(awaited) = ctx.resolve_await_expression(ty) else {
                                        return Indeterminate;
                                    };
                                    is_array_of_promise_type(db, awaited)
                                }
                                Projection::Promise
                                | Projection::PromiseTarget
                                | Projection::ArrayPromise
                                | Projection::AwaitedArrayPromise => unreachable!(),
                            };
                            if matches!(result, Some(false)) {
                                for parameter in &function.type_parameters {
                                    let parameter = ctx.resolve(parameter);
                                    let TypeTransformResult::Transformed(substituted) = ty
                                        .substitute_type(
                                            db,
                                            TypeSubstitution {
                                                generic: parameter,
                                                replacement: InferredTypeData::Unknown,
                                            },
                                        )
                                    else {
                                        return Indeterminate;
                                    };
                                    if substituted != ty {
                                        return Indeterminate;
                                    }
                                }
                            }
                            return match result {
                                Some(true) => ReturnsPromise,
                                Some(false) => DoesNotReturnPromise,
                                None => Indeterminate,
                            };
                        }
                    }
                    RawTypeData::Reference(reference) => ClassificationState {
                        target: ClassificationTarget::Reference(reference.clone()),
                        ..state
                    },
                    RawTypeData::TypeofType(reference)
                        if matches!(state.projection, Projection::PromiseTarget)
                            && state.mode == MemberLookupMode::Instance =>
                    {
                        // A type alias for `typeof Task` refers to the constructor value.
                        ClassificationState {
                            target: ClassificationTarget::Reference((**reference).clone()),
                            mode: MemberLookupMode::Value,
                            projection: Projection::Promise,
                            ..state
                        }
                    }
                    RawTypeData::TypeofType(reference) => ClassificationState {
                        target: ClassificationTarget::Reference((**reference).clone()),
                        ..state
                    },
                    RawTypeData::TypeofValue(value) => {
                        let reference = if value.ty.is_unknown() {
                            TypeReferenceQualifier::from_path(
                                value.scope_id.unwrap_or(ScopeId::GLOBAL),
                                value.identifier.clone(),
                            )
                            .into()
                        } else {
                            value.ty.clone()
                        };
                        ClassificationState {
                            target: ClassificationTarget::Reference(reference),
                            ..state
                        }
                    }
                    RawTypeData::TypeofExpression(expression) => match expression.as_ref() {
                        TypeofExpression::StaticMember(expression)
                        | TypeofExpression::OptionalChainStaticMember(expression) => {
                            ClassificationState {
                                module: state.module,
                                target: ClassificationTarget::Reference(expression.object.clone()),
                                mode: state.mode.prepend_constructed_members(1),
                                members: std::iter::once(expression.member.clone())
                                    .chain(state.members.iter().cloned())
                                    .collect(),
                                projection: state.projection,
                            }
                        }
                        // Removing `undefined` doesn't change whether the
                        // declared type is a promise.
                        TypeofExpression::DefaultedParameter(expression) => ClassificationState {
                            target: ClassificationTarget::Reference(expression.ty.clone()),
                            ..state
                        },
                        TypeofExpression::This(_)
                            if matches!(state.mode, MemberLookupMode::Constructed { .. }) =>
                        {
                            return Indeterminate;
                        }
                        TypeofExpression::This(expression) => ClassificationState {
                            module: state.module,
                            target: ClassificationTarget::Reference(expression.parent.clone()),
                            mode: MemberLookupMode::Instance,
                            members: state.members,
                            projection: state.projection,
                        },
                        TypeofExpression::Await(_)
                            if matches!(state.projection, Projection::Promise) =>
                        {
                            return DoesNotReturnPromise;
                        }
                        TypeofExpression::Await(expression)
                            if matches!(
                                state.projection,
                                Projection::ArrayPromise | Projection::AwaitedArrayPromise
                            ) =>
                        {
                            ClassificationState {
                                module: state.module,
                                target: ClassificationTarget::Reference(
                                    expression.argument.clone(),
                                ),
                                mode: MemberLookupMode::Value,
                                members: Box::default(),
                                projection: Projection::AwaitedArrayPromise,
                            }
                        }
                        TypeofExpression::Call(expression)
                            if state.members.is_empty()
                                && matches!(
                                    state.projection,
                                    Projection::Promise
                                        | Projection::ArrayPromise
                                        | Projection::AwaitedArrayPromise
                                ) =>
                        {
                            ClassificationState {
                                module: state.module,
                                target: ClassificationTarget::Reference(expression.callee.clone()),
                                mode: MemberLookupMode::Value,
                                members: Box::default(),
                                projection: match state.projection {
                                    Projection::Promise => Projection::FunctionReturn,
                                    Projection::ArrayPromise => Projection::ArrayFunctionReturn,
                                    Projection::AwaitedArrayPromise => {
                                        Projection::AwaitedArrayFunctionReturn
                                    }
                                    Projection::PromiseTarget
                                    | Projection::FunctionReturn
                                    | Projection::ArrayFunctionReturn
                                    | Projection::AwaitedArrayFunctionReturn => unreachable!(),
                                },
                            }
                        }
                        TypeofExpression::New(expression)
                            if allow_new_instance_members && !state.members.is_empty() =>
                        {
                            if matches!(state.mode, MemberLookupMode::Constructed { .. }) {
                                return Indeterminate;
                            }
                            ClassificationState {
                                module: state.module,
                                target: ClassificationTarget::Reference(expression.callee.clone()),
                                mode: MemberLookupMode::Constructed { remaining: 0 },
                                members: state.members,
                                projection: state.projection,
                            }
                        }
                        TypeofExpression::Addition(_)
                        | TypeofExpression::Await(_)
                        | TypeofExpression::BitwiseNot(_)
                        | TypeofExpression::Call(_)
                        | TypeofExpression::CallArgument(_)
                        | TypeofExpression::Parameter(_)
                        | TypeofExpression::Conditional(_)
                        | TypeofExpression::ComputedMember(_)
                        | TypeofExpression::Destructure(_)
                        | TypeofExpression::Index(_)
                        | TypeofExpression::OptionalChainIndex(_)
                        | TypeofExpression::IterableValueOf(_)
                        | TypeofExpression::LogicalAnd(_)
                        | TypeofExpression::LogicalOr(_)
                        | TypeofExpression::New(_)
                        | TypeofExpression::NullishCoalescing(_)
                        | TypeofExpression::Super(_)
                        | TypeofExpression::Typeof(_)
                        | TypeofExpression::UnaryMinus(_) => return Indeterminate,
                    },
                    RawTypeData::InstanceOf(_)
                        if matches!(state.mode, MemberLookupMode::Constructed { .. }) =>
                    {
                        return Indeterminate;
                    }
                    RawTypeData::InstanceOf(instance)
                        if !instance.type_parameters.is_empty()
                            && matches!(
                                state.projection,
                                Projection::FunctionReturn
                                    | Projection::ArrayFunctionReturn
                                    | Projection::AwaitedArrayFunctionReturn
                            ) =>
                    {
                        return Indeterminate;
                    }
                    RawTypeData::InstanceOf(instance) => match state.projection {
                        Projection::FunctionReturn
                        | Projection::ArrayFunctionReturn
                        | Projection::AwaitedArrayFunctionReturn => ClassificationState {
                            module: state.module,
                            target: ClassificationTarget::Reference(instance.ty.clone()),
                            mode: MemberLookupMode::Instance,
                            members: state.members,
                            projection: state.projection,
                        },
                        Projection::Promise if state.members.is_empty() => ClassificationState {
                            module: state.module,
                            target: ClassificationTarget::Reference(instance.ty.clone()),
                            mode: MemberLookupMode::Instance,
                            members: Box::default(),
                            projection: Projection::PromiseTarget,
                        },
                        Projection::Promise => ClassificationState {
                            module: state.module,
                            target: ClassificationTarget::Reference(instance.ty.clone()),
                            mode: MemberLookupMode::Instance,
                            members: state.members,
                            projection: Projection::Promise,
                        },
                        // Non-generic aliases can refer to another alias for a constructor.
                        Projection::PromiseTarget if instance.type_parameters.is_empty() => {
                            ClassificationState {
                                target: ClassificationTarget::Reference(instance.ty.clone()),
                                ..state
                            }
                        }
                        // A generic alias requires its normalized body.
                        Projection::PromiseTarget => return Indeterminate,
                        Projection::ArrayPromise if state.members.is_empty() => {
                            let mut ctx = ResolutionCtx::new(
                                db,
                                state.module,
                                js_info,
                                ImportResolution::on_demand(),
                            );
                            return match is_array_of_promise_type(
                                db,
                                ctx.resolve_raw_type_id(type_id),
                            ) {
                                Some(true) => ReturnsPromise,
                                Some(false) => DoesNotReturnPromise,
                                None => Indeterminate,
                            };
                        }
                        Projection::ArrayPromise => ClassificationState {
                            module: state.module,
                            target: ClassificationTarget::Reference(instance.ty.clone()),
                            mode: MemberLookupMode::Instance,
                            members: state.members,
                            projection: state.projection,
                        },
                        Projection::AwaitedArrayPromise if state.members.is_empty() => {
                            let mut ctx = ResolutionCtx::new(
                                db,
                                state.module,
                                js_info,
                                ImportResolution::on_demand(),
                            );
                            let ty = ctx.resolve_raw_type_id(type_id);
                            let Some(awaited) = ctx.resolve_await_expression(ty) else {
                                return Indeterminate;
                            };
                            return match is_array_of_promise_type(db, awaited) {
                                Some(true) => ReturnsPromise,
                                Some(false) => DoesNotReturnPromise,
                                None => Indeterminate,
                            };
                        }
                        Projection::AwaitedArrayPromise => ClassificationState {
                            module: state.module,
                            target: ClassificationTarget::Reference(instance.ty.clone()),
                            mode: MemberLookupMode::Instance,
                            members: state.members,
                            projection: state.projection,
                        },
                    },
                    RawTypeData::Class(class)
                        if matches!(state.projection, Projection::PromiseTarget) =>
                    {
                        if class.name.as_deref() == Some("PromiseLike") {
                            return Indeterminate;
                        }
                        let Some(base) = &class.extends else {
                            return DoesNotReturnPromise;
                        };
                        ClassificationState {
                            target: promise_base_target(js_info, base),
                            // A class extends a constructor value, even when it has a `typeof` annotation.
                            mode: MemberLookupMode::Value,
                            ..state
                        }
                    }
                    RawTypeData::Class(class) => {
                        if matches!(state.mode, MemberLookupMode::Constructed { remaining: 0 })
                            && !class.type_parameters.is_empty()
                        {
                            return Indeterminate;
                        }
                        let Some((name, remaining)) = state.members.split_first() else {
                            return DoesNotReturnPromise;
                        };
                        let Some(member) = find_own_member(&class.members, name, Some(state.mode))
                        else {
                            return Indeterminate;
                        };
                        let Some(next) = state.select_member(js_info, member, remaining) else {
                            return Indeterminate;
                        };
                        next
                    }
                    RawTypeData::Object(object) => {
                        if matches!(state.projection, Projection::PromiseTarget) {
                            return DoesNotReturnPromise;
                        }
                        if state.members.is_empty()
                            && matches!(
                                state.projection,
                                Projection::FunctionReturn
                                    | Projection::ArrayFunctionReturn
                                    | Projection::AwaitedArrayFunctionReturn
                            )
                        {
                            match sole_call_signature(&object.members) {
                                Ok(Some(call_signature)) => ClassificationState {
                                    module: state.module,
                                    target: ClassificationTarget::Reference(
                                        call_signature.ty.clone(),
                                    ),
                                    mode: MemberLookupMode::Value,
                                    members: Box::default(),
                                    projection: state.projection,
                                },
                                Ok(None) => return DoesNotReturnPromise,
                                Err(()) => return Indeterminate,
                            }
                        } else {
                            let Some((name, remaining)) = state.members.split_first() else {
                                return DoesNotReturnPromise;
                            };
                            let Some(member) = find_own_member(&object.members, name, None) else {
                                return Indeterminate;
                            };
                            let Some(next) = state.select_member(js_info, member, remaining) else {
                                return Indeterminate;
                            };
                            next
                        }
                    }
                    RawTypeData::Literal(literal) => match literal.as_ref() {
                        Literal::Object(object) => {
                            let Some((name, remaining)) = state.members.split_first() else {
                                return DoesNotReturnPromise;
                            };
                            let Some(member) = find_own_member(object.members(), name, None) else {
                                return Indeterminate;
                            };
                            let Some(next) = state.select_member(js_info, member, remaining) else {
                                return Indeterminate;
                            };
                            next
                        }
                        Literal::BigInt(_)
                        | Literal::Boolean(_)
                        | Literal::Number(_)
                        | Literal::RegExp(_)
                        | Literal::String(_)
                        | Literal::Template(_) => {
                            return if state.members.is_empty() {
                                DoesNotReturnPromise
                            } else {
                                Indeterminate
                            };
                        }
                    },
                    RawTypeData::Global
                    | RawTypeData::BigInt
                    | RawTypeData::Boolean
                    | RawTypeData::Null
                    | RawTypeData::Number
                    | RawTypeData::String
                    | RawTypeData::Symbol
                    | RawTypeData::Undefined
                    | RawTypeData::Conditional
                    | RawTypeData::Constructor(_)
                    | RawTypeData::Tuple(_)
                    | RawTypeData::ThisKeyword
                    | RawTypeData::NeverKeyword
                    | RawTypeData::ObjectKeyword
                    | RawTypeData::VoidKeyword => {
                        return if state.members.is_empty() {
                            DoesNotReturnPromise
                        } else {
                            Indeterminate
                        };
                    }
                    RawTypeData::Unknown
                    | RawTypeData::ImportNamespace(_)
                    | RawTypeData::Module(_)
                    | RawTypeData::Namespace(_)
                    | RawTypeData::Generic(_)
                    | RawTypeData::Intersection(_)
                    | RawTypeData::Union(_)
                    | RawTypeData::TypeOperator(_)
                    | RawTypeData::IndexedAccess(_)
                    | RawTypeData::MappedType(_)
                    | RawTypeData::Extends(_)
                    | RawTypeData::MergedReference(_)
                    | RawTypeData::AnyKeyword
                    | RawTypeData::UnknownKeyword => return Indeterminate,
                    RawTypeData::Interface(interface)
                        if matches!(state.projection, Projection::PromiseTarget)
                            && interface.name.text() != "PromiseLike" =>
                    {
                        match interface.extends.as_ref() {
                            [] => return DoesNotReturnPromise,
                            [base] => ClassificationState {
                                target: promise_base_target(js_info, base),
                                ..state
                            },
                            _ => return Indeterminate,
                        }
                    }
                    RawTypeData::Interface(_)
                        if matches!(state.projection, Projection::PromiseTarget) =>
                    {
                        let mut ctx = ResolutionCtx::new(
                            db,
                            state.module,
                            js_info,
                            ImportResolution::on_demand(),
                        );
                        let target = ctx.resolve_raw_type_id(type_id);
                        let instance = InferredTypeData::instance_of(db, target, Box::default());
                        return match is_promise_type(db, instance) {
                            Some(true) => ReturnsPromise,
                            Some(false) => DoesNotReturnPromise,
                            None => Indeterminate,
                        };
                    }
                    RawTypeData::Interface(interface) => {
                        if state.members.is_empty()
                            && matches!(
                                state.projection,
                                Projection::FunctionReturn
                                    | Projection::ArrayFunctionReturn
                                    | Projection::AwaitedArrayFunctionReturn
                            )
                        {
                            match sole_call_signature(&interface.members) {
                                Ok(Some(call_signature)) => ClassificationState {
                                    module: state.module,
                                    target: ClassificationTarget::Reference(
                                        call_signature.ty.clone(),
                                    ),
                                    mode: MemberLookupMode::Value,
                                    members: Box::default(),
                                    projection: state.projection,
                                },
                                Ok(None) => match interface.extends.as_ref() {
                                    [extends] => ClassificationState {
                                        module: state.module,
                                        target: ClassificationTarget::Reference(extends.clone()),
                                        mode: state.mode,
                                        members: Box::default(),
                                        projection: state.projection,
                                    },
                                    [] => return DoesNotReturnPromise,
                                    [_, ..] => return Indeterminate,
                                },
                                Err(()) => return Indeterminate,
                            }
                        } else {
                            let Some((name, remaining)) = state.members.split_first() else {
                                return Indeterminate;
                            };
                            let Some(member) = find_own_member(&interface.members, name, None)
                            else {
                                return Indeterminate;
                            };
                            let Some(next) = state.select_member(js_info, member, remaining) else {
                                return Indeterminate;
                            };
                            next
                        }
                    }
                }
            }
            ClassificationTarget::Import(import) => {
                let resolved = import.resolve_js(db, state.module);
                let Some(path) = resolved.path().as_path() else {
                    return DoesNotReturnPromise;
                };
                let Some(module) = db.module_for_path(path) else {
                    return DoesNotReturnPromise;
                };
                let (name, members, mode) = match import.symbol {
                    ImportSymbol::All => {
                        let Some((name, remaining)) = state.members.split_first() else {
                            return Indeterminate;
                        };
                        let Some(mode) = state.mode.after_namespace_member() else {
                            return Indeterminate;
                        };
                        (name.clone(), remaining.into(), mode)
                    }
                    ImportSymbol::Default => {
                        (Text::new_static("default"), state.members, state.mode)
                    }
                    ImportSymbol::Named(name) => (name, state.members, state.mode),
                };
                ClassificationState {
                    module,
                    target: ClassificationTarget::Export(name),
                    mode,
                    members,
                    projection: state.projection,
                }
            }
            ClassificationTarget::Export(name) => {
                let symbol = SymbolFromModuleInfo::new(db, name.text().to_string(), state.module);
                let (module, name) = match resolved_export_origin(db, symbol) {
                    super::ExportOriginResult::Found { module, name } => (*module, name.clone()),
                    super::ExportOriginResult::Missing
                    | super::ExportOriginResult::Ambiguous
                    | super::ExportOriginResult::Indeterminate => return Indeterminate,
                };
                let ModuleInfoKind::Js(js_info) = module.kind(db) else {
                    return Indeterminate;
                };
                let Some(JsExport::Own(own_export) | JsExport::OwnType(own_export)) =
                    js_info.exports.get(name.text())
                else {
                    return Indeterminate;
                };

                match own_export {
                    JsOwnExport::Binding(range) => {
                        let Some(reference) = js_info.raw_binding_types.get(range) else {
                            return Indeterminate;
                        };
                        ClassificationState {
                            module,
                            target: ClassificationTarget::Reference(reference.clone()),
                            mode: state.mode,
                            members: state.members,
                            projection: state.projection,
                        }
                    }
                    JsOwnExport::Type(resolved) => ClassificationState {
                        module,
                        target: ClassificationTarget::Reference(TypeReference::Resolved(
                            RawTypeId::Local(*resolved),
                        )),
                        mode: state.mode,
                        members: state.members,
                        projection: state.projection,
                    },
                    JsOwnExport::Namespace(reexport) => ClassificationState {
                        module,
                        target: ClassificationTarget::Import(reexport.import.clone()),
                        mode: state.mode,
                        members: state.members,
                        projection: state.projection,
                    },
                }
            }
        };

        if state == checkpoint {
            return Indeterminate;
        }

        steps_since_checkpoint += 1;
        if steps_since_checkpoint == checkpoint_interval {
            checkpoint = state.clone();
            checkpoint_interval *= 2;
            steps_since_checkpoint = 0;
        }
    }

    Indeterminate
}

/// An extends clause can store either the base itself or an instantiation of it.
fn promise_base_target(js_info: &JsModuleInfo, base: &TypeReference) -> ClassificationTarget {
    if let TypeReference::Resolved(RawTypeId::Local(id)) = base
        && let Some(RawTypeData::InstanceOf(instance)) = js_info.raw_types.get(id.index())
    {
        return ClassificationTarget::Reference(instance.ty.clone());
    }
    ClassificationTarget::Reference(base.clone())
}

/// Classifies what a call to `callee` returns.
///
/// `classify` receives a function and its declared return type. It answers
/// whether the return type has the requested shape, or `None` when it can't
/// tell.
///
/// An object, class, or interface with call signatures is an overloaded
/// function, and every overload is classified. The result is indeterminate
/// unless the overloads agree, because the answer depends on the overload that
/// a call selects.
///
/// A callee that can't be called returns nothing to classify. The result is
/// indeterminate for any other callee, such as an unresolved type, `any`, or a
/// union.
fn classify_callee_return<'db>(
    db: &'db dyn ModuleDb,
    callee: InferredTypeData<'db>,
    mut classify: impl FnMut(InferredFunction<'db>, InferredTypeData<'db>) -> Option<bool>,
) -> PromiseClassification {
    let callee = resolve_local_type_on_demand(db, callee).expand_canonical_global(db);
    let result = if callee.callable_function(db).is_some() {
        classify_function_return(db, callee, &mut classify)
    } else {
        match callee {
            InferredTypeData::Object(object) => {
                classify_call_signatures(db, object.members(db), false, &mut classify)
            }
            InferredTypeData::Class(class) => classify_call_signatures(
                db,
                class.members(db),
                class.extends(db).is_some(),
                &mut classify,
            ),
            InferredTypeData::Interface(interface) => classify_call_signatures(
                db,
                interface.members(db),
                !interface.extends(db).is_empty(),
                &mut classify,
            ),
            InferredTypeData::Global
            | InferredTypeData::BigInt
            | InferredTypeData::Boolean
            | InferredTypeData::Null
            | InferredTypeData::Number
            | InferredTypeData::String
            | InferredTypeData::Symbol
            | InferredTypeData::Undefined
            | InferredTypeData::Constructor(_)
            | InferredTypeData::Module(_)
            | InferredTypeData::Namespace(_)
            | InferredTypeData::Tuple(_)
            | InferredTypeData::Literal(_)
            | InferredTypeData::NeverKeyword
            | InferredTypeData::ObjectKeyword
            | InferredTypeData::VoidKeyword => Some(false),
            InferredTypeData::Unknown
            | InferredTypeData::Conditional
            | InferredTypeData::Function(_)
            | InferredTypeData::Generic(_)
            | InferredTypeData::Local(_)
            | InferredTypeData::GlobalType(_)
            | InferredTypeData::GlobalLocal(_)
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
            | InferredTypeData::ThisKeyword
            | InferredTypeData::UnknownKeyword => None,
        }
    };
    match result {
        Some(true) => PromiseClassification::ReturnsPromise,
        Some(false) => PromiseClassification::DoesNotReturnPromise,
        None => PromiseClassification::Indeterminate,
    }
}

/// Classifies the call signatures among `members`, as described by
/// [`classify_callee_return`].
///
/// A type that declares no call signature can't be called, unless
/// `may_inherit_call_signatures` says that a base type may declare one.
fn classify_call_signatures<'db>(
    db: &'db dyn ModuleDb,
    members: &[InferredTypeMember<'db>],
    may_inherit_call_signatures: bool,
    classify: &mut impl FnMut(InferredFunction<'db>, InferredTypeData<'db>) -> Option<bool>,
) -> Option<bool> {
    let mut overloads = members
        .iter()
        .filter(|member| member.kind.is_call_signature())
        .map(|member| {
            classify_function_return(
                db,
                resolve_local_type_on_demand(db, member.ty).expand_structural_global(db),
                classify,
            )
        });
    match overloads.next() {
        Some(first) if overloads.all(|overload| overload == first) => first,
        Some(_) => None,
        None if may_inherit_call_signatures => None,
        None => Some(false),
    }
}

/// Applies `classify` to the declared return type of the function `ty`.
///
/// Returns `None` when `ty` is not a function. A type predicate or an assertion
/// returns no value of the requested shape.
fn classify_function_return<'db>(
    db: &'db dyn ModuleDb,
    ty: InferredTypeData<'db>,
    classify: &mut impl FnMut(InferredFunction<'db>, InferredTypeData<'db>) -> Option<bool>,
) -> Option<bool> {
    let function = ty.callable_function(db)?;
    match function.return_type(db) {
        ReturnType::Type(return_ty) => classify(function, *return_ty),
        ReturnType::Predicate(_) | ReturnType::Asserts(_) => Some(false),
    }
}

/// Returns whether `ty` may refer to a type parameter of `function`.
///
/// Such a type is only known once a call infers the type parameters, so a
/// classification that rejects it is not conclusive. A failed substitution
/// counts as a reference.
fn depends_on_type_parameters<'db>(
    db: &'db dyn ModuleDb,
    function: InferredFunction<'db>,
    ty: InferredTypeData<'db>,
) -> bool {
    let ty = ty.expand_global_local(db);
    function.type_parameters(db).iter().any(|type_parameter| {
        let Some(generic) = type_parameter.as_generic_reference(db) else {
            return true;
        };
        let generic = InferredTypeData::Generic(generic);
        [
            generic,
            InferredTypeData::instance_of(db, generic, Box::default()),
        ]
        .into_iter()
        .any(|generic| {
            let substitution = TypeSubstitution {
                generic,
                replacement: InferredTypeData::Unknown,
            };
            !matches!(
                ty.substitute_type(db, substitution),
                TypeTransformResult::Transformed(substituted) if substituted == ty
            )
        })
    })
}

/// Returns whether `ty` is an instance of a class that is not `Array` and
/// extends no class, so no instance of it is an array.
fn is_non_array_class_instance<'db>(db: &'db dyn ModuleDb, ty: InferredTypeData<'db>) -> bool {
    let InferredTypeData::InstanceOf(instance) =
        resolve_local_type_on_demand(db, ty).expand_structural_global(db)
    else {
        return false;
    };
    let target = resolve_local_type_on_demand(db, instance.ty(db));
    !target.is_array_class(db)
        && matches!(
            target.expand_canonical_global(db),
            InferredTypeData::Class(class) if class.extends(db).is_none()
        )
}

/// Finds an own named member visible through the requested side of a class.
///
/// `mode` is omitted for object types, whose members are always selected as
/// instance properties. Accessor dereferencing remains the caller's concern.
fn find_own_member<'a>(
    members: &'a [TypeMember],
    name: &Text,
    mode: Option<MemberLookupMode>,
) -> Option<&'a TypeMember> {
    members.iter().find(|member| {
        member.has_name(name.text())
            && mode.is_none_or(|mode| match mode {
                MemberLookupMode::Value | MemberLookupMode::Constructed { remaining: 1.. } => {
                    member.is_static()
                }
                MemberLookupMode::Instance | MemberLookupMode::Constructed { remaining: 0 } => {
                    !member.is_static()
                }
            })
    })
}

fn sole_call_signature(members: &[TypeMember]) -> Result<Option<&TypeMember>, ()> {
    let mut call_signatures = members
        .iter()
        .filter(|member| member.kind.is_call_signature());
    let call_signature = call_signatures.next();
    if call_signatures.next().is_some() {
        Err(())
    } else {
        Ok(call_signature)
    }
}

fn returned_call_reference(
    js_info: &JsModuleInfo,
    return_ty: &TypeReference,
    is_async: bool,
) -> Option<TypeReference> {
    let TypeReference::Resolved(resolved) = return_ty else {
        return None;
    };
    if resolved.level() != TypeResolverLevel::Thin {
        return None;
    }
    let raw = js_info.raw_types.get(resolved.id().index())?;

    let (return_ty, raw) = if is_async {
        let RawTypeData::InstanceOf(instance) = raw else {
            return None;
        };
        let TypeReference::Qualifier(qualifier) = &instance.ty else {
            return None;
        };
        if !qualifier.is_promise() {
            return None;
        }
        let return_ty = qualifier.type_parameters.first()?;
        let TypeReference::Resolved(resolved) = return_ty else {
            return None;
        };
        if resolved.level() != TypeResolverLevel::Thin {
            return None;
        }
        let raw = js_info.raw_types.get(resolved.id().index())?;
        (return_ty, raw)
    } else {
        (return_ty, raw)
    };
    matches!(
        raw,
        RawTypeData::TypeofExpression(expression)
            if matches!(expression.as_ref(), TypeofExpression::Call(_))
    )
    .then(|| return_ty.clone())
}
