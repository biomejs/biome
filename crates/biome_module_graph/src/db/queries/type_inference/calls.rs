//! Call and constructor inference queries.
//!
//! Call matching is needed both by these tracked queries and by expression
//! inference, which already runs inside a broader query. The tracked entry
//! points define the incremental inputs and adapt matching results for their
//! callers. The reusable matching code lives in [`implementation`].

mod implementation;

pub(in crate::db) use implementation::{
    ResolvedCallArgument, collect_callback_return_replacements,
    infer_call_expression_return_type_from_args,
};

use self::implementation::{
    infer_call_expression_return_type,
    infer_constructor_argument_type as infer_constructor_argument_type_impl,
    infer_function_argument_type, resolve_callable_function_impl, resolved_call_arguments,
};
use super::{
    CallArgumentTypeInput, CallExpressionTypeInput, CallableFunctionInput, NormalizeTypeInput,
    normalize_type,
};
use crate::ModuleDb;
use crate::type_inference::profiling::{
    TypeInferenceProfileOrigin, TypeInferenceQueryKind, execute_query,
};
use biome_js_type_info::interned_types::{
    InternedFunction as InferredFunction, TypeData as InferredTypeData,
};

// #region CALL INFERENCE QUERIES

/// Infers the return type of a call expression.
///
/// The callee and final return type are normalized in `input.module`. The
/// query accepts plain positional arguments and supports functions, callable
/// interfaces, classes, objects, and unions of callable types. Overloads are
/// tested in declaration order. If no supported signature matches, the result
/// is `Unknown`.
///
/// In this example, the inferred type of `result` is `number`.
///
/// ```ts
/// declare function parse(value: string): number;
/// const result = parse("1");
/// ```
#[salsa::tracked(returns(copy))]
pub fn infer_call_expression_type<'db>(
    db: &'db dyn ModuleDb,
    input: CallExpressionTypeInput<'db>,
) -> InferredTypeData<'db> {
    execute_query(
        TypeInferenceQueryKind::Calls,
        TypeInferenceProfileOrigin::Inherited,
        "infer_call_expression_type",
        || {
            let module = input.module(db);
            let callee = normalize_type(db, NormalizeTypeInput::new(db, module, input.callee(db)));
            let args = input.args(db);
            let ty = infer_call_expression_return_type(db, callee, args);

            normalize_type(db, NormalizeTypeInput::new(db, module, ty))
        },
    )
}

/// Infers the expected parameter type for one call argument.
///
/// `input.argument_index` refers to the source argument before tuple spreads
/// are expanded. The requested argument is ignored while overload candidates
/// are checked because its expected type is the result being inferred. Other
/// arguments still select among overloads. Returns `None` when no supported
/// call signature can provide an expected type.
///
/// In this example, the expected type of the second argument is `() => void`.
///
/// ```ts
/// declare function consume(value: string, callback: () => void): void;
/// consume("value", async () => {});
/// ```
#[salsa::tracked(returns(copy), cycle_result=infer_argument_type_cycle_result)]
pub fn infer_call_argument_type<'db>(
    db: &'db dyn ModuleDb,
    input: CallArgumentTypeInput<'db>,
) -> Option<InferredTypeData<'db>> {
    execute_query(
        TypeInferenceQueryKind::Calls,
        TypeInferenceProfileOrigin::Inherited,
        "infer_call_argument_type",
        || {
            let (args, argument_index) =
                resolved_call_arguments(db, input.args(db), input.argument_index(db));
            infer_function_argument_type(db, input.callee(db), &args, argument_index)
        },
    )
}

/// Infers the expected constructor parameter type for one argument.
///
/// This has the same argument-index and overload-selection behavior as
/// [`infer_call_argument_type`], but searches constructor signatures. It
/// follows supported local, global, instance, union, and `typeof` wrappers.
/// Returns `None` when no supported signature can provide an expected type.
///
/// In this example, the expected type of the argument is `() => void`.
///
/// ```ts
/// declare class Job {
///     constructor(callback: () => void);
/// }
/// new Job(async () => {});
/// ```
#[salsa::tracked(returns(copy), cycle_result=infer_argument_type_cycle_result)]
pub fn infer_constructor_argument_type<'db>(
    db: &'db dyn ModuleDb,
    input: CallArgumentTypeInput<'db>,
) -> Option<InferredTypeData<'db>> {
    execute_query(
        TypeInferenceQueryKind::Calls,
        TypeInferenceProfileOrigin::Inherited,
        "infer_constructor_argument_type",
        || {
            let (args, argument_index) =
                resolved_call_arguments(db, input.args(db), input.argument_index(db));
            let ty =
                infer_constructor_argument_type_impl(db, input.callee(db), &args, argument_index)?;
            Some(ty.expand_canonical_global(db))
        },
    )
}

/// Finds the function a value of type `input.ty` can be called as.
///
/// A class or interface instance contributes its type arguments, so a callable
/// reached through `InstanceOf` describes its parameters and return type in
/// terms of the arguments the instance was built with. A union with `null` or
/// `undefined` unwraps to its single remaining non-nullish member so optional
/// or nullable callbacks (such as `((reason: unknown) => T) | null | undefined`)
/// still resolve. Every other wrapper, and the shapes that are too ambiguous to
/// resolve, are described on [`super::resolve_callable_type`]. Returns `None`
/// for those shapes and when resolving the callee re-enters this query for the
/// same type.
///
/// In this example, calling `format` uses the signature
/// `(value: number) => string`:
///
/// ```ts
/// interface Formatter<T> {
///     (value: T): string;
/// }
/// declare const format: Formatter<number>;
/// ```
#[salsa::tracked(returns(copy), cycle_result=resolve_callable_function_cycle_result)]
pub(in crate::db) fn resolve_callable_function<'db>(
    db: &'db dyn ModuleDb,
    input: CallableFunctionInput<'db>,
) -> Option<InferredFunction<'db>> {
    execute_query(
        TypeInferenceQueryKind::Calls,
        TypeInferenceProfileOrigin::Inherited,
        "resolve_callable_function",
        || resolve_callable_function_impl(db, input.ty(db)),
    )
}

/// Fast entry point for [`resolve_callable_function`] that avoids interning a
/// Salsa query input for functions and types that cannot resolve to callables.
#[inline]
pub(in crate::db) fn resolve_callable_function_for_type<'db>(
    db: &'db dyn ModuleDb,
    ty: InferredTypeData<'db>,
) -> Option<InferredFunction<'db>> {
    match ty {
        InferredTypeData::Function(function) => Some(function),
        InferredTypeData::Local(_)
        | InferredTypeData::GlobalType(_)
        | InferredTypeData::GlobalLocal(_)
        | InferredTypeData::Union(_)
        | InferredTypeData::InstanceOf(_)
        | InferredTypeData::Interface(_)
        | InferredTypeData::Object(_)
        | InferredTypeData::Literal(_)
        | InferredTypeData::TypeofType(_)
        | InferredTypeData::TypeofValue(_) => {
            resolve_callable_function(db, CallableFunctionInput::new(db, ty))
        }
        _ => None,
    }
}

// #endregion

// #region CYCLE RESULTS

/// A callee whose resolution depends on its own call signature has no
/// resolvable signature.
fn resolve_callable_function_cycle_result<'db>(
    _db: &'db dyn ModuleDb,
    _id: salsa::Id,
    _input: CallableFunctionInput<'db>,
) -> Option<InferredFunction<'db>> {
    None
}

/// A callback parameter typed from its call re-enters argument inference when
/// a sibling argument depends on that parameter; the expected type is then
/// unknown.
fn infer_argument_type_cycle_result<'db>(
    _db: &'db dyn ModuleDb,
    _id: salsa::Id,
    _input: CallArgumentTypeInput<'db>,
) -> Option<InferredTypeData<'db>> {
    None
}

// #endregion
