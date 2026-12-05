//! Interned compound inputs for tracked type-inference queries.
//!
//! Salsa tracks an interned input by identity. These types keep related query
//! arguments in one key without implying that the query result itself is
//! cached by interning.

use crate::ModuleInfo;
use crate::js_module_info::flow::{FlowEvolving, FlowNodeId, FlowSubjectId};
use biome_js_type_info::GlobalTypeId;
use biome_js_type_info::interned_types::{
    CallArgumentType as InferredCallArgumentType, LocalTypeId as InferredLocalTypeId,
    TypeData as InferredTypeData, TypeSubstitution as InferredTypeSubstitution,
};
use biome_rowan::{Text, TextRange};

// #region INTERNED TYPES

/// Interned input for queries that project information from one expression.
#[salsa::interned]
#[derive(Debug)]
pub struct ExpressionTypeInput<'db> {
    #[returns(copy)]
    pub module: ModuleInfo,
    /// Source location that identifies the expression in the module's raw table.
    #[returns(copy)]
    pub expression: TextRange,
}

/// Interned input for [`super::infer_binding_type`].
#[salsa::interned]
#[derive(Debug)]
pub struct BindingTypeInput<'db> {
    #[returns(copy)]
    pub module: ModuleInfo,
    /// Source range used to identify the binding.
    #[returns(copy)]
    pub range: TextRange,
}

/// Identifies a subject within one execution root, together with the type
/// that narrowing starts from.
///
/// Reads of the subject in that root share this key, and with it one solve of
/// the root's flow, when they start from the same type, whether a lookup or
/// complete module inference resolved that type.
#[salsa::interned]
#[derive(Debug)]
pub(crate) struct FlowSubjectRootInput<'db> {
    #[returns(copy)]
    pub module: ModuleInfo,
    /// Index of the execution root in the module's collected flow.
    #[returns(copy)]
    pub root: usize,
    /// Id of the subject in that root's subject table.
    #[returns(copy)]
    pub subject: FlowSubjectId,
    /// The type that narrowing starts from: the subject's declared type
    /// flattened for narrowing, or `None` when no runtime test can change that
    /// type. For a variable, lookups take it from
    /// [`super::infer_flow_binding_baseline`]. For a property path, it is the
    /// type of the member access at the read, so reads of one path can start
    /// from different types.
    #[returns(copy)]
    pub baseline: Option<InferredTypeData<'db>>,
    /// Whether the subject is a property path that is readonly at every
    /// step, so that the runtime tests that aliased conditions apply to it
    /// narrow it. Always false for other subjects and for paths that no such
    /// test narrows, so their reads share one solve.
    #[returns(copy)]
    pub readonly_path: bool,
    /// The exhaustive `switch` statements of the root, one bit each. Bit `i`
    /// stands for the statement at index `i` of the root's collected switches.
    /// The bypass of an exhaustive statement adds nothing to the subject.
    /// Only statements whose bypass reaches the read count, so the reads that
    /// no bypass reaches keep a mask of zero and share one solve.
    #[returns(copy)]
    pub exhaustive: u64,
    /// The types of the values that the writes of the subject assign, in the
    /// order of the root's collected writes of the subject. The context that
    /// reads the subject resolves them. `None` when no write with a value
    /// reduces the subject, so that other subjects keep sharing their solves.
    #[returns(copy)]
    pub assigned: Option<FlowAssignedTypes<'db>>,
    /// How the subject's type evolves with its writes, which selects the
    /// solve. With [`FlowEvolving::None`], the solve narrows `baseline` by the
    /// root's guards and writes. With the other kinds, it starts at
    /// `baseline`, which is `undefined`, and takes the subject's type from the
    /// values that the writes assign.
    #[returns(copy)]
    pub evolving: FlowEvolving,
}

/// The types of the values that the writes of one subject assign, in the
/// order of the root's collected writes of the subject; see
/// [`super::infer_flow_assigned_types`].
#[salsa::interned]
#[derive(Debug)]
pub(crate) struct FlowAssignedTypes<'db> {
    #[returns(ref)]
    pub types: Box<[InferredTypeData<'db>]>,
}

/// Identifies a subject within one execution root, whose assigned types
/// [`super::infer_flow_assigned_types`] resolves.
#[salsa::interned]
#[derive(Debug)]
pub(crate) struct FlowSubjectWritesInput<'db> {
    #[returns(copy)]
    pub module: ModuleInfo,
    /// Index of the execution root in the module's collected flow.
    #[returns(copy)]
    pub root: usize,
    /// Id of the subject in that root's subject table.
    #[returns(copy)]
    pub subject: FlowSubjectId,
}

/// Identifies one `switch` statement of an execution root, for the query
/// that returns whether the statement is exhaustive
/// ([`super::infer_flow_switch_exhaustive`]).
#[salsa::interned]
#[derive(Debug)]
pub(crate) struct FlowSwitchInput<'db> {
    #[returns(copy)]
    pub module: ModuleInfo,
    /// Index of the execution root in the module's collected flow.
    #[returns(copy)]
    pub root: usize,
    /// Index of the statement in that root's collected switches.
    #[returns(copy)]
    pub switch: u32,
}

/// Identifies a subject's incoming state at one point of its execution root.
#[salsa::interned]
#[derive(Debug)]
pub(crate) struct FlowSubjectTypeInput<'db> {
    /// The subject, its root, and the type that narrowing starts from.
    #[returns(copy)]
    pub states: FlowSubjectRootInput<'db>,
    /// Node index in that root's flow graph.
    #[returns(copy)]
    pub point: FlowNodeId,
}

/// Interned input for [`super::infer_local_type`].
#[salsa::interned]
#[derive(Debug)]
pub struct LocalTypeInput<'db> {
    #[returns(copy)]
    pub module: ModuleInfo,
    #[returns(copy)]
    pub type_id: InferredLocalTypeId,
}

/// Interned input for [`super::infer_binding_type_with_import_budget`].
#[salsa::interned]
#[derive(Debug)]
pub(crate) struct BindingTypeWithImportBudgetInput<'db> {
    #[returns(copy)]
    pub lookup: BindingTypeInput<'db>,
    #[returns(copy)]
    pub remaining: u8,
}

/// Interned input for [`super::infer_local_type_with_import_budget`].
#[salsa::interned]
#[derive(Debug)]
pub(crate) struct LocalTypeWithImportBudgetInput<'db> {
    #[returns(copy)]
    pub lookup: LocalTypeInput<'db>,
    #[returns(copy)]
    pub remaining: u8,
}

/// Interned input for [`super::infer_call_expression_type`].
#[salsa::interned]
#[derive(Debug)]
pub struct CallExpressionTypeInput<'db> {
    /// Module used to resolve local callee and return types.
    #[returns(copy)]
    pub module: ModuleInfo,
    #[returns(copy)]
    pub callee: InferredTypeData<'db>,
    /// Definite positional argument types in source order.
    pub args: Box<[InferredTypeData<'db>]>,
}

/// Interned input for [`super::resolve_callable_function`].
#[salsa::interned]
#[derive(Debug)]
pub(crate) struct CallableFunctionInput<'db> {
    #[returns(copy)]
    pub ty: InferredTypeData<'db>,
}

/// Interned input for [`super::substitute_types`].
#[salsa::interned]
#[derive(Debug)]
pub(crate) struct TypeSubstitutionInput<'db> {
    #[returns(copy)]
    pub ty: InferredTypeData<'db>,
    pub substitutions: Box<[InferredTypeSubstitution<'db>]>,
}

/// Interned input for call and constructor argument-type inference.
#[salsa::interned]
#[derive(Debug)]
pub struct CallArgumentTypeInput<'db> {
    #[returns(copy)]
    pub callee: InferredTypeData<'db>,
    /// Source arguments in order, including unexpanded spread arguments.
    pub args: Box<[InferredCallArgumentType<'db>]>,
    /// Index of the source argument whose expected type is requested.
    #[returns(copy)]
    pub argument_index: usize,
}

/// Interned input for [`super::normalize_member_type`].
#[salsa::interned]
#[derive(Debug)]
pub(crate) struct MemberTypeInput<'db> {
    #[returns(copy)]
    pub ty: InferredTypeData<'db>,
}

/// Interned input for [`super::normalize_type`].
#[salsa::interned]
#[derive(Debug)]
pub struct NormalizeTypeInput<'db> {
    /// Module used to resolve local type handles.
    #[returns(copy)]
    pub module: ModuleInfo,
    #[returns(copy)]
    pub ty: InferredTypeData<'db>,
}

/// Interned input for [`super::augmentations::augmentation_target`]: a name
/// that an augmentation of a module declares.
///
/// The name borrows the source text of the augmentation, so interning it
/// allocates no string.
#[salsa::interned]
#[derive(Debug)]
pub(crate) struct AugmentedExportInput<'db> {
    /// The module that the augmentation names.
    #[returns(copy)]
    pub module: ModuleInfo,
    /// The name of the interface that the augmentation declares.
    pub name: Text,
}

/// Interned input for [`super::augmentations::global_type_contributions`].
#[salsa::interned]
#[derive(Debug)]
pub(crate) struct GlobalTypeContributionsInput<'db> {
    #[returns(copy)]
    pub id: GlobalTypeId,
}

/// Interned input for [`super::global_name_declaration`]: the name of a
/// global that the standard library doesn't declare. The name borrows the
/// source text that refers to the global.
#[salsa::interned]
#[derive(Debug)]
pub(crate) struct GlobalNameInput<'db> {
    pub name: Text,
}

// #endregion
