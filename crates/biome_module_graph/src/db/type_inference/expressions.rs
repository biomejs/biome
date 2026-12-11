use super::{
    collected_type_result,
    lookup::{
        MemberLookupKey, MemberLookupMode, MemberLookupResolver, apply_substitutions,
        evaluate_mapped_type_with_resolver, find_member_key_type_with_resolver,
        find_member_type_with_resolver, substitutions_for_instance,
    },
    resolver::ResolutionCtx,
};
use crate::db::queries::{
    CallArgumentTypeInput, CallableFunctionInput, MemberTypeInput, ResolvedCallArgument,
    infer_call_argument_type, infer_call_expression_return_type_from_args,
    infer_constructor_argument_type, member_type_needs_normalization, normalize_member_type,
    resolve_callable_function,
};
use biome_js_semantic::ScopeId;
use biome_js_type_info::{
    CallArgumentType as RawCallArgumentType, DestructureField as RawDestructureField,
    Literal as RawLiteral, ObjectKind, Path, RawTypeData, TypeId, TypeReference,
    TypeReferenceQualifier, TypeResolverLevel, TypeofExpression as RawTypeofExpression,
    global_type_id_for_qualifier, global_types,
    interned_types::{
        CallArgumentType as InferredCallArgumentType, ClassParents, ConditionalSubset,
        ConditionalType, InternedClass as InferredClass,
        InternedConstructor as InferredConstructor, InternedFunction as InferredFunction,
        InternedGenericTypeParameter as InferredGenericTypeParameter,
        InternedIntersection as InferredIntersection, InternedLiteral as InferredInternedLiteral,
        InternedMappedType as InferredMappedType, InternedTuple as InferredTuple,
        InternedTypeInstance as InferredTypeInstance, Literal as InferredLiteral,
        LocalTypeHandle as InferredLocalTypeHandle,
        NamedFunctionParameter as InferredNamedFunctionParameter, ReturnType as InferredReturnType,
        TupleElementType as InferredTupleElementType, TypeData as InferredTypeData,
        TypeMember as InferredTypeMember, TypeofExpression as InferredTypeofExpression,
    },
    literal::NumberLiteral,
};
use biome_rowan::Text;
use rustc_hash::FxHashSet;

const MAX_CONDITIONAL_TYPE_STEPS: usize = 1024;
const MAX_CONDITIONAL_FILTER_STEPS: usize = 1024;
/// Maximum number of types, such as conditional types and union members,
/// visited to find the type of a unary operand.
const MAX_CONDITIONAL_BRANCH_STEPS: usize = 64;
const MAX_PROMISE_UNWRAP_STEPS: usize = 64;
const MAX_REST_MEMBER_STEPS: usize = 1024;
/// Limits the members of a union whose rest objects are computed one by one.
const MAX_REST_UNION_MEMBERS: usize = 64;
const MAX_AWAIT_EXPRESSION_STEPS: usize = 1024;
const MAX_CALL_CALLEE_STEPS: usize = 64;
const MAX_ELEMENT_INDEX_STEPS: usize = 1024;
const MAX_PROPERTY_KEY_STEPS: usize = 64;
// Bounds the nested object and array expressions of an argument whose
// literal types `resolve_literal_argument` keeps.
const MAX_LITERAL_ARGUMENT_DEPTH: usize = 64;

/// `Promise.prototype` methods that receive synthesized signatures during
/// member lookup, parsed from the member name.
#[derive(Clone, Copy)]
enum PromiseInstanceMethod {
    Catch,
    Finally,
    Then,
}

impl std::str::FromStr for PromiseInstanceMethod {
    type Err = ();

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "catch" => Ok(Self::Catch),
            "finally" => Ok(Self::Finally),
            "then" => Ok(Self::Then),
            _ => Err(()),
        }
    }
}

impl<'db> MemberLookupResolver<'db> for ResolutionCtx<'db, '_> {
    fn resolve_type(
        &mut self,
        _db: &'db dyn crate::ModuleDb,
        ty: InferredTypeData<'db>,
    ) -> InferredTypeData<'db> {
        self.resolve_inferred_type(ty)
    }

    fn finalize_member_type(
        &mut self,
        db: &'db dyn crate::ModuleDb,
        ty: InferredTypeData<'db>,
        is_optional: bool,
        substitutions: &[biome_js_type_info::interned_types::TypeSubstitution<'db>],
        crossed_instance: bool,
    ) -> InferredTypeData<'db> {
        if biome_js_type_info::interned_types::well_known_symbol_name(ty).is_some() {
            return self.member_type(ty, is_optional);
        }
        if let Some(ty) = self.inherited_promise_instance_method_type(ty, substitutions) {
            return self.member_type(ty, false);
        }
        let ty = if crossed_instance {
            self.resolve_member_references(ty)
        } else {
            ty
        };
        let ty = apply_substitutions(db, ty, substitutions);
        let ty = if member_type_needs_normalization(ty) {
            match normalize_member_type(db, MemberTypeInput::new(db, ty)) {
                Some(ty) => ty,
                None => return InferredTypeData::Unknown,
            }
        } else {
            ty
        };
        self.member_type(ty, is_optional)
    }

    fn evaluate_mapped_type(
        &mut self,
        db: &'db dyn crate::ModuleDb,
        mapped: InferredMappedType<'db>,
        substitutions: &[biome_js_type_info::interned_types::TypeSubstitution<'db>],
    ) -> Option<InferredTypeData<'db>> {
        let key = (mapped, substitutions.to_vec());
        if let Some(evaluated) = self.mapped_types.get(&key) {
            return *evaluated;
        }
        let in_progress_reads = self.in_progress_reads.get();
        let evaluated = evaluate_mapped_type_with_resolver(db, self, mapped, substitutions);
        if self.in_progress_reads.get() == in_progress_reads {
            self.mapped_types.insert(key, evaluated);
        }
        evaluated
    }
}

impl<'db> ResolutionCtx<'db, '_> {
    pub(in crate::db::type_inference) fn resolve_typeof_expression(
        &mut self,
        expression: &RawTypeofExpression,
    ) -> Option<InferredTypeData<'db>> {
        match expression {
            RawTypeofExpression::Addition(expression) => {
                let left = self.resolve(&expression.left);
                let right = self.resolve(&expression.right);
                self.resolve_addition_expression(left, right)
            }
            RawTypeofExpression::Await(expression) => {
                let argument = self.resolve(&expression.argument);
                self.resolve_await_expression(argument)
            }
            RawTypeofExpression::BitwiseNot(expression) => {
                let argument = self.resolve(&expression.argument);
                Some(self.resolve_number_or_bigint_unary_expression(argument))
            }
            RawTypeofExpression::Call(expression) => {
                let callee = self.resolve(&expression.callee);
                Some(self.resolve_call_expression(
                    callee,
                    &expression.arguments,
                    &expression.callee,
                ))
            }
            RawTypeofExpression::CallArgument(expression) => {
                let callee = self.resolve(&expression.callee);
                // The other arguments only select the signature, so the
                // literal types of their object properties are kept, as
                // TypeScript keeps them for a parameter with literal types.
                let arguments = expression
                    .arguments
                    .iter()
                    .map(|argument| match argument {
                        RawCallArgumentType::Argument(ty) => InferredCallArgumentType::Argument(
                            self.resolve_literal_argument(ty, MAX_LITERAL_ARGUMENT_DEPTH),
                        ),
                        RawCallArgumentType::Spread(ty) => {
                            InferredCallArgumentType::Spread(self.resolve(ty))
                        }
                    })
                    .collect();
                self.resolve_call_argument(
                    callee,
                    arguments,
                    expression.index,
                    expression.is_constructor,
                )
            }
            RawTypeofExpression::Parameter(expression) => {
                let function = self.resolve(&expression.function);
                self.resolve_parameter(function, expression.index, expression.has_initializer)
            }
            RawTypeofExpression::ComputedMember(expression) => {
                let object = self.resolve_static_member_object(&expression.object);
                let member = self.resolve(&expression.member);
                self.resolve_computed_member_expression(object, member)
                    .map(|result| {
                        if expression.is_optional_chain {
                            self.optional_chain_result(object, result)
                        } else {
                            result
                        }
                    })
            }
            RawTypeofExpression::Conditional(expression) => {
                let consequent = self.resolve(&expression.consequent);
                let alternate = self.resolve(&expression.alternate);
                Some(self.resolve_conditional_expression(consequent, alternate))
            }
            RawTypeofExpression::DefaultedParameter(expression) => {
                let ty = self.resolve(&expression.ty);
                let default = self.resolve(&expression.default);
                Some(self.defaulted_parameter_type(ty, default))
            }
            RawTypeofExpression::Destructure(expression) => {
                if self.import_resolution.is_on_demand()
                    && let RawDestructureField::Name {
                        name,
                        has_initializer,
                    } = &expression.destructure_field
                    && let Some(ty) = self.resolve_namespace_import_member(&expression.ty, name)
                {
                    return Some(self.destructured_type(ty, *has_initializer));
                }
                let subject = self.resolve(&expression.ty);
                self.resolve_destructure_field(subject, &expression.destructure_field)
            }
            RawTypeofExpression::Index(expression) => {
                let object = self.resolve(&expression.object);
                self.resolve_element_type_at_index(object, expression.index)
            }
            RawTypeofExpression::OptionalChainIndex(expression) => {
                let object = self.resolve(&expression.object);
                self.resolve_element_type_at_index(object, expression.index)
                    .map(|result| self.optional_chain_result(object, result))
            }
            RawTypeofExpression::IterableValueOf(expression) => {
                let ty = self.resolve(&expression.ty);
                self.resolve_iterable_value_type(ty)
            }
            RawTypeofExpression::LogicalAnd(expression) => {
                let left = self.resolve(&expression.left);
                let right = self.resolve(&expression.right);
                self.resolve_logical_and_expression(left, right)
            }
            RawTypeofExpression::LogicalOr(expression) => {
                let left = self.resolve(&expression.left);
                let right = self.resolve(&expression.right);
                self.resolve_logical_or_expression(left, right)
            }
            RawTypeofExpression::New(expression) => {
                let callee = self.resolve(&expression.callee);
                let arguments = if self.has_const_call_parameters(callee) {
                    self.resolve_const_call_arguments(&expression.arguments)
                } else {
                    self.resolve_call_arguments(&expression.arguments)
                };
                self.resolve_new_expression(callee, &arguments)
            }
            RawTypeofExpression::NullishCoalescing(expression) => {
                let left = self.resolve(&expression.left);
                let right = self.resolve(&expression.right);
                self.resolve_nullish_coalescing_expression(left, right)
            }
            RawTypeofExpression::StaticMember(expression) => {
                if self.import_resolution.is_on_demand()
                    && let Some(ty) =
                        self.resolve_namespace_import_member(&expression.object, &expression.member)
                {
                    return Some(ty);
                }
                let object = self.resolve_static_member_object(&expression.object);
                self.resolve_static_member_expression(object, expression.member.text())
            }
            RawTypeofExpression::OptionalChainStaticMember(expression) => {
                if self.import_resolution.is_on_demand()
                    && let Some(ty) =
                        self.resolve_namespace_import_member(&expression.object, &expression.member)
                {
                    return Some(ty);
                }
                let object = self.resolve_static_member_object(&expression.object);
                self.resolve_static_member_expression(object, expression.member.text())
                    .map(|result| self.optional_chain_result(object, result))
            }
            RawTypeofExpression::Super(expression) => {
                let parent = self.resolve(&expression.parent);
                Some(self.resolve_super_expression(parent))
            }
            RawTypeofExpression::This(expression) => {
                let parent = self.resolve_this_parent(&expression.parent);
                Some(self.resolve_this_expression(parent))
            }
            RawTypeofExpression::Typeof(expression) => {
                let argument = self.resolve(&expression.argument);
                Some(self.resolve_typeof_operator(argument))
            }
            RawTypeofExpression::UnaryMinus(expression) => {
                let argument = self.resolve(&expression.argument);
                Some(self.resolve_number_or_bigint_unary_expression(argument))
            }
            RawTypeofExpression::WidenedLiteral(expression) => {
                Some(self.resolve_widened_literal(expression))
            }
            RawTypeofExpression::ImplicitReturn(expression) => {
                Some(self.resolve_implicit_return(expression))
            }
            RawTypeofExpression::InferredPredicate(expression) => {
                Some(self.resolve_inferred_predicate(expression.function))
            }
        }
    }

    pub(in crate::db::type_inference) fn resolve_inferred_typeof_expression(
        &mut self,
        expression: &InferredTypeofExpression<'db>,
    ) -> Option<InferredTypeData<'db>> {
        match expression {
            InferredTypeofExpression::Addition(expression) => {
                self.resolve_addition_expression(expression.left, expression.right)
            }
            InferredTypeofExpression::Await(expression) => {
                self.resolve_await_expression(expression.argument)
            }
            InferredTypeofExpression::BitwiseNot(expression) => {
                Some(self.resolve_number_or_bigint_unary_expression(expression.argument))
            }
            InferredTypeofExpression::Call(expression) => Some(
                self.resolve_inferred_call_expression(expression.callee, &expression.arguments),
            ),
            InferredTypeofExpression::CallArgument(expression) => self.resolve_call_argument(
                expression.callee,
                expression.arguments.clone(),
                expression.index,
                expression.is_constructor,
            ),
            InferredTypeofExpression::Parameter(expression) => self.resolve_parameter(
                expression.function,
                expression.index,
                expression.has_initializer,
            ),
            InferredTypeofExpression::ComputedMember(expression) => self
                .resolve_computed_member_expression(expression.object, expression.member)
                .map(|result| {
                    if expression.is_optional_chain {
                        self.optional_chain_result(expression.object, result)
                    } else {
                        result
                    }
                }),
            InferredTypeofExpression::Conditional(expression) => Some(
                self.resolve_conditional_expression(expression.consequent, expression.alternate),
            ),
            InferredTypeofExpression::DefaultedParameter(expression) => {
                Some(self.defaulted_parameter_type(expression.ty, expression.default))
            }
            InferredTypeofExpression::Destructure(expression) => {
                self.resolve_destructure_field(expression.ty, &expression.destructure_field)
            }
            InferredTypeofExpression::Index(expression) => {
                self.resolve_element_type_at_index(expression.object, expression.index)
            }
            InferredTypeofExpression::OptionalChainIndex(expression) => self
                .resolve_element_type_at_index(expression.object, expression.index)
                .map(|result| self.optional_chain_result(expression.object, result)),
            InferredTypeofExpression::IterableValueOf(expression) => {
                self.resolve_iterable_value_type(expression.ty)
            }
            InferredTypeofExpression::LogicalAnd(expression) => {
                self.resolve_logical_and_expression(expression.left, expression.right)
            }
            InferredTypeofExpression::LogicalOr(expression) => {
                self.resolve_logical_or_expression(expression.left, expression.right)
            }
            InferredTypeofExpression::New(expression) => {
                let arguments = self.resolve_inferred_call_arguments(&expression.arguments);
                self.resolve_new_expression(expression.callee, &arguments)
            }
            InferredTypeofExpression::NullishCoalescing(expression) => {
                self.resolve_nullish_coalescing_expression(expression.left, expression.right)
            }
            InferredTypeofExpression::StaticMember(expression) => {
                self.resolve_static_member_expression(expression.object, expression.member.text())
            }
            InferredTypeofExpression::OptionalChainStaticMember(expression) => self
                .resolve_static_member_expression(expression.object, expression.member.text())
                .map(|result| self.optional_chain_result(expression.object, result)),
            InferredTypeofExpression::Super(expression) => {
                Some(self.resolve_super_expression(expression.parent))
            }
            InferredTypeofExpression::This(expression) => {
                Some(self.resolve_this_expression(expression.parent))
            }
            InferredTypeofExpression::Typeof(expression) => {
                Some(self.resolve_typeof_operator(expression.argument))
            }
            InferredTypeofExpression::UnaryMinus(expression) => {
                Some(self.resolve_number_or_bigint_unary_expression(expression.argument))
            }
            // The raw expressions that the value came from are gone, so
            // every literal type is widened, which is never narrower than
            // widening only the fresh ones.
            InferredTypeofExpression::WidenedLiteral(expression) => {
                Some(self.widen_all_literals(expression.value, expression.is_return_type))
            }
        }
    }

    /// Returns the union of `consequent` and `alternate`, the types of the
    /// branches of a conditional expression, whatever the test, as TypeScript
    /// does. Both branches count even when the test is always truthy or
    /// always falsy, so `true ? 1 : "s"` is `1 | "s"`. A branch of type
    /// `never`, such as a call to a function that never returns, adds
    /// nothing, so `x ? 1 : fail()` is `1`.
    fn resolve_conditional_expression(
        &self,
        consequent: InferredTypeData<'db>,
        alternate: InferredTypeData<'db>,
    ) -> InferredTypeData<'db> {
        InferredTypeData::union_from_types(self.db, Vec::from([consequent, alternate]))
    }

    fn resolve_logical_and_expression(
        &mut self,
        left: InferredTypeData<'db>,
        right: InferredTypeData<'db>,
    ) -> Option<InferredTypeData<'db>> {
        let conditional = self.conditional_type(left);
        if conditional.is_falsy() {
            Some(left)
        } else if conditional.is_truthy() {
            Some(right)
        } else {
            conditional.is_inferred().then(|| {
                let left = self
                    .filter_type_to_subset(left, ConditionalSubset::Falsy)
                    .unwrap_or(left);
                InferredTypeData::union_from_types(self.db, Vec::from([left, right]))
            })
        }
    }

    fn resolve_logical_or_expression(
        &mut self,
        left: InferredTypeData<'db>,
        right: InferredTypeData<'db>,
    ) -> Option<InferredTypeData<'db>> {
        let conditional = self.conditional_type(left);
        if conditional.is_truthy() {
            Some(left)
        } else if conditional.is_falsy() {
            Some(right)
        } else {
            conditional.is_inferred().then(|| {
                let left = self
                    .filter_type_to_subset(left, ConditionalSubset::Truthy)
                    .unwrap_or(left);
                InferredTypeData::union_from_types(self.db, Vec::from([left, right]))
            })
        }
    }

    fn resolve_nullish_coalescing_expression(
        &mut self,
        left: InferredTypeData<'db>,
        right: InferredTypeData<'db>,
    ) -> Option<InferredTypeData<'db>> {
        let conditional = self.conditional_type(left);
        if conditional.is_non_nullish() {
            Some(left)
        } else if conditional.is_nullish() {
            Some(right)
        } else {
            conditional.is_inferred().then(|| {
                let left = self
                    .filter_type_to_subset(left, ConditionalSubset::NonNullish)
                    .unwrap_or(left);
                InferredTypeData::union_from_types(self.db, Vec::from([left, right]))
            })
        }
    }

    fn resolve_call_expression(
        &mut self,
        callee: InferredTypeData<'db>,
        arguments: &[RawCallArgumentType],
        raw_callee: &TypeReference,
    ) -> InferredTypeData<'db> {
        self.resolve_call_expression_with_overrides(callee, arguments, &[], raw_callee, None)
    }

    /// Returns the type of the object that the callee whose collected type
    /// is `callee` reads its function from, as `xs` in `xs.filter(isString)`,
    /// or `None` for a callee that is no static member access.
    pub(super) fn callee_receiver(
        &mut self,
        callee: &TypeReference,
    ) -> Option<InferredTypeData<'db>> {
        let TypeReference::Resolved(biome_js_type_info::RawTypeId::Local(id)) = callee else {
            return None;
        };
        let RawTypeData::TypeofExpression(expression) = self.js_info.raw_types.get(id.index())?
        else {
            return None;
        };
        let (RawTypeofExpression::StaticMember(member)
        | RawTypeofExpression::OptionalChainStaticMember(member)) = expression.as_ref()
        else {
            return None;
        };
        let object = member.object.clone();
        Some(self.resolve(&object))
    }

    /// Infers the result of a call to `callee` with `arguments`, where each
    /// type of `overrides` replaces the type of the argument at its index.
    /// The object that a method is read from, which call inference asks for
    /// (see [`infer_call_expression_return_type_from_args`]), is `receiver`,
    /// the object's type where `callee` was read from a narrowed object, and
    /// otherwise the ordinary type of the object that the collected callee,
    /// `raw_callee`, reads.
    pub(super) fn resolve_call_expression_with_overrides(
        &mut self,
        callee: InferredTypeData<'db>,
        arguments: &[RawCallArgumentType],
        overrides: &[Option<InferredTypeData<'db>>],
        raw_callee: &TypeReference,
        receiver: Option<InferredTypeData<'db>>,
    ) -> InferredTypeData<'db> {
        let callee = self.resolve_call_callee(callee);
        let mut args = if self.has_const_call_parameters(callee) {
            self.resolve_const_call_arguments(arguments)
        } else if let InferredTypeData::Function(function) = callee
            && arguments
                .iter()
                .all(|argument| matches!(argument, RawCallArgumentType::Argument(_)))
            && function
                .parameters(self.db)
                .iter()
                .all(|parameter| !parameter.is_rest())
        {
            self.resolve_function_call_arguments(function, arguments)
        } else {
            self.resolve_call_arguments(arguments)
        };
        for (argument, replacement) in args.iter_mut().zip(overrides) {
            if let Some(ty) = replacement {
                *argument = match argument {
                    ResolvedCallArgument::ConstArgument { .. } => {
                        ResolvedCallArgument::ConstArgument {
                            ty: *ty,
                            const_ty: *ty,
                        }
                    }
                    ResolvedCallArgument::Argument(_)
                    | ResolvedCallArgument::WidenedArgument { .. }
                    | ResolvedCallArgument::Optional(_)
                    | ResolvedCallArgument::Spread(_) => ResolvedCallArgument::Argument(*ty),
                };
            }
        }
        let db = self.db;
        infer_call_expression_return_type_from_args(db, callee, &args, &mut || {
            receiver.or_else(|| self.callee_receiver(raw_callee))
        })
    }

    fn has_const_call_parameters(&mut self, callee: InferredTypeData<'db>) -> bool {
        let mut pending = vec![callee];
        for _ in 0..MAX_CALL_CALLEE_STEPS {
            let Some(ty) = pending.pop() else {
                return false;
            };
            match self.resolve_call_callee(ty) {
                InferredTypeData::Generic(generic) if generic.is_const(self.db) => return true,
                InferredTypeData::Function(function) => {
                    pending.extend(function.type_parameters(self.db))
                }
                InferredTypeData::Constructor(constructor) => {
                    pending.extend(constructor.type_parameters(self.db))
                }
                InferredTypeData::InstanceOf(instance) => pending.push(instance.ty(self.db)),
                InferredTypeData::Class(class) => {
                    pending.extend(class.type_parameters(self.db));
                    pending.extend(
                        class
                            .members(self.db)
                            .iter()
                            .filter(|member| {
                                member.kind.is_call_signature() || member.kind.is_constructor()
                            })
                            .map(|member| member.ty),
                    );
                }
                InferredTypeData::Interface(interface) => pending.extend(
                    interface
                        .members(self.db)
                        .iter()
                        .filter(|member| {
                            member.kind.is_call_signature() || member.kind.is_constructor()
                        })
                        .map(|member| member.ty),
                ),
                InferredTypeData::Object(object) => pending.extend(
                    object
                        .members(self.db)
                        .iter()
                        .filter(|member| {
                            member.kind.is_call_signature() || member.kind.is_constructor()
                        })
                        .map(|member| member.ty),
                ),
                InferredTypeData::Union(union) => pending.extend(union.types(self.db)),
                InferredTypeData::Unknown
                | InferredTypeData::Global
                | InferredTypeData::BigInt
                | InferredTypeData::Boolean
                | InferredTypeData::Null
                | InferredTypeData::Number
                | InferredTypeData::String
                | InferredTypeData::Symbol
                | InferredTypeData::Undefined
                | InferredTypeData::Conditional
                | InferredTypeData::Module(_)
                | InferredTypeData::Namespace(_)
                | InferredTypeData::Tuple(_)
                | InferredTypeData::Generic(_)
                | InferredTypeData::Local(_)
                | InferredTypeData::GlobalType(_)
                | InferredTypeData::GlobalLocal(_)
                | InferredTypeData::IndexedAccess(_)
                | InferredTypeData::MappedType(_)
                | InferredTypeData::Extends(_)
                | InferredTypeData::Intersection(_)
                | InferredTypeData::TypeOperator(_)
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
                | InferredTypeData::VoidKeyword => {}
            }
        }
        true
    }

    fn resolve_const_call_arguments(
        &mut self,
        arguments: &[RawCallArgumentType],
    ) -> Vec<ResolvedCallArgument<'db>> {
        let mut args = Vec::new();
        for argument in arguments {
            match argument {
                RawCallArgumentType::Argument(reference) => {
                    let ty = self.resolve(reference);
                    let const_ty = self.resolve_const_argument(reference, 64, &mut 1024);
                    args.push(ResolvedCallArgument::ConstArgument { ty, const_ty });
                }
                RawCallArgumentType::Spread(reference) => {
                    let ty = self.resolve(reference);
                    self.push_spread_argument(ty, &mut args);
                }
            }
        }
        args
    }

    /// Preserves literals only inside inline object and array expressions. Named
    /// references use normal resolution so existing variables retain their types.
    fn resolve_const_argument(
        &mut self,
        reference: &TypeReference,
        depth: usize,
        remaining: &mut usize,
    ) -> InferredTypeData<'db> {
        if depth == 0 || *remaining == 0 {
            return InferredTypeData::Unknown;
        }
        *remaining -= 1;
        let TypeReference::Resolved(id) = reference else {
            return self.resolve(reference);
        };
        if id.level() != TypeResolverLevel::Thin || self.js_info.is_named_type(id.id()) {
            return self.resolve(reference);
        }
        let Some(mut raw) = self.js_info.raw_types.get(id.id().index()).cloned() else {
            return InferredTypeData::Unknown;
        };
        if let RawTypeData::TypeofExpression(expression) = &raw
            && let RawTypeofExpression::UnaryMinus(unary) = expression.as_ref()
            && unary.is_literal_argument
            && let TypeReference::Resolved(biome_js_type_info::RawTypeId::Local(argument)) =
                &unary.argument
            && let Some(RawTypeData::Literal(literal)) =
                self.js_info.raw_types.get(argument.index())
        {
            let literal = match literal.as_ref() {
                RawLiteral::Number(value) => Some(InferredLiteral::Number(NumberLiteral::new(
                    format!("-{}", value.as_str()).into(),
                ))),
                RawLiteral::BigInt(value) => {
                    Some(InferredLiteral::BigInt(format!("-{value}").into()))
                }
                RawLiteral::Boolean(_)
                | RawLiteral::Object(_)
                | RawLiteral::RegExp(_)
                | RawLiteral::String(_)
                | RawLiteral::Template(_) => None,
            };
            if let Some(literal) = literal {
                return InferredTypeData::Literal(InferredInternedLiteral::new(self.db, literal));
            }
        }
        let is_tuple = matches!(raw, RawTypeData::Tuple(_));
        match &mut raw {
            RawTypeData::Object(object) => {
                for member in &mut object.members {
                    member.kind = member.kind.clone().with_const_asserted();
                }
            }
            RawTypeData::Tuple(tuple) => tuple.is_inferred_array = false,
            RawTypeData::Unknown
            | RawTypeData::Global
            | RawTypeData::BigInt
            | RawTypeData::Boolean
            | RawTypeData::Null
            | RawTypeData::Number
            | RawTypeData::String
            | RawTypeData::Symbol
            | RawTypeData::Undefined
            | RawTypeData::Conditional
            | RawTypeData::ImportNamespace(_)
            | RawTypeData::Class(_)
            | RawTypeData::Constructor(_)
            | RawTypeData::Function(_)
            | RawTypeData::Interface(_)
            | RawTypeData::Module(_)
            | RawTypeData::Namespace(_)
            | RawTypeData::Generic(_)
            | RawTypeData::IndexedAccess(_)
            | RawTypeData::MappedType(_)
            | RawTypeData::Extends(_)
            | RawTypeData::Intersection(_)
            | RawTypeData::Union(_)
            | RawTypeData::TypeOperator(_)
            | RawTypeData::Literal(_)
            | RawTypeData::InstanceOf(_)
            | RawTypeData::Reference(_)
            | RawTypeData::MergedReference(_)
            | RawTypeData::TypeofExpression(_)
            | RawTypeData::TypeofType(_)
            | RawTypeData::TypeofValue(_)
            | RawTypeData::AnyKeyword
            | RawTypeData::NeverKeyword
            | RawTypeData::ObjectKeyword
            | RawTypeData::ThisKeyword
            | RawTypeData::UnknownKeyword
            | RawTypeData::VoidKeyword => return self.resolve(reference),
        }
        let db = self.db;
        let ty = InferredTypeData::from_raw_with_resolver(db, &raw, false, &mut |reference| {
            self.resolve_const_argument(reference, depth - 1, remaining)
        });
        if is_tuple {
            InferredTypeData::TypeOperator(
                biome_js_type_info::interned_types::InternedTypeOperatorType::new(
                    db,
                    ty,
                    biome_js_type_info::TypeOperator::Readonly,
                ),
            )
        } else {
            ty
        }
    }

    /// Resolves the arguments that can influence the return type of a direct function.
    ///
    /// Arguments are resolved normally, except when a non-generic parameter is paired
    /// with a non-callable raw object. An `Unknown` placeholder preserves that
    /// argument's position without resolving its nested member types.
    fn resolve_function_call_arguments(
        &mut self,
        function: InferredFunction<'db>,
        arguments: &[RawCallArgumentType],
    ) -> Vec<ResolvedCallArgument<'db>> {
        debug_assert!(
            arguments
                .iter()
                .all(|argument| matches!(argument, RawCallArgumentType::Argument(_))),
            "selective argument resolution requires positional arguments; use full argument resolution for calls with spreads"
        );
        let parameters = function.parameters(self.db);

        arguments
            .iter()
            .take(parameters.len())
            .enumerate()
            .filter_map(|(index, argument)| {
                let RawCallArgumentType::Argument(reference) = argument else {
                    return None;
                };
                let can_use_placeholder = parameters.get(index).is_some_and(|parameter| {
                    !parameter.ty().is_generic_reference(self.db)
                        && self.is_non_callable_raw_object(reference)
                });
                let ty = if can_use_placeholder {
                    InferredTypeData::Unknown
                } else {
                    self.resolve(reference)
                };
                Some(ResolvedCallArgument::Argument(ty))
            })
            .collect()
    }

    fn is_non_callable_raw_object(&self, reference: &TypeReference) -> bool {
        let TypeReference::Resolved(resolved) = reference else {
            return false;
        };
        if resolved.level() != TypeResolverLevel::Thin {
            return false;
        }
        let type_id = resolved.id();
        if self.js_info.is_named_type(type_id) {
            return false;
        }
        let Some(RawTypeData::Object(object)) = self.js_info.raw_types.get(type_id.index()) else {
            return false;
        };
        !object.has_unknown_members
            && object.prototype.is_none()
            && object
                .members
                .iter()
                .all(|member| !member.kind.is_call_signature())
    }

    /// Resolves the parent reference of a `this` expression.
    ///
    /// A parent whose type is still being inferred resolves to a local type
    /// handle instead of recursing into it; member lookups on the handle read
    /// the raw declaration through
    /// [`Self::resolve_in_progress_local_member`]. This covers both thin
    /// references to the enclosing declaration and qualifiers that name a
    /// binding under inference.
    fn resolve_this_parent(&mut self, parent: &TypeReference) -> InferredTypeData<'db> {
        if let TypeReference::Resolved(resolved_id) = parent
            && resolved_id.level() == TypeResolverLevel::Thin
            && self.in_progress.contains(&resolved_id.id())
        {
            return InferredTypeData::Local(InferredLocalTypeHandle::new(
                self.db,
                self.module_key,
                biome_js_type_info::interned_types::LocalTypeId::new(resolved_id.id().index()),
            ));
        }
        if let TypeReference::Qualifier(qualifier) = parent
            && let Some(parent) = self.resolve_in_progress_this_qualifier(qualifier)
        {
            return parent;
        }
        self.resolve(parent)
    }

    /// Resolves the object of a static member expression.
    ///
    /// An object that is a thin reference to a `typeof this` expression
    /// resolves through the `this` handling, so the member lookup receives an
    /// instance type that carries the enclosing type's parameters. Any other
    /// object resolves through [`Self::resolve`].
    fn resolve_static_member_object(&mut self, object: &TypeReference) -> InferredTypeData<'db> {
        if let TypeReference::Resolved(resolved_id) = object
            && resolved_id.level() == TypeResolverLevel::Thin
            && let Some(RawTypeData::TypeofExpression(expression)) =
                self.js_info.raw_types.get(resolved_id.id().index())
            && let RawTypeofExpression::This(expression) = expression.as_ref()
        {
            let parent = self.resolve_this_parent(&expression.parent);
            return self.resolve_this_expression(parent);
        }
        self.resolve(object)
    }

    /// Resolves a `this` expression to an instance of its parent type.
    ///
    /// The instance carries the parent's declared type parameters as its type
    /// arguments, so members looked up through `this` keep their references
    /// to those parameters intact. A parent that already is an instance
    /// passes through unchanged; a parent without type parameters produces a
    /// bare instance.
    fn resolve_this_expression(&mut self, parent: InferredTypeData<'db>) -> InferredTypeData<'db> {
        if matches!(parent, InferredTypeData::InstanceOf(_)) {
            return parent;
        }
        let type_parameters = match parent {
            InferredTypeData::Class(class) => class.type_parameters(self.db).to_vec(),
            InferredTypeData::Interface(interface) => interface.type_parameters(self.db).to_vec(),
            InferredTypeData::Local(local) if local.module(self.db) == self.module_key => {
                let type_id = TypeId::new(local.type_id(self.db).index());
                match self.js_info.raw_types.get(type_id.index()) {
                    Some(RawTypeData::Class(class)) => class
                        .type_parameters
                        .iter()
                        .map(|ty| self.resolve(ty))
                        .collect(),
                    Some(RawTypeData::Interface(interface)) => interface
                        .type_parameters
                        .iter()
                        .map(|ty| self.resolve(ty))
                        .collect(),
                    _ => Vec::new(),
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
            | InferredTypeData::VoidKeyword => Vec::new(),
        };
        InferredTypeData::instance_of(self.db, parent, type_parameters.into_boxed_slice())
    }

    /// Resolves the type expected for the argument at `index` of a call, or
    /// `None` when no signature can be selected.
    fn resolve_call_argument(
        &mut self,
        callee: InferredTypeData<'db>,
        arguments: Box<[InferredCallArgumentType<'db>]>,
        index: u16,
        is_constructor: bool,
    ) -> Option<InferredTypeData<'db>> {
        let callee = self.resolve_call_callee(callee);
        let input = CallArgumentTypeInput::new(self.db, callee, arguments, index as usize);
        if is_constructor {
            infer_constructor_argument_type(self.db, input)
        } else {
            infer_call_argument_type(self.db, input)
        }
    }

    /// Resolves the type of the parameter at `index` of `function`, not
    /// counting a `this` parameter. Returns `None` when `function` is not one
    /// callable type or has no positional parameter at `index` (rest
    /// parameters are not expanded).
    fn resolve_parameter(
        &mut self,
        function: InferredTypeData<'db>,
        index: u16,
        has_initializer: bool,
    ) -> Option<InferredTypeData<'db>> {
        let function = self.resolve_inferred_type(function);
        let function =
            resolve_callable_function(self.db, CallableFunctionInput::new(self.db, function))?;
        let parameter = function
            .parameters(self.db)
            .iter()
            .filter(|parameter| !parameter.is_this())
            .nth(index as usize)?;
        (!parameter.is_rest()).then(|| {
            if has_initializer {
                self.type_without_undefined(parameter.ty())
            } else {
                self.optional_element_type(parameter.ty(), parameter.is_optional())
            }
        })
    }

    /// A default value in a destructuring pattern replaces `undefined`.
    ///
    /// A defaulted binding is a union of this type and the default's type, so a
    /// value that is only `undefined` contributes `never` and leaves the default.
    fn destructured_type(
        &mut self,
        ty: InferredTypeData<'db>,
        has_initializer: bool,
    ) -> InferredTypeData<'db> {
        if !has_initializer {
            return ty;
        }
        let ty = self.resolve_inferred_type(ty);
        if ty == InferredTypeData::Undefined {
            return InferredTypeData::NeverKeyword;
        }
        self.type_without_undefined(ty)
    }

    /// A parameter's default value replaces `undefined` in its declared type
    /// `ty`, unless the type of `default` may be `undefined` itself or is
    /// unknown.
    fn defaulted_parameter_type(
        &mut self,
        ty: InferredTypeData<'db>,
        default: InferredTypeData<'db>,
    ) -> InferredTypeData<'db> {
        let default = self.resolve_inferred_type(default);
        let default_may_be_undefined = if let InferredTypeData::Union(union) = default {
            union
                .types(self.db)
                .iter()
                .any(|variant| self.resolve_inferred_type(*variant) == InferredTypeData::Undefined)
        } else {
            default == InferredTypeData::Undefined || default == InferredTypeData::Unknown
        };
        if default_may_be_undefined {
            return ty;
        }
        let ty = self.resolve_inferred_type(ty);
        if ty == InferredTypeData::Undefined {
            return InferredTypeData::NeverKeyword;
        }
        self.type_without_undefined(ty)
    }

    fn type_without_undefined(&mut self, ty: InferredTypeData<'db>) -> InferredTypeData<'db> {
        let ty = self.resolve_inferred_type(ty);
        if ty == InferredTypeData::Undefined {
            return InferredTypeData::Unknown;
        }
        let InferredTypeData::Union(union) = ty else {
            return ty;
        };
        let types: Vec<_> = union
            .types(self.db)
            .iter()
            .copied()
            .filter(|ty| *ty != InferredTypeData::Undefined)
            .collect();
        if types.is_empty() {
            InferredTypeData::Unknown
        } else {
            InferredTypeData::union_from_types(self.db, types)
        }
    }

    fn resolve_inferred_call_expression(
        &mut self,
        callee: InferredTypeData<'db>,
        arguments: &[InferredCallArgumentType<'db>],
    ) -> InferredTypeData<'db> {
        let args = self.resolve_inferred_call_arguments(arguments);
        let callee = self.resolve_call_callee(callee);
        infer_call_expression_return_type_from_args(self.db, callee, &args, &mut || None)
    }

    fn resolve_call_callee(&mut self, mut callee: InferredTypeData<'db>) -> InferredTypeData<'db> {
        let mut instances = Vec::new();
        let mut resolved = InferredTypeData::Unknown;
        for _ in 0..MAX_CALL_CALLEE_STEPS {
            callee = self.resolve_inferred_type(callee);
            callee = callee.expand_canonical_global(self.db);
            let InferredTypeData::InstanceOf(instance) = callee else {
                while let Some(type_parameters) = instances.pop() {
                    callee = InferredTypeData::instance_of(self.db, callee, type_parameters);
                }
                resolved = callee;
                break;
            };
            let type_parameters = instance.type_parameters(self.db);
            callee = self.resolve_inferred_type(instance.ty(self.db));
            if !callee.should_flatten_instance(type_parameters) {
                instances.push(type_parameters.to_vec().into_boxed_slice());
            }
        }

        resolved
    }

    fn resolve_call_arguments(
        &mut self,
        arguments: &[RawCallArgumentType],
    ) -> Vec<ResolvedCallArgument<'db>> {
        let mut args = Vec::new();
        for argument in arguments {
            match argument {
                RawCallArgumentType::Argument(reference) => {
                    let ty = self.resolve(reference);
                    args.push(match self.literal_argument(reference, ty) {
                        Some(literal_ty) => {
                            ResolvedCallArgument::WidenedArgument { ty, literal_ty }
                        }
                        None => ResolvedCallArgument::Argument(ty),
                    });
                }
                RawCallArgumentType::Spread(ty) => {
                    let ty = self.resolve(ty);
                    self.push_spread_argument(ty, &mut args);
                }
            }
        }
        args
    }

    /// Returns the type of the call argument whose collected type is
    /// `reference`, with the literal types of the properties of its object
    /// expressions kept, for the `literal_ty` of a
    /// [`ResolvedCallArgument::WidenedArgument`].
    ///
    /// Returns `None` when the argument is not an object or array expression,
    /// or when keeping the literal types gives `ty`, its resolved type.
    pub(super) fn literal_argument(
        &mut self,
        reference: &TypeReference,
        ty: InferredTypeData<'db>,
    ) -> Option<InferredTypeData<'db>> {
        let TypeReference::Resolved(id) = reference else {
            return None;
        };
        if id.level() != TypeResolverLevel::Thin || self.js_info.is_named_type(id.id()) {
            return None;
        }
        let is_literal = match self.js_info.raw_types.get(id.id().index())? {
            RawTypeData::Object(object) => object.kind == ObjectKind::Expression,
            RawTypeData::Tuple(tuple) => tuple.is_inferred_array,
            RawTypeData::Unknown
            | RawTypeData::Global
            | RawTypeData::BigInt
            | RawTypeData::Boolean
            | RawTypeData::Null
            | RawTypeData::Number
            | RawTypeData::String
            | RawTypeData::Symbol
            | RawTypeData::Undefined
            | RawTypeData::Conditional
            | RawTypeData::ImportNamespace(_)
            | RawTypeData::Class(_)
            | RawTypeData::Constructor(_)
            | RawTypeData::Function(_)
            | RawTypeData::Interface(_)
            | RawTypeData::Module(_)
            | RawTypeData::Namespace(_)
            | RawTypeData::Generic(_)
            | RawTypeData::Intersection(_)
            | RawTypeData::Union(_)
            | RawTypeData::TypeOperator(_)
            | RawTypeData::IndexedAccess(_)
            | RawTypeData::MappedType(_)
            | RawTypeData::Extends(_)
            | RawTypeData::Literal(_)
            | RawTypeData::InstanceOf(_)
            | RawTypeData::Reference(_)
            | RawTypeData::MergedReference(_)
            | RawTypeData::TypeofExpression(_)
            | RawTypeData::TypeofType(_)
            | RawTypeData::TypeofValue(_)
            | RawTypeData::AnyKeyword
            | RawTypeData::NeverKeyword
            | RawTypeData::ObjectKeyword
            | RawTypeData::ThisKeyword
            | RawTypeData::UnknownKeyword
            | RawTypeData::VoidKeyword => false,
        };
        if !is_literal {
            return None;
        }
        let literal_ty = self.resolve_literal_argument(reference, MAX_LITERAL_ARGUMENT_DEPTH);
        (literal_ty != ty).then_some(literal_ty)
    }

    /// Resolves the call argument whose collected type is `reference` with
    /// the literal types of the properties of its object expressions kept,
    /// also in nested object and array expressions, as a parameter with
    /// literal types keeps them in TypeScript. Other parts of the argument,
    /// such as the elements of an array that aren't objects, resolve with
    /// their fresh literal types widened. Beyond `depth` nested expressions,
    /// the literal types of properties are widened too.
    fn resolve_literal_argument(
        &mut self,
        reference: &TypeReference,
        depth: usize,
    ) -> InferredTypeData<'db> {
        let js_info = self.js_info;
        if depth > 0
            && let TypeReference::Resolved(id) = reference
            && id.level() == TypeResolverLevel::Thin
            && !js_info.is_named_type(id.id())
            && let Some(raw) = js_info.raw_types.get(id.id().index())
        {
            if let RawTypeData::Object(object) = raw
                && object.kind == ObjectKind::Expression
            {
                let db = self.db;
                return InferredTypeData::from_raw_with_resolver(
                    db,
                    raw,
                    false,
                    &mut |reference| self.resolve_literal_argument(reference, depth - 1),
                );
            }
            if let RawTypeData::Tuple(tuple) = raw
                && tuple.is_inferred_array
            {
                return self.resolve_inferred_array(tuple, |ctx, reference| {
                    ctx.resolve_literal_argument(reference, depth - 1)
                });
            }
        }
        self.resolve(reference)
    }

    fn resolve_inferred_call_arguments(
        &mut self,
        arguments: &[InferredCallArgumentType<'db>],
    ) -> Vec<ResolvedCallArgument<'db>> {
        let mut args = Vec::new();
        for argument in arguments {
            match argument {
                InferredCallArgumentType::Argument(ty) => args.push(
                    ResolvedCallArgument::Argument(self.resolve_inferred_type(*ty)),
                ),
                InferredCallArgumentType::Spread(ty) => {
                    let ty = self.resolve_inferred_type(*ty);
                    self.push_spread_argument(ty, &mut args);
                }
            }
        }
        args
    }

    fn push_spread_argument(
        &mut self,
        ty: InferredTypeData<'db>,
        args: &mut Vec<ResolvedCallArgument<'db>>,
    ) {
        match self.resolve_inferred_type(ty) {
            InferredTypeData::InstanceOf(instance) => {
                let target = self.resolve_inferred_type(instance.ty(self.db));
                if let InferredTypeData::Tuple(tuple) = target {
                    self.push_tuple_spread_arguments(tuple, args);
                } else {
                    args.push(ResolvedCallArgument::Spread(InferredTypeData::InstanceOf(
                        instance,
                    )));
                }
            }
            InferredTypeData::Tuple(tuple) => self.push_tuple_spread_arguments(tuple, args),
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
            | InferredTypeData::VoidKeyword) => args.push(ResolvedCallArgument::Spread(ty)),
        }
    }

    fn push_tuple_spread_arguments(
        &mut self,
        tuple: InferredTuple<'db>,
        args: &mut Vec<ResolvedCallArgument<'db>>,
    ) {
        for element in tuple.elements(self.db) {
            let ty = self.optional_element_type(element.ty, element.is_optional || element.is_rest);
            if element.is_optional || element.is_rest {
                args.push(ResolvedCallArgument::Optional(ty));
            } else {
                args.push(ResolvedCallArgument::Argument(ty));
            }
        }
    }

    fn resolve_new_expression(
        &mut self,
        callee: InferredTypeData<'db>,
        args: &[ResolvedCallArgument<'db>],
    ) -> Option<InferredTypeData<'db>> {
        // Namespace members such as `Intl.Collator` refer to global classes by handle.
        let callee = self
            .resolve_inferred_type(callee)
            .expand_canonical_global(self.db);
        let (class_ty, class, explicit_type_parameters) = match callee {
            InferredTypeData::Class(class) => (callee, class, Box::default()),
            InferredTypeData::InstanceOf(instance) => {
                let class_ty = self
                    .resolve_inferred_type(instance.ty(self.db))
                    .expand_canonical_global(self.db);
                let InferredTypeData::Class(class) = class_ty else {
                    return None;
                };
                (
                    class_ty,
                    class,
                    instance
                        .type_parameters(self.db)
                        .to_vec()
                        .into_boxed_slice(),
                )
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
            | InferredTypeData::VoidKeyword => return None,
        };

        let constructor = class
            .members(self.db)
            .iter()
            .filter(|member| member.kind.is_constructor())
            .find_map(|member| match self.resolve_inferred_type(member.ty) {
                InferredTypeData::Constructor(constructor)
                    if constructor.accepts_argument_count(self.db, args.len()) =>
                {
                    Some(constructor)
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
            });
        let constructed_ty = constructor
            .and_then(|constructor| {
                let constructed_ty = constructor.return_type(self.db)?;
                Some(self.instantiate_constructed_type(constructor, constructed_ty))
            })
            .unwrap_or(class_ty);
        // Explicit class arguments replace the arguments of a declared self-instance return.
        // Wrapping that return instead would treat its concrete arguments as generic parameters.
        let constructed_ty = if !explicit_type_parameters.is_empty()
            && let InferredTypeData::InstanceOf(instance) =
                self.resolve_inferred_type(constructed_ty)
            && self
                .resolve_inferred_type(instance.ty(self.db))
                .expand_canonical_global(self.db)
                == class_ty
        {
            class_ty
        } else {
            constructed_ty
        };
        let type_parameters = if !explicit_type_parameters.is_empty() {
            explicit_type_parameters
        } else if constructed_ty == class_ty {
            constructor
                .and_then(|constructor| {
                    self.infer_constructor_type_parameters(class, constructor, args)
                })
                .unwrap_or_default()
        } else {
            Box::default()
        };

        Some(InferredTypeData::instance_of(
            self.db,
            constructed_ty,
            type_parameters,
        ))
    }

    /// Replaces the type parameters that a construct signature declares in the
    /// type it constructs.
    ///
    /// A construct signature such as `new <T>(executor: Executor<T>): Promise<T>`
    /// declares `T` for a single `new` expression. These parameters are not
    /// inferred from the arguments, so each one is replaced by `Unknown`. The
    /// constructed type then never refers to a parameter outside the signature
    /// that declares it.
    ///
    /// A parameter's default is not used. A default only applies when the
    /// arguments provide no candidate, which is indistinguishable here from an
    /// argument that would have provided one.
    fn instantiate_constructed_type(
        &mut self,
        constructor: InferredConstructor<'db>,
        constructed_ty: InferredTypeData<'db>,
    ) -> InferredTypeData<'db> {
        let substitutions: Vec<_> = constructor
            .type_parameters(self.db)
            .iter()
            .filter_map(|type_parameter| type_parameter.as_generic_reference(self.db))
            .flat_map(|generic| {
                let generic = InferredTypeData::Generic(generic);
                [
                    InferredTypeData::instance_of(self.db, generic, Box::default()),
                    generic,
                ]
            })
            .map(
                |generic| biome_js_type_info::interned_types::TypeSubstitution {
                    generic,
                    replacement: InferredTypeData::Unknown,
                },
            )
            .collect();
        if substitutions.is_empty() {
            return constructed_ty;
        }
        let constructed_ty = self.resolve_inferred_type(constructed_ty);
        apply_substitutions(self.db, constructed_ty, &substitutions)
    }

    fn infer_constructor_type_parameters(
        &self,
        class: InferredClass<'db>,
        constructor: InferredConstructor<'db>,
        args: &[ResolvedCallArgument<'db>],
    ) -> Option<Box<[InferredTypeData<'db>]>> {
        let declared_parameters = class.type_parameters(self.db);
        if declared_parameters.is_empty() {
            return Some(Box::default());
        }

        let mut inferred_parameters = declared_parameters.to_vec();
        for (parameter, arg) in constructor.parameters(self.db).iter().zip(args) {
            let parameter_ty = parameter.parameter.ty();
            let arg = arg.for_parameter(self.db, parameter_ty);
            let substitutions = parameter_ty.collect_generic_replacements(self.db, arg)?;
            for substitution in substitutions {
                for (index, declared_parameter) in declared_parameters.iter().enumerate() {
                    if substitution.generic == *declared_parameter
                        || substitution.generic
                            == InferredTypeData::instance_of(
                                self.db,
                                *declared_parameter,
                                Box::default(),
                            )
                    {
                        inferred_parameters[index] = substitution.replacement;
                    }
                }
            }

            let Some(parameter_function) = resolve_callable_function(
                self.db,
                CallableFunctionInput::new(self.db, parameter_ty),
            ) else {
                continue;
            };
            let InferredReturnType::Type(parameter_return_ty) =
                parameter_function.return_type(self.db)
            else {
                continue;
            };
            let Some(argument_function) =
                resolve_callable_function(self.db, CallableFunctionInput::new(self.db, arg))
            else {
                continue;
            };
            let InferredReturnType::Type(argument_return_ty) =
                argument_function.return_type(self.db)
            else {
                continue;
            };

            let substitutions =
                parameter_return_ty.collect_generic_replacements(self.db, *argument_return_ty)?;
            for substitution in substitutions {
                for (index, declared_parameter) in declared_parameters.iter().enumerate() {
                    if substitution.generic == *declared_parameter
                        || substitution.generic
                            == InferredTypeData::instance_of(
                                self.db,
                                *declared_parameter,
                                Box::default(),
                            )
                    {
                        inferred_parameters[index] = substitution.replacement;
                    }
                }
            }
        }

        Some(inferred_parameters.into_boxed_slice())
    }

    pub(in crate::db::type_inference) fn resolve_await_expression(
        &mut self,
        argument: InferredTypeData<'db>,
    ) -> Option<InferredTypeData<'db>> {
        let mut types = Vec::new();
        let mut seen = FxHashSet::default();
        let mut pending = Vec::from([argument]);

        for _ in 0..MAX_AWAIT_EXPRESSION_STEPS {
            let Some(ty) = pending.pop() else {
                return collected_type_result(self.db, types);
            };
            let ty = self.resolve_inferred_type(ty);
            if !seen.insert(ty) {
                continue;
            }

            if let InferredTypeData::Union(union) = ty {
                pending.extend(union.types(self.db).iter().rev().copied());
            } else if matches!(ty, InferredTypeData::InstanceOf(_)) {
                if let Some(value_ty) = self.resolve_promise_value_type(ty) {
                    pending.push(value_ty);
                } else {
                    types.push(ty);
                }
            } else {
                types.push(ty);
            }
        }

        None
    }

    fn resolve_promise_value_type(
        &mut self,
        ty: InferredTypeData<'db>,
    ) -> Option<InferredTypeData<'db>> {
        let mut seen = FxHashSet::default();
        let mut pending = Vec::from([ty]);

        for _ in 0..MAX_PROMISE_UNWRAP_STEPS {
            let ty = self.resolve_inferred_type(pending.pop()?);
            if !seen.insert(ty) {
                continue;
            }

            let InferredTypeData::InstanceOf(instance) = ty else {
                return Some(ty);
            };
            let target = self.resolve_inferred_type(instance.ty(self.db));
            // Generic type aliases are represented as nested instances. Apply
            // their arguments to the aliased body, then discard the declaration
            // wrapper so its parameters are not interpreted a second time.
            if let InferredTypeData::InstanceOf(alias) = target {
                let supplied_parameters = instance.type_parameters(self.db);
                let declared_parameters = alias.type_parameters(self.db);
                let has_generic_parameters = declared_parameters.iter().any(|parameter| {
                    matches!(parameter, InferredTypeData::Generic(_))
                        || matches!(
                            parameter,
                            InferredTypeData::InstanceOf(instance)
                                if matches!(instance.ty(self.db), InferredTypeData::Generic(_))
                        )
                });
                if !has_generic_parameters {
                    pending.push(target);
                    continue;
                }

                let mut type_parameters = Vec::with_capacity(declared_parameters.len());
                for (index, declared) in declared_parameters.iter().enumerate() {
                    let substitutions =
                        substitutions_for_instance(self.db, target, &type_parameters, &[]);
                    let supplied = supplied_parameters.get(index).copied();
                    let parameter = supplied.unwrap_or(*declared);
                    let parameter = apply_substitutions(self.db, parameter, &substitutions);
                    let generic = if let InferredTypeData::Generic(generic) = declared {
                        Some(*generic)
                    } else if let InferredTypeData::InstanceOf(instance) = declared
                        && let InferredTypeData::Generic(generic) = instance.ty(self.db)
                    {
                        Some(generic)
                    } else {
                        None
                    };
                    type_parameters.push(
                        (supplied.is_none() || supplied == Some(*declared))
                            .then_some(generic)
                            .flatten()
                            .and_then(|generic| generic.default(self.db))
                            .map_or(parameter, |default| {
                                apply_substitutions(self.db, default, &substitutions)
                            }),
                    );
                }
                let substitutions =
                    substitutions_for_instance(self.db, target, &type_parameters, &[]);
                if substitutions.is_empty() {
                    pending.push(target);
                } else {
                    pending.push(apply_substitutions(
                        self.db,
                        alias.ty(self.db),
                        &substitutions,
                    ));
                }
                continue;
            }
            if self.is_promise_like_target(target) {
                return Some(
                    instance
                        .type_parameters(self.db)
                        .first()
                        .map_or(InferredTypeData::Unknown, |ty| {
                            self.resolve_inferred_type(*ty)
                        }),
                );
            }

            if let InferredTypeData::Class(class) = target {
                let ClassParents {
                    extends,
                    interface_bases,
                } = class.parents(self.db);
                if extends.is_some() || !interface_bases.is_empty() {
                    let substitutions = substitutions_for_instance(
                        self.db,
                        target,
                        instance.type_parameters(self.db),
                        &[],
                    );
                    pending.extend(
                        extends
                            .iter()
                            .chain(interface_bases.iter())
                            .map(|base| apply_substitutions(self.db, *base, &substitutions)),
                    );
                }
            }
        }

        None
    }

    fn is_promise_like_target(&mut self, target: InferredTypeData<'db>) -> bool {
        match self.resolve_inferred_type(target) {
            target if target.is_promise_class(self.db) || target.is_promise_like_interface() => {
                true
            }
            InferredTypeData::Class(class) => class
                .name(self.db)
                .as_ref()
                .is_some_and(|name| name.text() == "PromiseLike"),
            InferredTypeData::Interface(interface) => {
                interface.name(self.db).text() == "PromiseLike"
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
            | InferredTypeData::VoidKeyword => false,
        }
    }

    fn resolve_super_expression(&mut self, parent: InferredTypeData<'db>) -> InferredTypeData<'db> {
        match self.resolve_inferred_type(parent) {
            // `super` names the parent class, never an interface base.
            InferredTypeData::Class(class) => {
                let ClassParents {
                    extends,
                    interface_bases: _,
                } = class.parents(self.db);
                extends.map_or(InferredTypeData::Unknown, |extends| {
                    InferredTypeData::instance_of(self.db, extends, Box::default())
                })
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
            | InferredTypeData::VoidKeyword => InferredTypeData::Unknown,
        }
    }

    pub(super) fn resolve_computed_member_expression(
        &mut self,
        object: InferredTypeData<'db>,
        member: InferredTypeData<'db>,
    ) -> Option<InferredTypeData<'db>> {
        let member = self.resolve_property_key(member)?;
        if biome_js_type_info::interned_types::well_known_symbol_name(member).is_some() {
            return find_member_key_type_with_resolver(
                self.db,
                self,
                object,
                MemberLookupKey::Symbol(member),
                MemberLookupMode::Value,
            );
        }
        if let InferredTypeData::Literal(literal) = member {
            match literal.literal(self.db) {
                InferredLiteral::String(name) => {
                    return self.resolve_static_member_expression(object, name.as_str());
                }
                InferredLiteral::Number(index) => {
                    return index
                        .text()
                        .parse()
                        .ok()
                        .and_then(|index| self.resolve_element_type_at_index(object, index));
                }
                InferredLiteral::BigInt(_)
                | InferredLiteral::Boolean(_)
                | InferredLiteral::Object(_)
                | InferredLiteral::RegExp(_)
                | InferredLiteral::Template(_) => {}
            }
        }
        if member == InferredTypeData::Number {
            return self.resolve_element_type_at_unknown_index(object);
        }
        None
    }

    /// Unwraps key annotations without widening well-known symbol identities.
    /// Cycles and chains longer than 64 wrappers produce no resolved key.
    fn resolve_property_key(
        &mut self,
        mut key: InferredTypeData<'db>,
    ) -> Option<InferredTypeData<'db>> {
        for _ in 0..MAX_PROPERTY_KEY_STEPS {
            key = self.resolve_inferred_type(key);
            if let InferredTypeData::TypeofType(ty) = key {
                key = ty.ty(self.db);
            } else if let InferredTypeData::TypeofValue(value) = key {
                key = value.ty(self.db);
            } else if let InferredTypeData::InstanceOf(instance) = key {
                key = instance.ty(self.db);
            } else {
                return Some(key);
            }
        }
        None
    }

    pub(in crate::db::type_inference) fn resolve_static_member_expression(
        &mut self,
        object: InferredTypeData<'db>,
        member_name: &str,
    ) -> Option<InferredTypeData<'db>> {
        if let InferredTypeData::Local(local) = object
            && let Some(ty) = self.resolve_in_progress_local_member(local, member_name)
        {
            return Some(ty);
        }
        let object = self.resolve_inferred_type(object);
        let object = object.expand_canonical_global(self.db);
        match object {
            ty @ InferredTypeData::Class(_) => {
                if ty.is_promise_class(self.db) && member_name == "resolve" {
                    return Some(self.promise_resolve_type());
                }
                self.find_member_type_on_resolved_type(ty, member_name, MemberLookupMode::Class)
            }
            InferredTypeData::InstanceOf(instance) => {
                let instance_target = instance.ty(self.db);
                if let InferredTypeData::Local(local) = instance_target
                    && let Some(ty) = self.resolve_in_progress_local_member(local, member_name)
                {
                    return Some(ty);
                }
                let mut target = self.resolve_inferred_type(instance_target);
                target = target.expand_canonical_global(self.db);
                if target.is_array_class(self.db) {
                    target = self.resolve_global_name("Array").unwrap_or(target);
                }
                if target.is_promise_class(self.db)
                    && let Ok(method) = member_name.parse::<PromiseInstanceMethod>()
                {
                    let ty = self
                        .promise_instance_method_type(instance.type_parameters(self.db), method);
                    return Some(self.member_type(ty, false));
                }
                let object = InferredTypeData::instance_of(
                    self.db,
                    target,
                    instance
                        .type_parameters(self.db)
                        .to_vec()
                        .into_boxed_slice(),
                );
                self.find_member_type_on_resolved_type(
                    object,
                    member_name,
                    MemberLookupMode::Instance,
                )
            }
            InferredTypeData::Union(union) => {
                let mut types = Vec::new();
                for ty in union.types(self.db) {
                    match self.resolve_inferred_type(*ty) {
                        InferredTypeData::Undefined => {}
                        InferredTypeData::Unknown => types.push(InferredTypeData::Unknown),
                        ty @ (InferredTypeData::Global
                        | InferredTypeData::GlobalType(_)
                        | InferredTypeData::GlobalLocal(_)
                        | InferredTypeData::BigInt
                        | InferredTypeData::Boolean
                        | InferredTypeData::Null
                        | InferredTypeData::Number
                        | InferredTypeData::String
                        | InferredTypeData::Symbol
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
                        | InferredTypeData::VoidKeyword) => {
                            if let Some(member_ty) = self.find_member_type_on_resolved_type(
                                ty,
                                member_name,
                                if matches!(ty, InferredTypeData::Class(_)) {
                                    MemberLookupMode::Class
                                } else {
                                    MemberLookupMode::Instance
                                },
                            ) {
                                types.push(member_ty);
                            }
                        }
                    }
                }
                collected_type_result(self.db, types).or(Some(InferredTypeData::Unknown))
            }
            InferredTypeData::Global => self.resolve_global_name(member_name),
            // Every property of `any` is `any`, as in TypeScript.
            InferredTypeData::AnyKeyword => Some(InferredTypeData::AnyKeyword),
            InferredTypeData::Tuple(tuple) => {
                let element_ty = InferredTypeData::union_from_types(
                    self.db,
                    tuple
                        .elements(self.db)
                        .iter()
                        .map(|element| element.ty)
                        .collect(),
                );
                let target = self.resolve_global_name("Array")?;
                let substitutions = substitutions_for_instance(self.db, target, &[element_ty], &[]);
                self.find_member_type_on_resolved_type(
                    target,
                    member_name,
                    MemberLookupMode::Instance,
                )
                .map(|ty| apply_substitutions(self.db, ty, &substitutions))
            }
            ty @ (InferredTypeData::Unknown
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
            | InferredTypeData::Interface(_)
            | InferredTypeData::Module(_)
            | InferredTypeData::Namespace(_)
            | InferredTypeData::Object(_)
            | InferredTypeData::Generic(_)
            | InferredTypeData::Local(_)
            | InferredTypeData::Intersection(_)
            | InferredTypeData::TypeOperator(_)
            | InferredTypeData::IndexedAccess(_)
            | InferredTypeData::MappedType(_)
            | InferredTypeData::Extends(_)
            | InferredTypeData::Literal(_)
            | InferredTypeData::MergedReference(_)
            | InferredTypeData::TypeofExpression(_)
            | InferredTypeData::TypeofType(_)
            | InferredTypeData::TypeofValue(_)
            | InferredTypeData::NeverKeyword
            | InferredTypeData::ObjectKeyword
            | InferredTypeData::ThisKeyword
            | InferredTypeData::UnknownKeyword
            | InferredTypeData::VoidKeyword) => {
                self.find_member_type_on_resolved_type(ty, member_name, MemberLookupMode::Instance)
            }
        }
    }

    /// Resolves the return type reference of a function-typed member.
    ///
    /// Instance member lookups substitute the instance's type arguments into
    /// the member type; a return type left as an unresolved reference would
    /// hide any generic references from that substitution. Non-function types
    /// are returned unchanged.
    fn resolve_member_references(&mut self, ty: InferredTypeData<'db>) -> InferredTypeData<'db> {
        let InferredTypeData::Function(function) = ty else {
            return ty;
        };
        let return_type = match function.return_type(self.db) {
            InferredReturnType::Type(ty) => {
                InferredReturnType::Type(self.resolve_inferred_type(*ty))
            }
            return_type @ (InferredReturnType::Predicate(_) | InferredReturnType::Asserts(_)) => {
                return_type.clone()
            }
        };
        InferredTypeData::Function(InferredFunction::new(
            self.db,
            function.type_parameters(self.db).clone(),
            function.parameters(self.db).clone(),
            return_type,
            function.is_async(self.db),
            function.name(self.db).clone(),
        ))
    }

    /// Looks up a member on a local type whose inference is still in
    /// progress.
    ///
    /// Inferring a type's members can require a member of the very type being
    /// inferred, for example through `this` or a self-referential binding.
    /// The member is read from the raw class, interface, object, or object
    /// literal declaration and only that member's type is resolved, which
    /// avoids waiting on the containing type. Getters resolve to their return
    /// type. A raw `typeof this` re-enters static member resolution on its
    /// resolved parent.
    ///
    /// Returns `None` when the handle belongs to another module, the type is
    /// not in progress, or the declaration has no member named `member_name`;
    /// callers fall back to regular resolution.
    fn resolve_in_progress_local_member(
        &mut self,
        local: InferredLocalTypeHandle<'db>,
        member_name: &str,
    ) -> Option<InferredTypeData<'db>> {
        if local.module(self.db) != self.module_key {
            return None;
        }

        let type_id = TypeId::new(local.type_id(self.db).index());
        if !self.in_progress.contains(&type_id) {
            return None;
        }

        let raw = self.js_info.raw_types.get(type_id.index())?;
        if let RawTypeData::TypeofExpression(expression) = raw
            && let RawTypeofExpression::This(expression) = expression.as_ref()
        {
            let parent = self.resolve_this_parent(&expression.parent);
            return self.resolve_static_member_expression(parent, member_name);
        }

        let member = match raw {
            RawTypeData::Class(class) => class
                .members
                .iter()
                .find(|member| member.kind.has_name(member_name)),
            RawTypeData::Interface(interface) => interface
                .members
                .iter()
                .find(|member| member.kind.has_name(member_name)),
            RawTypeData::Object(object) => object
                .members
                .iter()
                .find(|member| member.kind.has_name(member_name)),
            RawTypeData::Literal(literal) => {
                let RawLiteral::Object(object) = literal.as_ref() else {
                    return None;
                };
                object
                    .members()
                    .iter()
                    .find(|member| member.kind.has_name(member_name))
            }
            RawTypeData::Unknown
            | RawTypeData::Global
            | RawTypeData::BigInt
            | RawTypeData::Boolean
            | RawTypeData::Null
            | RawTypeData::Number
            | RawTypeData::String
            | RawTypeData::Symbol
            | RawTypeData::Undefined
            | RawTypeData::Conditional
            | RawTypeData::ImportNamespace(_)
            | RawTypeData::Constructor(_)
            | RawTypeData::Function(_)
            | RawTypeData::Module(_)
            | RawTypeData::Namespace(_)
            | RawTypeData::Tuple(_)
            | RawTypeData::Generic(_)
            | RawTypeData::Intersection(_)
            | RawTypeData::Union(_)
            | RawTypeData::TypeOperator(_)
            | RawTypeData::IndexedAccess(_)
            | RawTypeData::MappedType(_)
            | RawTypeData::Extends(_)
            | RawTypeData::InstanceOf(_)
            | RawTypeData::Reference(_)
            | RawTypeData::MergedReference(_)
            | RawTypeData::TypeofExpression(_)
            | RawTypeData::TypeofType(_)
            | RawTypeData::TypeofValue(_)
            | RawTypeData::AnyKeyword
            | RawTypeData::NeverKeyword
            | RawTypeData::ObjectKeyword
            | RawTypeData::ThisKeyword
            | RawTypeData::UnknownKeyword
            | RawTypeData::VoidKeyword => return None,
        }?;
        let mut ty = self.resolve(&member.ty);
        if member.is_getter()
            && let InferredTypeData::Function(function) = ty
            && let InferredReturnType::Type(return_ty) = function.return_type(self.db)
        {
            ty = *return_ty;
        }
        Some(self.member_type(ty, member.is_optional()))
    }

    /// Looks up a member, reusing the result of an identical earlier lookup.
    ///
    /// A result is cached only when computing it read no type whose resolution
    /// was still in progress and encountered no inference cycle, since either
    /// can make it less precise than the same lookup performed later.
    fn find_member_type_on_resolved_type(
        &mut self,
        ty: InferredTypeData<'db>,
        member_name: &str,
        mode: MemberLookupMode,
    ) -> Option<InferredTypeData<'db>> {
        let key = (ty, Text::from(member_name.to_owned()), mode);
        if let Some(member_ty) = self.member_lookups.get(&key) {
            return *member_ty;
        }
        let in_progress_reads = self.in_progress_reads.get();
        let encountered_inference_cycle = self.encountered_inference_cycle();
        let member_ty = find_member_type_with_resolver(self.db, self, ty, member_name, mode);
        if self.in_progress_reads.get() == in_progress_reads
            && self.encountered_inference_cycle() == encountered_inference_cycle
        {
            self.member_lookups.insert(key, member_ty);
        }
        member_ty
    }

    /// Returns the simplified method type for a `then`, `catch`, or `finally`
    /// member that lookup found on the built-in `Promise` class.
    ///
    /// Lookup reaches these members through a type derived from `Promise`, such
    /// as a subclass, an interface that extends `Promise<T>`, or a member of a
    /// union. `substitutions` supplies the value type of the receiver. See
    /// [`Self::promise_instance_method_type`] for why the declared member is not
    /// used. Returns `None` for any other member.
    fn inherited_promise_instance_method_type(
        &self,
        member_ty: InferredTypeData<'db>,
        substitutions: &[biome_js_type_info::interned_types::TypeSubstitution<'db>],
    ) -> Option<InferredTypeData<'db>> {
        // The name rules out most members before the class is expanded.
        let InferredTypeData::Function(function) = member_ty else {
            return None;
        };
        let method = function
            .name(self.db)
            .as_ref()?
            .text()
            .parse::<PromiseInstanceMethod>()
            .ok()?;
        let target = InferredTypeData::promise_class().expand_canonical_global(self.db);
        let InferredTypeData::Class(class) = target else {
            return None;
        };
        class.members(self.db).iter().find(|member| {
            !member.kind.is_static() && member.ty.expand_global_local(self.db) == member_ty
        })?;
        let receiver_value = class
            .type_parameters(self.db)
            .first()
            .and_then(|type_parameter| {
                substitutions
                    .iter()
                    .find(|substitution| substitution.generic == *type_parameter)
            })
            .map_or(InferredTypeData::Unknown, |substitution| {
                substitution.replacement
            });
        Some(self.promise_instance_method_type(&[receiver_value], method))
    }

    /// Builds the simplified `Promise` method type used by call inference.
    ///
    /// `V` is the receiver's first type argument, or `Unknown` when it has no
    /// type argument. The model keeps one fulfillment type and one rejection
    /// type and accepts either a direct value or a `Promise` from each handler.
    /// It omits the library overloads and the `null` and `undefined` alternatives
    /// accepted for handlers. Call inference uses these shapes:
    ///
    /// - `then<F = V, R = never>(onfulfilled?: (value: V) => F | Promise<F>,
    ///   onrejected?: (reason: any) => R | Promise<R>): Promise<F | R>`
    /// - `catch<R = never>(onrejected?: (reason: any) => R | Promise<R>):
    ///   Promise<V | R>`
    /// - `finally(onfinally?: () => void): Promise<V>`
    ///
    /// The handler types default to `V` and `never`. Calls with an omitted
    /// handler therefore retain the receiver value type instead of leaving an
    /// unresolved generic in the result.
    ///
    /// The declared methods are not used because call inference can't infer a
    /// handler's result through a parameter that is a union of the handler with
    /// `null` and `undefined`.
    ///
    /// The returned `Promise` is an instance of the canonical `Promise` handle.
    /// Call inference substitutes type arguments into the return type, and a
    /// substitution visits every member of a class that is an instance target.
    fn promise_instance_method_type(
        &self,
        receiver_type_parameters: &[InferredTypeData<'db>],
        method: PromiseInstanceMethod,
    ) -> InferredTypeData<'db> {
        let receiver_value = receiver_type_parameters
            .first()
            .copied()
            .unwrap_or(InferredTypeData::Unknown);
        let generic = |name, default| {
            InferredTypeData::Generic(InferredGenericTypeParameter::new(
                self.db,
                false,
                None,
                Some(default),
                Text::new_static(name),
            ))
        };
        let function = |type_parameters, parameters, return_type, name| {
            InferredTypeData::Function(InferredFunction::new(
                self.db,
                type_parameters,
                parameters,
                InferredReturnType::Type(return_type),
                false,
                Some(Text::new_static(name)),
            ))
        };
        let callback = |parameters, return_type| {
            function(Box::default(), parameters, return_type, "Promise callback")
        };
        let parameter = |name, ty, is_optional| {
            biome_js_type_info::interned_types::FunctionParameter::Named(
                InferredNamedFunctionParameter {
                    name: Text::new_static(name),
                    ty,
                    is_optional,
                    is_rest: false,
                },
            )
        };
        let promise = |value| {
            InferredTypeData::instance_of(
                self.db,
                InferredTypeData::promise_class(),
                Vec::from([value]).into_boxed_slice(),
            )
        };

        match method {
            PromiseInstanceMethod::Finally => {
                let on_finally = callback(Box::default(), InferredTypeData::VoidKeyword);
                function(
                    Box::default(),
                    Vec::from([parameter("onfinally", on_finally, true)]).into_boxed_slice(),
                    promise(receiver_value),
                    "finally",
                )
            }
            PromiseInstanceMethod::Then => {
                let fulfilled = generic("TFulfillmentHandlerValue", receiver_value);
                let rejected = generic("TRejectionHandlerValue", InferredTypeData::NeverKeyword);
                let on_fulfilled = callback(
                    Vec::from([parameter("value", receiver_value, false)]).into_boxed_slice(),
                    InferredTypeData::union_from_types(
                        self.db,
                        Vec::from([fulfilled, promise(fulfilled)]),
                    ),
                );
                let on_rejected = callback(
                    Vec::from([parameter("reason", InferredTypeData::AnyKeyword, false)])
                        .into_boxed_slice(),
                    InferredTypeData::union_from_types(
                        self.db,
                        Vec::from([rejected, promise(rejected)]),
                    ),
                );
                function(
                    Vec::from([fulfilled, rejected]).into_boxed_slice(),
                    Vec::from([
                        parameter("onfulfilled", on_fulfilled, true),
                        parameter("onrejected", on_rejected, true),
                    ])
                    .into_boxed_slice(),
                    promise(InferredTypeData::union_from_types(
                        self.db,
                        Vec::from([fulfilled, rejected]),
                    )),
                    "then",
                )
            }
            PromiseInstanceMethod::Catch => {
                let rejected = generic("TRejectionHandlerValue", InferredTypeData::NeverKeyword);
                let on_rejected = callback(
                    Vec::from([parameter("reason", InferredTypeData::AnyKeyword, false)])
                        .into_boxed_slice(),
                    InferredTypeData::union_from_types(
                        self.db,
                        Vec::from([rejected, promise(rejected)]),
                    ),
                );
                function(
                    Vec::from([rejected]).into_boxed_slice(),
                    Vec::from([parameter("onrejected", on_rejected, true)]).into_boxed_slice(),
                    promise(InferredTypeData::union_from_types(
                        self.db,
                        Vec::from([receiver_value, rejected]),
                    )),
                    "catch",
                )
            }
        }
    }

    /// Builds the single `<T>(value: T) => Promise<T>` shape used for
    /// `Promise.resolve` call inference.
    ///
    /// This omits the overload and unwrapping details of the TypeScript library
    /// declarations, which return `Promise<Awaited<T>>`. Call inference does
    /// not reliably evaluate `Awaited<T>` in a return type, so the declared
    /// overloads are not used.
    ///
    /// The returned `Promise` is an instance of the canonical `Promise` handle,
    /// for the reason given on [`Self::promise_instance_method_type`].
    fn promise_resolve_type(&self) -> InferredTypeData<'db> {
        let value = InferredTypeData::Generic(InferredGenericTypeParameter::new(
            self.db,
            false,
            None,
            None,
            Text::new_static("TResolveValue"),
        ));
        let parameter = biome_js_type_info::interned_types::FunctionParameter::Named(
            InferredNamedFunctionParameter {
                name: Text::new_static("value"),
                ty: value,
                is_optional: false,
                is_rest: false,
            },
        );
        InferredTypeData::Function(InferredFunction::new(
            self.db,
            Vec::from([value]).into_boxed_slice(),
            Vec::from([parameter]).into_boxed_slice(),
            InferredReturnType::Type(InferredTypeData::instance_of(
                self.db,
                InferredTypeData::promise_class(),
                Vec::from([value]).into_boxed_slice(),
            )),
            false,
            Some(Text::new_static("resolve")),
        ))
    }

    fn resolve_global_name(&mut self, name: &str) -> Option<InferredTypeData<'db>> {
        global_type_id_for_qualifier(&TypeReferenceQualifier::from_path(
            ScopeId::GLOBAL,
            Path::from(Text::new_owned(name.into())),
        ))
        .map(|id| super::globals::global_type(self.db, id))
    }

    fn member_type(
        &mut self,
        ty: InferredTypeData<'db>,
        is_optional: bool,
    ) -> InferredTypeData<'db> {
        if is_optional {
            InferredTypeData::union_from_types(
                self.db,
                Vec::from([ty, InferredTypeData::Undefined]),
            )
        } else {
            self.resolve_inferred_type(ty)
        }
    }

    pub(super) fn optional_chain_result(
        &mut self,
        object: InferredTypeData<'db>,
        result: InferredTypeData<'db>,
    ) -> InferredTypeData<'db> {
        if self.type_contains_nullish(object) {
            InferredTypeData::union_from_types(
                self.db,
                Vec::from([result, InferredTypeData::Undefined]),
            )
        } else {
            result
        }
    }

    fn type_contains_nullish(&mut self, ty: InferredTypeData<'db>) -> bool {
        let mut seen = FxHashSet::default();
        let mut pending = Vec::from([ty]);

        for _ in 0..MAX_CONDITIONAL_TYPE_STEPS {
            let Some(ty) = pending.pop() else {
                return false;
            };
            let ty = self.resolve_inferred_type(ty);
            if !seen.insert(ty) {
                continue;
            }
            match ty {
                InferredTypeData::Null
                | InferredTypeData::Undefined
                | InferredTypeData::VoidKeyword => return true,
                InferredTypeData::Union(union) => {
                    pending.extend(union.types(self.db).iter().copied());
                }
                InferredTypeData::Extends(extends) => match self.select_conditional_branch(extends)
                {
                    Some(branch) => pending.push(branch),
                    // Either branch may be nullish.
                    None => return true,
                },
                InferredTypeData::Unknown
                | InferredTypeData::Global
                | InferredTypeData::GlobalType(_)
                | InferredTypeData::GlobalLocal(_)
                | InferredTypeData::BigInt
                | InferredTypeData::Boolean
                | InferredTypeData::Number
                | InferredTypeData::String
                | InferredTypeData::Symbol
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
                | InferredTypeData::TypeOperator(_)
                | InferredTypeData::IndexedAccess(_)
                | InferredTypeData::MappedType(_)
                | InferredTypeData::Literal(_)
                | InferredTypeData::InstanceOf(_)
                | InferredTypeData::MergedReference(_)
                | InferredTypeData::TypeofExpression(_)
                | InferredTypeData::TypeofType(_)
                | InferredTypeData::TypeofValue(_)
                | InferredTypeData::AnyKeyword
                | InferredTypeData::NeverKeyword
                | InferredTypeData::ObjectKeyword
                | InferredTypeData::ThisKeyword
                | InferredTypeData::UnknownKeyword => {}
            }
        }

        false
    }

    /// Returns the type of the variable that a destructuring pattern binds
    /// to `field` of a value of type `subject`, as `v` in `const { v } = s`.
    pub(super) fn resolve_destructure_field(
        &mut self,
        subject: InferredTypeData<'db>,
        field: &RawDestructureField,
    ) -> Option<InferredTypeData<'db>> {
        match field {
            RawDestructureField::Index {
                index,
                has_initializer,
            } => {
                let ty = self.resolve_element_type_at_index(subject, *index)?;
                Some(self.destructured_type(ty, *has_initializer))
            }
            RawDestructureField::Name {
                name,
                has_initializer,
            } => {
                let ty = self.resolve_static_member_expression(subject, name.text())?;
                Some(self.destructured_type(ty, *has_initializer))
            }
            RawDestructureField::RestExcept(names) => {
                Some(self.resolve_rest_except_expression(subject, names))
            }
            RawDestructureField::RestFrom(index) => {
                self.resolve_element_types_from_index(subject, *index)
            }
        }
    }

    /// Resolves the type held at a fixed index of `subject`.
    ///
    /// See [`Self::resolve_element_type`] for how unions contribute.
    fn resolve_element_type_at_index(
        &mut self,
        subject: InferredTypeData<'db>,
        index: usize,
    ) -> Option<InferredTypeData<'db>> {
        self.resolve_element_type(subject, Some(index))
    }

    /// Resolves the type read by indexing `subject` with a `number` whose value
    /// is not known, such as `items[i]`. Every element of a tuple can be read,
    /// and the index may be out of bounds, so the result includes `undefined`.
    fn resolve_element_type_at_unknown_index(
        &mut self,
        subject: InferredTypeData<'db>,
    ) -> Option<InferredTypeData<'db>> {
        self.resolve_element_type(subject, None)
    }

    /// Resolves the type held at `index` of `subject`, or at any index when
    /// `index` is `None`.
    ///
    /// Each member of a union contributes the type it holds at that index, and
    /// the contributions are collected into a union. A member that holds
    /// nothing there, which includes `null` and `undefined`, contributes
    /// nothing rather than discarding what the other members contributed. In
    /// this example the result is `string | number`:
    ///
    /// ```ts
    /// declare const rows: string[] | number[] | null;
    /// rows?.[0];
    /// ```
    ///
    /// An intersection contributes the element that its tuple operands
    /// declare at a known index (see [`Self::intersection_element_type`]).
    ///
    /// The result is `None` when nothing contributes. Nesting deeper than the
    /// work limit yields `Unknown`, because the unvisited members may hold any
    /// type.
    fn resolve_element_type(
        &mut self,
        subject: InferredTypeData<'db>,
        index: Option<usize>,
    ) -> Option<InferredTypeData<'db>> {
        let mut seen = FxHashSet::default();
        let mut pending = Vec::from([subject]);
        let mut cursor = 0;
        let mut remaining_steps = MAX_ELEMENT_INDEX_STEPS;
        let mut types = Vec::new();

        // Members are read in order so the collected union keeps the order the
        // source wrote them in.
        while cursor < pending.len() {
            let subject = self.resolve_inferred_type(pending[cursor]);
            cursor += 1;
            if !seen.insert(subject) {
                continue;
            }
            if remaining_steps == 0 {
                return Some(InferredTypeData::Unknown);
            }
            remaining_steps -= 1;

            match subject {
                InferredTypeData::Tuple(tuple) => match index {
                    Some(index) => {
                        if let Some(element) = tuple.elements(self.db).get(index) {
                            let ty = self.tuple_element_type(element);
                            let element_ty = self
                                .optional_element_type(ty, element.is_optional || element.is_rest);
                            types.push(element_ty);
                        }
                    }
                    None => {
                        for element in tuple.elements(self.db) {
                            let ty = self.tuple_element_type(element);
                            let element_ty = self.optional_element_type(ty, true);
                            types.push(element_ty);
                        }
                    }
                },
                InferredTypeData::InstanceOf(instance) if self.is_array_instance(instance) => {
                    if let Some(ty) = instance.type_parameters(self.db).first() {
                        let element_ty = self.optional_element_type(*ty, true);
                        types.push(element_ty);
                    }
                }
                // `readonly T[]` and `readonly` tuples hold the elements of
                // their operand.
                InferredTypeData::TypeOperator(operator)
                    if operator.operator(self.db) == biome_js_type_info::TypeOperator::Readonly =>
                {
                    pending.push(operator.ty(self.db));
                }
                InferredTypeData::Union(union) => {
                    pending.extend(union.types(self.db).iter().copied());
                }
                InferredTypeData::Extends(extends) => match self.select_conditional_branch(extends)
                {
                    Some(branch) => pending.push(branch),
                    None => return Some(InferredTypeData::Unknown),
                },
                InferredTypeData::Intersection(intersection) => {
                    if let Some(index) = index {
                        types.extend(self.intersection_element_type(intersection, index));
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
                | InferredTypeData::Class(_)
                | InferredTypeData::Constructor(_)
                | InferredTypeData::Function(_)
                | InferredTypeData::Interface(_)
                | InferredTypeData::Module(_)
                | InferredTypeData::Namespace(_)
                | InferredTypeData::Object(_)
                | InferredTypeData::Generic(_)
                | InferredTypeData::Local(_)
                | InferredTypeData::TypeOperator(_)
                | InferredTypeData::IndexedAccess(_)
                | InferredTypeData::MappedType(_)
                | InferredTypeData::Literal(_)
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
                | InferredTypeData::VoidKeyword => {}
            }
        }

        collected_type_result(self.db, types)
    }

    /// Returns the type of the element at `index` of an intersection, which
    /// is the intersection of the elements that tuple operands declare there,
    /// as for a property that several operands declare. An array operand
    /// declares no element: TypeScript reads its element type through an index
    /// signature, which doesn't count when an operand declares the element.
    /// So `t[0]` on `[string | number] & string[]` is `string | number`.
    ///
    /// Returns `None` when no tuple operand declares the element. A rest
    /// element doesn't count, so the result can only be wider.
    fn intersection_element_type(
        &mut self,
        intersection: InferredIntersection<'db>,
        index: usize,
    ) -> Option<InferredTypeData<'db>> {
        let mut elements = Vec::new();
        for operand in intersection.types(self.db) {
            let mut operand = self.resolve_inferred_type(*operand);
            if let InferredTypeData::TypeOperator(operator) = operand
                && operator.operator(self.db) == biome_js_type_info::TypeOperator::Readonly
            {
                operand = self.resolve_inferred_type(operator.ty(self.db));
            }
            let InferredTypeData::Tuple(tuple) = operand else {
                continue;
            };
            if let Some(element) = tuple.elements(self.db).get(index)
                && !element.is_rest
            {
                elements.push(self.optional_element_type(element.ty, element.is_optional));
            }
        }
        (!elements.is_empty()).then(|| InferredTypeData::intersection_from_types(self.db, elements))
    }

    fn resolve_element_types_from_index(
        &mut self,
        subject: InferredTypeData<'db>,
        index: usize,
    ) -> Option<InferredTypeData<'db>> {
        match self.resolve_inferred_type(subject) {
            InferredTypeData::Tuple(tuple) => {
                let elements = tuple
                    .elements(self.db)
                    .iter()
                    .skip(index)
                    .cloned()
                    .collect::<Box<[InferredTupleElementType<'db>]>>();
                Some(InferredTypeData::Tuple(InferredTuple::new(
                    self.db,
                    elements,
                    tuple.is_inferred_array(self.db),
                )))
            }
            InferredTypeData::InstanceOf(instance)
                if self
                    .resolve_inferred_type(instance.ty(self.db))
                    .is_array_class(self.db) =>
            {
                let type_parameters = instance
                    .type_parameters(self.db)
                    .first()
                    .copied()
                    .into_iter()
                    .collect::<Box<[InferredTypeData<'db>]>>();
                Some(InferredTypeData::array_instance(self.db, type_parameters))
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
            | InferredTypeData::Class(_)
            | InferredTypeData::Constructor(_)
            | InferredTypeData::Function(_)
            | InferredTypeData::Interface(_)
            | InferredTypeData::Module(_)
            | InferredTypeData::Namespace(_)
            | InferredTypeData::Object(_)
            | InferredTypeData::Generic(_)
            | InferredTypeData::Local(_)
            | InferredTypeData::Intersection(_)
            | InferredTypeData::Union(_)
            | InferredTypeData::TypeOperator(_)
            | InferredTypeData::IndexedAccess(_)
            | InferredTypeData::MappedType(_)
            | InferredTypeData::Extends(_)
            | InferredTypeData::Literal(_)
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

    /// Returns the type of the object that the rest element of an object
    /// pattern takes from a value of type `subject`, without the properties
    /// `excluded_names`.
    ///
    /// As in TypeScript, a union gives the union of the rest objects of its
    /// members other than `null` and `undefined`, so
    /// `const { ...rest } = flag ? { a: 1 } : { b: 2 }` gives
    /// `{ a: 1 } | { b: 2 }`. A union with more than
    /// [`MAX_REST_UNION_MEMBERS`] members gives Unknown.
    fn resolve_rest_except_expression(
        &mut self,
        subject: InferredTypeData<'db>,
        excluded_names: &[Text],
    ) -> InferredTypeData<'db> {
        let mut resolved = self.resolve_inferred_type(subject);
        // An annotation that names an alias of a union, as `s: S` with
        // `type S = A | B`, is an instance of the alias.
        if let InferredTypeData::InstanceOf(instance) = resolved
            && instance.type_parameters(self.db).is_empty()
            && let target @ InferredTypeData::Union(_) =
                self.resolve_inferred_type(instance.ty(self.db))
        {
            resolved = target;
        }
        let InferredTypeData::Union(union) = resolved else {
            return self.resolve_rest_except_member(subject, excluded_names);
        };
        let members = union.types(self.db).to_vec();
        if members.len() > MAX_REST_UNION_MEMBERS {
            return InferredTypeData::Unknown;
        }
        let rests: Vec<_> = members
            .into_iter()
            .filter(|member| {
                !matches!(member, InferredTypeData::Null | InferredTypeData::Undefined)
            })
            .map(|member| self.resolve_rest_except_member(member, excluded_names))
            .collect();
        if rests.is_empty() {
            return InferredTypeData::object_from_members(self.db, Vec::new());
        }
        InferredTypeData::union_from_types(self.db, rests)
    }

    /// Returns the rest object of [`Self::resolve_rest_except_expression`]
    /// for `subject`, which is a member of a union or not a union. A union
    /// that `subject` resolves to gives an object without members.
    fn resolve_rest_except_member(
        &mut self,
        subject: InferredTypeData<'db>,
        excluded_names: &[Text],
    ) -> InferredTypeData<'db> {
        match self.resolve_inferred_type(subject) {
            InferredTypeData::Class(class) => {
                let mut members = Vec::new();
                let mut seen_names = Vec::new();
                collect_rest_members(
                    &mut members,
                    &mut seen_names,
                    class.members(self.db),
                    excluded_names,
                    RestMemberMode::ClassStatic,
                );
                InferredTypeData::object_from_members(self.db, members)
            }
            InferredTypeData::InstanceOf(instance) => {
                let target = self.resolve_inferred_type(instance.ty(self.db));
                self.rest_object_from_type(target, excluded_names)
            }
            subject @ (InferredTypeData::Unknown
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
            | InferredTypeData::VoidKeyword) => self.rest_object_from_type(subject, excluded_names),
        }
    }

    fn rest_object_from_type(
        &mut self,
        ty: InferredTypeData<'db>,
        excluded_names: &[Text],
    ) -> InferredTypeData<'db> {
        let mut members = Vec::new();
        let mut seen_names = Vec::new();
        let mut seen_types = FxHashSet::default();
        let mut pending = Vec::from([ty]);
        for _ in 0..MAX_REST_MEMBER_STEPS {
            let Some(ty) = pending.pop() else {
                break;
            };
            let ty = self.resolve_inferred_type(ty);
            if !seen_types.insert(ty) {
                continue;
            }

            match ty {
                InferredTypeData::Class(class) => {
                    collect_rest_members(
                        &mut members,
                        &mut seen_names,
                        class.members(self.db),
                        excluded_names,
                        RestMemberMode::Instance,
                    );
                    // The parent class is pushed last, so it is searched before
                    // the interface bases.
                    let ClassParents {
                        extends,
                        interface_bases,
                    } = class.parents(self.db);
                    pending.extend(interface_bases.iter().rev().copied());
                    pending.extend(*extends);
                }
                InferredTypeData::InstanceOf(instance) => pending.push(instance.ty(self.db)),
                InferredTypeData::Interface(interface) => collect_rest_members(
                    &mut members,
                    &mut seen_names,
                    interface.members(self.db),
                    excluded_names,
                    RestMemberMode::Instance,
                ),
                InferredTypeData::Literal(literal) => {
                    if let InferredLiteral::Object(own_members) = literal.literal(self.db) {
                        collect_rest_members(
                            &mut members,
                            &mut seen_names,
                            own_members,
                            excluded_names,
                            RestMemberMode::Instance,
                        );
                    }
                }
                InferredTypeData::Module(module) => collect_rest_members(
                    &mut members,
                    &mut seen_names,
                    module.members(self.db),
                    excluded_names,
                    RestMemberMode::Instance,
                ),
                InferredTypeData::Namespace(namespace) => collect_rest_members(
                    &mut members,
                    &mut seen_names,
                    namespace.members(self.db),
                    excluded_names,
                    RestMemberMode::Instance,
                ),
                InferredTypeData::Object(object) => {
                    collect_rest_members(
                        &mut members,
                        &mut seen_names,
                        object.members(self.db),
                        excluded_names,
                        RestMemberMode::Instance,
                    );
                    if let Some(prototype) = object.prototype(self.db) {
                        pending.push(prototype);
                    }
                }
                InferredTypeData::Extends(extends) => match self.select_conditional_branch(extends)
                {
                    Some(branch) => pending.push(branch),
                    None => return InferredTypeData::Unknown,
                },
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
                | InferredTypeData::MergedReference(_)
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

        InferredTypeData::object_from_members(self.db, members)
    }

    /// Returns the type of the values that `for...of` produces from `subject`.
    pub(super) fn resolve_iterable_value_type(
        &mut self,
        subject: InferredTypeData<'db>,
    ) -> Option<InferredTypeData<'db>> {
        let subject = self.resolve_inferred_type(subject);
        if let InferredTypeData::InstanceOf(instance) = subject
            && self
                .resolve_inferred_type(instance.ty(self.db))
                .is_array_class(self.db)
        {
            return instance.type_parameters(self.db).first().copied();
        }
        self.resolve_iterator_protocol_value_type(subject)
    }

    /// Follows the iteration protocol, `subject[Symbol.iterator]().next()`, and
    /// returns the `value` of the results that are not marked `done: true`.
    fn resolve_iterator_protocol_value_type(
        &mut self,
        subject: InferredTypeData<'db>,
    ) -> Option<InferredTypeData<'db>> {
        let symbol = biome_js_type_info::interned_types::well_known_symbol_type("iterator")?;
        let iterator_method = self.resolve_computed_member_expression(subject, symbol)?;
        let iterator = self.resolve_inferred_call_expression(iterator_method, &[]);
        let next = self.resolve_static_member_expression(iterator, "next")?;
        let result = self.resolve_inferred_call_expression(next, &[]);
        let result = self.expand_generic_alias_instance(result);
        let results = if let InferredTypeData::Union(union) = result {
            union.types(self.db).to_vec()
        } else {
            Vec::from([result])
        };

        let mut values = Vec::new();
        for result in results {
            let done = self
                .resolve_static_member_expression(result, "done")
                .map(|done| self.resolve_inferred_type(done));
            if let Some(InferredTypeData::Literal(literal)) = done
                && matches!(literal.literal(self.db), InferredLiteral::Boolean(done) if done.as_bool())
            {
                continue;
            }
            values.push(self.resolve_static_member_expression(result, "value")?);
        }
        match <[_; 1]>::try_from(values) {
            Ok([value]) => Some(value),
            Err(values) if values.is_empty() => None,
            Err(values) => Some(InferredTypeData::union_from_types(self.db, values)),
        }
    }

    /// Expands an instance of a generic type alias, such as
    /// `IteratorResult<T, TReturn>`, into the aliased type with the instance's
    /// type arguments substituted. Other types are returned resolved.
    fn expand_generic_alias_instance(
        &mut self,
        ty: InferredTypeData<'db>,
    ) -> InferredTypeData<'db> {
        let ty = self.resolve_inferred_type(ty);
        let InferredTypeData::InstanceOf(instance) = ty else {
            return ty;
        };
        let alias = self.resolve_inferred_type(instance.ty(self.db));
        let InferredTypeData::InstanceOf(alias_instance) = alias else {
            return ty;
        };
        if alias_instance.type_parameters(self.db).is_empty() {
            return ty;
        }
        let substitutions = super::lookup::substitutions_for_instance(
            self.db,
            alias,
            instance.type_parameters(self.db),
            &[],
        );
        let expanded =
            super::lookup::apply_substitutions(self.db, alias_instance.ty(self.db), &substitutions);
        self.resolve_inferred_type(expanded)
    }

    /// Returns whether `instance` is an instance of `Array` or of
    /// `ReadonlyArray`, whose first type argument is the type of its elements.
    fn is_array_instance(&mut self, instance: InferredTypeInstance<'db>) -> bool {
        let target = self.resolve_inferred_type(instance.ty(self.db));
        target.is_array_class(self.db) || target.is_readonly_array_interface(self.db)
    }

    /// Returns the type of one value that `element` of a tuple holds. A rest
    /// element, such as `...number[]` in `[string, ...number[]]`, holds values
    /// of its array's element type, `number`, and holds `Unknown` when its type
    /// isn't an array, such as a type parameter.
    fn tuple_element_type(
        &mut self,
        element: &InferredTupleElementType<'db>,
    ) -> InferredTypeData<'db> {
        if !element.is_rest {
            return element.ty;
        }
        if let InferredTypeData::InstanceOf(instance) = self.resolve_inferred_type(element.ty)
            && self.is_array_instance(instance)
        {
            instance
                .type_parameters(self.db)
                .first()
                .copied()
                .unwrap_or(InferredTypeData::Unknown)
        } else {
            InferredTypeData::Unknown
        }
    }

    fn optional_element_type(
        &mut self,
        ty: InferredTypeData<'db>,
        is_optional: bool,
    ) -> InferredTypeData<'db> {
        let ty = self.resolve_inferred_type(ty);
        if is_optional {
            InferredTypeData::union_from_types(
                self.db,
                Vec::from([ty, InferredTypeData::Undefined]),
            )
        } else {
            ty
        }
    }

    pub(super) fn resolve_addition_expression(
        &mut self,
        left: InferredTypeData<'db>,
        right: InferredTypeData<'db>,
    ) -> Option<InferredTypeData<'db>> {
        match (
            self.coerced_addition_operand_type(left),
            self.coerced_addition_operand_type(right),
        ) {
            (Some(InferredTypeData::BigInt), Some(InferredTypeData::BigInt)) => {
                Some(InferredTypeData::BigInt)
            }
            (Some(InferredTypeData::Number), Some(InferredTypeData::Number)) => {
                Some(InferredTypeData::Number)
            }
            (Some(InferredTypeData::String), _) | (_, Some(InferredTypeData::String)) => {
                Some(InferredTypeData::String)
            }
            (Some(InferredTypeData::Unknown), Some(InferredTypeData::Unknown)) => {
                Some(InferredTypeData::Unknown)
            }
            _ => None,
        }
    }

    fn coerced_addition_operand_type(
        &mut self,
        ty: InferredTypeData<'db>,
    ) -> Option<InferredTypeData<'db>> {
        match self.resolve_inferred_type(ty) {
            InferredTypeData::BigInt => Some(InferredTypeData::BigInt),
            InferredTypeData::Boolean
            | InferredTypeData::Null
            | InferredTypeData::Number
            | InferredTypeData::Undefined => Some(InferredTypeData::Number),
            InferredTypeData::Class(_)
            | InferredTypeData::InstanceOf(_)
            | InferredTypeData::Interface(_)
            | InferredTypeData::Object(_)
            | InferredTypeData::ObjectKeyword
            | InferredTypeData::Tuple(_)
            | InferredTypeData::String => Some(InferredTypeData::String),
            InferredTypeData::Literal(literal) => match literal.literal(self.db) {
                InferredLiteral::BigInt(_) => Some(InferredTypeData::BigInt),
                InferredLiteral::Boolean(_) | InferredLiteral::Number(_) => {
                    Some(InferredTypeData::Number)
                }
                InferredLiteral::Object(_)
                | InferredLiteral::RegExp(_)
                | InferredLiteral::String(_)
                | InferredLiteral::Template(_) => Some(InferredTypeData::String),
            },
            InferredTypeData::Unknown => Some(InferredTypeData::Unknown),
            InferredTypeData::Global
            | InferredTypeData::GlobalType(_)
            | InferredTypeData::GlobalLocal(_)
            | InferredTypeData::Symbol
            | InferredTypeData::Conditional
            | InferredTypeData::Constructor(_)
            | InferredTypeData::Function(_)
            | InferredTypeData::Module(_)
            | InferredTypeData::Namespace(_)
            | InferredTypeData::Generic(_)
            | InferredTypeData::Local(_)
            | InferredTypeData::Intersection(_)
            | InferredTypeData::Union(_)
            | InferredTypeData::TypeOperator(_)
            | InferredTypeData::IndexedAccess(_)
            | InferredTypeData::MappedType(_)
            | InferredTypeData::Extends(_)
            | InferredTypeData::MergedReference(_)
            | InferredTypeData::TypeofExpression(_)
            | InferredTypeData::TypeofType(_)
            | InferredTypeData::TypeofValue(_)
            | InferredTypeData::AnyKeyword
            | InferredTypeData::NeverKeyword
            | InferredTypeData::ThisKeyword
            | InferredTypeData::UnknownKeyword
            | InferredTypeData::VoidKeyword => None,
        }
    }

    /// Returns the type of `-argument` and `~argument` as TypeScript gives
    /// it: `bigint` when `argument` has a bigint type and no number type, as
    /// `-(flag ? 1n : 2n)`, `number | bigint` when it has both, and `number`
    /// when it has no bigint type. Each member of a union counts.
    ///
    /// Returns Unknown when a bigint type meets a type that Biome can't
    /// classify, such as a generic, when a conditional type can't select a
    /// branch, and when the types to visit exceed
    /// [`MAX_CONDITIONAL_BRANCH_STEPS`].
    fn resolve_number_or_bigint_unary_expression(
        &mut self,
        argument: InferredTypeData<'db>,
    ) -> InferredTypeData<'db> {
        let mut pending = vec![argument];
        let mut has_bigint = false;
        let mut has_number = false;
        let mut has_unclassified = false;
        for _ in 0..MAX_CONDITIONAL_BRANCH_STEPS {
            let Some(argument) = pending.pop() else {
                return if !has_bigint {
                    InferredTypeData::Number
                } else if has_unclassified {
                    InferredTypeData::Unknown
                } else if has_number {
                    InferredTypeData::union_from_types(
                        self.db,
                        Vec::from([InferredTypeData::Number, InferredTypeData::BigInt]),
                    )
                } else {
                    InferredTypeData::BigInt
                };
            };
            match self.resolve_inferred_type(argument) {
                // Annotations such as `bigint` are instances of the keyword.
                InferredTypeData::InstanceOf(instance)
                    if instance.type_parameters(self.db).is_empty() =>
                {
                    pending.push(instance.ty(self.db));
                }
                InferredTypeData::Extends(extends) => {
                    match self.select_conditional_branch(extends) {
                        Some(branch) => pending.push(branch),
                        None => return InferredTypeData::Unknown,
                    }
                }
                InferredTypeData::Union(union) => {
                    pending.extend(union.types(self.db).iter().copied());
                }
                InferredTypeData::BigInt => has_bigint = true,
                InferredTypeData::Literal(literal)
                    if matches!(literal.literal(self.db), InferredLiteral::BigInt(_)) =>
                {
                    has_bigint = true;
                }
                // `any` and `unknown` may be numbers.
                InferredTypeData::Number
                | InferredTypeData::AnyKeyword
                | InferredTypeData::UnknownKeyword => has_number = true,
                InferredTypeData::Literal(literal)
                    if matches!(literal.literal(self.db), InferredLiteral::Number(_)) =>
                {
                    has_number = true;
                }
                InferredTypeData::Unknown
                | InferredTypeData::Global
                | InferredTypeData::GlobalType(_)
                | InferredTypeData::GlobalLocal(_)
                | InferredTypeData::Conditional
                | InferredTypeData::Generic(_)
                | InferredTypeData::Local(_)
                | InferredTypeData::Intersection(_)
                | InferredTypeData::TypeOperator(_)
                | InferredTypeData::IndexedAccess(_)
                | InferredTypeData::MappedType(_)
                | InferredTypeData::MergedReference(_)
                | InferredTypeData::TypeofExpression(_)
                | InferredTypeData::TypeofType(_)
                | InferredTypeData::TypeofValue(_)
                | InferredTypeData::ThisKeyword => has_unclassified = true,
                InferredTypeData::Boolean
                | InferredTypeData::Null
                | InferredTypeData::String
                | InferredTypeData::Symbol
                | InferredTypeData::Undefined
                | InferredTypeData::Class(_)
                | InferredTypeData::Constructor(_)
                | InferredTypeData::Function(_)
                | InferredTypeData::Interface(_)
                | InferredTypeData::Module(_)
                | InferredTypeData::Namespace(_)
                | InferredTypeData::Object(_)
                | InferredTypeData::Tuple(_)
                | InferredTypeData::Literal(_)
                | InferredTypeData::InstanceOf(_)
                | InferredTypeData::NeverKeyword
                | InferredTypeData::ObjectKeyword
                | InferredTypeData::VoidKeyword => {}
            }
        }
        InferredTypeData::Unknown
    }

    fn resolve_typeof_operator(
        &mut self,
        argument: InferredTypeData<'db>,
    ) -> InferredTypeData<'db> {
        match self.resolve_inferred_type(argument) {
            InferredTypeData::BigInt => self.typeof_string_literal("bigint"),
            InferredTypeData::Boolean => self.typeof_string_literal("boolean"),
            InferredTypeData::Function(_) => self.typeof_string_literal("function"),
            InferredTypeData::Literal(literal) => match literal.literal(self.db) {
                InferredLiteral::BigInt(_) => self.typeof_string_literal("bigint"),
                InferredLiteral::Boolean(_) => self.typeof_string_literal("boolean"),
                InferredLiteral::Object(_) | InferredLiteral::RegExp(_) => {
                    self.typeof_string_literal("object")
                }
                InferredLiteral::Number(_) => self.typeof_string_literal("number"),
                InferredLiteral::String(_) | InferredLiteral::Template(_) => {
                    self.typeof_string_literal("string")
                }
            },
            InferredTypeData::Null => self.typeof_string_literal("object"),
            InferredTypeData::Number => self.typeof_string_literal("number"),
            InferredTypeData::Object(_) | InferredTypeData::Tuple(_) => {
                self.typeof_string_literal("object")
            }
            InferredTypeData::String => self.typeof_string_literal("string"),
            InferredTypeData::Symbol => self.typeof_string_literal("symbol"),
            InferredTypeData::Undefined => self.typeof_string_literal("undefined"),
            InferredTypeData::Unknown
            | InferredTypeData::Global
            | InferredTypeData::GlobalType(_)
            | InferredTypeData::GlobalLocal(_)
            | InferredTypeData::Conditional
            | InferredTypeData::Class(_)
            | InferredTypeData::Constructor(_)
            | InferredTypeData::Interface(_)
            | InferredTypeData::Module(_)
            | InferredTypeData::Namespace(_)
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
            | InferredTypeData::VoidKeyword => self.typeof_return_union(),
        }
    }

    fn typeof_return_union(&self) -> InferredTypeData<'db> {
        global_types(self.db).typeof_return_union()
    }

    fn typeof_string_literal(&self, value: &'static str) -> InferredTypeData<'db> {
        global_types(self.db).typeof_literal(value)
    }

    fn conditional_type(&mut self, ty: InferredTypeData<'db>) -> ConditionalType {
        let mut conditional = ConditionalType::Unknown;
        let mut seen = FxHashSet::default();
        let mut pending = Vec::from([ty]);

        for _ in 0..MAX_CONDITIONAL_TYPE_STEPS {
            let Some(ty) = pending.pop() else {
                return conditional;
            };
            let ty = self.resolve_inferred_type(ty);
            if !seen.insert(ty) {
                continue;
            }

            if let Some(next) = ty.conditional_type_shallow(self.db) {
                conditional = if conditional == ConditionalType::Unknown {
                    next
                } else {
                    conditional.merged_with(next)
                };
            } else {
                match ty {
                    InferredTypeData::InstanceOf(instance) => pending.push(instance.ty(self.db)),
                    InferredTypeData::Intersection(intersection) => {
                        pending.extend(intersection.types(self.db).iter().rev().copied())
                    }
                    InferredTypeData::MergedReference(reference) => pending.extend(
                        [
                            reference.namespace_ty(self.db),
                            reference.value_ty(self.db),
                            reference.ty(self.db),
                        ]
                        .into_iter()
                        .flatten(),
                    ),
                    InferredTypeData::Union(union) => {
                        pending.extend(union.types(self.db).iter().rev().copied());
                    }
                    InferredTypeData::TypeofExpression(expression) => pending.push(
                        self.resolve_inferred_typeof_expression(expression.expression(self.db))
                            .unwrap_or(InferredTypeData::Unknown),
                    ),
                    InferredTypeData::TypeofType(ty) => pending.push(ty.ty(self.db)),
                    InferredTypeData::TypeofValue(value) => pending.push(value.ty(self.db)),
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
                    | InferredTypeData::TypeOperator(_)
                    | InferredTypeData::IndexedAccess(_)
                    | InferredTypeData::MappedType(_)
                    | InferredTypeData::Extends(_)
                    | InferredTypeData::Literal(_)
                    | InferredTypeData::AnyKeyword
                    | InferredTypeData::NeverKeyword
                    | InferredTypeData::ObjectKeyword
                    | InferredTypeData::ThisKeyword
                    | InferredTypeData::UnknownKeyword
                    | InferredTypeData::VoidKeyword => return ConditionalType::Unknown,
                }
            }

            if conditional != ConditionalType::Unknown && !conditional.is_mergeable() {
                return conditional;
            }
        }

        ConditionalType::Unknown
    }

    fn filter_type_to_subset(
        &mut self,
        ty: InferredTypeData<'db>,
        subset: ConditionalSubset,
    ) -> Option<InferredTypeData<'db>> {
        let mut types = Vec::new();
        let mut seen = FxHashSet::default();
        let mut pending = Vec::from([ty]);

        for _ in 0..MAX_CONDITIONAL_FILTER_STEPS {
            let Some(ty) = pending.pop() else {
                return collected_type_result(self.db, types);
            };
            let ty = self.resolve_inferred_type(ty);
            if !seen.insert(ty) {
                continue;
            }

            match self.filter_action(ty, subset) {
                FilterAction::Mapped(ty) => types.push(ty),
                FilterAction::Retained => match ty {
                    InferredTypeData::InstanceOf(instance) => {
                        let target = self.resolve_inferred_type(instance.ty(self.db));
                        if target.should_flatten_instance(instance.type_parameters(self.db)) {
                            pending.push(target);
                        } else {
                            types.push(ty);
                        }
                    }
                    InferredTypeData::Union(union) => {
                        pending.extend(union.types(self.db).iter().rev().copied());
                    }
                    InferredTypeData::TypeofExpression(expression) => pending.push(
                        self.resolve_inferred_typeof_expression(expression.expression(self.db))
                            .unwrap_or(InferredTypeData::Unknown),
                    ),
                    InferredTypeData::TypeofType(ty) => pending.push(ty.ty(self.db)),
                    InferredTypeData::TypeofValue(value) => pending.push(value.ty(self.db)),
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
                    | InferredTypeData::TypeOperator(_)
                    | InferredTypeData::IndexedAccess(_)
                    | InferredTypeData::MappedType(_)
                    | InferredTypeData::Extends(_)
                    | InferredTypeData::Literal(_)
                    | InferredTypeData::MergedReference(_)
                    | InferredTypeData::AnyKeyword
                    | InferredTypeData::NeverKeyword
                    | InferredTypeData::ObjectKeyword
                    | InferredTypeData::ThisKeyword
                    | InferredTypeData::UnknownKeyword
                    | InferredTypeData::VoidKeyword => types.push(ty),
                },
                FilterAction::Stripped => {}
            }
        }

        None
    }

    fn filter_action(
        &self,
        ty: InferredTypeData<'db>,
        subset: ConditionalSubset,
    ) -> FilterAction<'db> {
        match subset {
            ConditionalSubset::Falsy => match ty {
                // `0n`, `false`, and `""` are the only falsy values of their
                // types. `number` stays broad because `-0` and `NaN` are falsy
                // as well as `0`.
                InferredTypeData::BigInt => FilterAction::Mapped(self.bigint_literal("0n")),
                InferredTypeData::Boolean => FilterAction::Mapped(self.boolean_literal(false)),
                InferredTypeData::String => FilterAction::Mapped(self.string_literal("")),
                InferredTypeData::Unknown
                | InferredTypeData::Global
                | InferredTypeData::GlobalType(_)
                | InferredTypeData::GlobalLocal(_)
                | InferredTypeData::Null
                | InferredTypeData::Number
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
                | InferredTypeData::VoidKeyword => {
                    if ty
                        .conditional_type_shallow(self.db)
                        .is_none_or(|conditional| !conditional.is_truthy())
                    {
                        FilterAction::Retained
                    } else {
                        FilterAction::Stripped
                    }
                }
            },
            ConditionalSubset::Truthy => match ty {
                InferredTypeData::Boolean => FilterAction::Mapped(self.boolean_literal(true)),
                InferredTypeData::Unknown
                | InferredTypeData::Global
                | InferredTypeData::GlobalType(_)
                | InferredTypeData::GlobalLocal(_)
                | InferredTypeData::BigInt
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
                | InferredTypeData::VoidKeyword => {
                    if ty
                        .conditional_type_shallow(self.db)
                        .is_none_or(|conditional| !conditional.is_falsy())
                    {
                        FilterAction::Retained
                    } else {
                        FilterAction::Stripped
                    }
                }
            },
            ConditionalSubset::NonNullish => {
                if ty
                    .conditional_type_shallow(self.db)
                    .is_none_or(|conditional| !conditional.is_nullish())
                {
                    FilterAction::Retained
                } else {
                    FilterAction::Stripped
                }
            }
        }
    }

    fn bigint_literal(&self, value: &'static str) -> InferredTypeData<'db> {
        InferredTypeData::Literal(InferredInternedLiteral::new(
            self.db,
            InferredLiteral::BigInt(Text::new_static(value)),
        ))
    }

    fn boolean_literal(&self, value: bool) -> InferredTypeData<'db> {
        InferredTypeData::Literal(InferredInternedLiteral::new(
            self.db,
            InferredLiteral::Boolean(value.into()),
        ))
    }

    fn string_literal(&self, value: &'static str) -> InferredTypeData<'db> {
        InferredTypeData::Literal(InferredInternedLiteral::new(
            self.db,
            InferredLiteral::String(Text::new_static(value).into()),
        ))
    }
}

#[derive(Clone, Copy)]
enum RestMemberMode {
    Instance,
    ClassStatic,
}

fn collect_rest_members<'db>(
    members: &mut Vec<InferredTypeMember<'db>>,
    seen_names: &mut Vec<Text>,
    source_members: &[InferredTypeMember<'db>],
    excluded_names: &[Text],
    mode: RestMemberMode,
) {
    for member in source_members {
        if !rest_member_mode_allows(member, mode) {
            continue;
        }
        let Some(name) = member.kind.name() else {
            continue;
        };
        if excluded_names
            .iter()
            .any(|excluded_name| excluded_name.text() == name.text())
        {
            continue;
        }
        if seen_names
            .iter()
            .any(|seen_name| seen_name.text() == name.text())
        {
            continue;
        }

        seen_names.push(name);
        members.push(member.clone());
    }
}

fn rest_member_mode_allows(member: &InferredTypeMember<'_>, mode: RestMemberMode) -> bool {
    match mode {
        RestMemberMode::Instance => !member.kind.is_static(),
        RestMemberMode::ClassStatic => member.kind.is_static() && !member.kind.is_constructor(),
    }
}

enum FilterAction<'db> {
    Mapped(InferredTypeData<'db>),
    Retained,
    Stripped,
}
