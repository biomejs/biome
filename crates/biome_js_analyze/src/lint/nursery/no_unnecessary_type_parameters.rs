use crate::{services::typed::Typed, utils::builtin_collection::is_global_reference};
use biome_analyze::{
    Rule, RuleDiagnostic, RuleDomain, RuleSource, context::RuleContext, declare_lint_rule,
};
use biome_console::markup;
use biome_js_semantic::{ReferencesExtensions, SemanticModel};
use biome_js_syntax::{
    AnyFunctionLike, AnyJsClass, AnyJsClassMember, ClassMemberName, JsFunctionBody,
    JsInitializerClause, JsLanguage, JsParameters, JsReferenceIdentifier, T, TsAnyType,
    TsArrayType, TsCallSignatureTypeMember, TsConstructSignatureTypeMember,
    TsDeclareFunctionDeclaration, TsDeclareFunctionExportDefaultDeclaration,
    TsIndexSignatureClassMember, TsIndexSignatureTypeMember, TsMappedType,
    TsMethodSignatureClassMember, TsMethodSignatureTypeMember, TsParenthesizedType,
    TsPropertyParameter, TsReferenceType, TsReturnTypeAnnotation, TsTupleType, TsTypeArguments,
    TsTypeOperatorType, TsTypeParameter, TsTypeParameters, TsTypeofType,
    binding_ext::AnyJsBindingDeclaration, type_ext::AnyTsFunctionType,
};
use biome_js_type_info::InferredType;
use biome_rowan::{AstNode, AstSeparatedList, SyntaxKindSet, WalkEvent, declare_node_union};
use biome_rule_options::no_unnecessary_type_parameters::NoUnnecessaryTypeParametersOptions;

declare_lint_rule! {
    /// Disallow type parameters used only once in a function, method, or class signature.
    ///
    /// A type parameter can relate two inputs or connect an input to a return value.
    /// When it appears only once, using its constraint or `unknown` directly can make the signature clearer.
    ///
    /// The rule counts inferred return types and ignores local uses inside function bodies.
    /// It skips unused type parameters and type arguments such as `T` in `Map<string, T>`.
    /// Array and tuple elements count as a single use in function inputs and readonly outputs.
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```ts,expect_diagnostic
    /// declare function log<T extends string>(message: T): void;
    /// ```
    ///
    /// ```ts,expect_diagnostic
    /// declare function parse<T>(text: string): T;
    /// ```
    ///
    /// ### Valid
    ///
    /// ```ts
    /// declare function log(message: string): void;
    /// declare function parse(text: string): unknown;
    /// function identity<T>(value: T) {
    ///     return value;
    /// }
    /// ```
    ///
    /// ## See Also
    ///
    /// - [`noUnusedVariables`](https://biomejs.dev/linter/rules/no-unused-variables/) reports unused type parameters.
    pub NoUnnecessaryTypeParameters {
        version: "next",
        name: "noUnnecessaryTypeParameters",
        language: "ts",
        recommended: false,
        sources: &[RuleSource::EslintTypeScript("no-unnecessary-type-parameters").inspired()],
        domains: &[RuleDomain::Types],
    }
}

impl Rule for NoUnnecessaryTypeParameters {
    type Query = Typed<TsTypeParameters>;
    type State = TsTypeParameter;
    type Signals = Box<[Self::State]>;
    type Options = NoUnnecessaryTypeParametersOptions;

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        let parameters = ctx.query();
        let (Some(signature), Some(model)) = (parameters.parent::<AnySignature>(), ctx.model())
        else {
            return Box::default();
        };

        let mut candidates = parameters
            .items()
            .iter()
            .flatten()
            .filter(|param| has_single_use(model, &signature, param))
            .peekable();
        if candidates.peek().is_none() || !can_exclude_implicit_uses(ctx, &signature) {
            return Box::default();
        }
        candidates.collect()
    }

    fn diagnostic(_: &RuleContext<Self>, param: &Self::State) -> Option<RuleDiagnostic> {
        let name = param.name().ok()?.ident_token().ok()?;
        let constraint = param
            .constraint()
            .and_then(|clause| clause.ty().ok())
            .filter(|ty| !TsAnyType::can_cast(ty.syntax().kind()));
        let diagnostic = RuleDiagnostic::new(
            rule_category!(),
            name.text_trimmed_range(),
            markup! { "The type parameter "<Emphasis>{name.text_trimmed()}</Emphasis>" is used only once in this signature." },
        )
        .note("A type parameter makes the signature harder to read when it doesn't connect two types.");
        Some(if constraint.is_some() {
            diagnostic.note(markup! { "Consider using the constraint directly and removing "<Emphasis>{name.text_trimmed()}</Emphasis>"." })
        } else {
            diagnostic.note(markup! { "Consider using "<Emphasis>"unknown"</Emphasis>" instead and removing "<Emphasis>{name.text_trimmed()}</Emphasis>"." })
        })
    }
}

declare_node_union! {
    AnySignature = AnyFunctionLike | AnyJsClass | AnyTsFunctionType
        | TsCallSignatureTypeMember | TsConstructSignatureTypeMember
        | TsDeclareFunctionDeclaration | TsDeclareFunctionExportDefaultDeclaration
        | TsMethodSignatureClassMember | TsMethodSignatureTypeMember
}

fn has_single_use(
    model: &SemanticModel,
    signature: &AnySignature,
    param: &TsTypeParameter,
) -> bool {
    let Ok(name) = param.name() else { return false };
    let body = match signature {
        AnySignature::AnyFunctionLike(function) => function.body().ok().map(|body| body.range()),
        _ => None,
    };
    let mut seen = false;
    for reference in name.all_references(model) {
        if body.is_some_and(|body| body.contains(reference.range_start())) {
            continue;
        }
        let Some(id) = JsReferenceIdentifier::cast(reference.syntax_near(param.syntax())) else {
            return false;
        };
        if param.range().contains_range(id.range()) {
            // A self-referential constraint cannot replace its own parameter.
            return false;
        }
        match usage(model, signature, &id) {
            Usage::Local => {}
            Usage::Multiple => return false,
            Usage::Single if seen => return false,
            Usage::Single => seen = true,
        }
    }
    seen
}

enum Usage {
    Local,
    Single,
    Multiple,
}

const REPEATED_USES: SyntaxKindSet<JsLanguage> = TsIndexSignatureClassMember::KIND_SET
    .union(TsIndexSignatureTypeMember::KIND_SET)
    .union(TsPropertyParameter::KIND_SET);

fn usage(model: &SemanticModel, signature: &AnySignature, id: &JsReferenceIdentifier) -> Usage {
    let in_class = matches!(signature, AnySignature::AnyJsClass(_));
    let mut result = Usage::Single;
    let mut mutable_array = false;
    for parent in id.syntax().ancestors().skip(1) {
        let kind = parent.kind();
        if JsFunctionBody::can_cast(kind) || JsInitializerClause::can_cast(kind) {
            return Usage::Local;
        }
        if REPEATED_USES.matches(kind) {
            result = Usage::Multiple;
        } else if let Some(mapped) = TsMappedType::cast_ref(&parent) {
            // A mapped value can appear in more than one property.
            if mapped
                .mapped_type()
                .is_some_and(|value| value.range().contains_range(id.range()))
                && (mapped.as_clause().is_some()
                    || !mapped
                        .keys_type()
                        .is_ok_and(|keys| keys.omit_parentheses().is_literal_type()))
            {
                result = Usage::Multiple;
            }
        } else if JsParameters::can_cast(kind) {
            mutable_array = false;
        } else if TsReturnTypeAnnotation::can_cast(kind) || AnyTsFunctionType::can_cast(kind) {
            // Callers can both read and write elements of a mutable result.
            if mutable_array {
                result = Usage::Multiple;
            }
        } else if let Some(args) = TsTypeArguments::cast_ref(&parent) {
            // Other generic containers can expose the argument through several members.
            match global_array_kind(model, &args) {
                Some(ArrayKind::Mutable) if !in_class => mutable_array = true,
                Some(ArrayKind::Readonly) if !in_class => {}
                _ => result = Usage::Multiple,
            }
        } else if TsArrayType::can_cast(kind) || TsTupleType::can_cast(kind) {
            if in_class {
                result = Usage::Multiple;
            }
            let readonly = parent
                .ancestors()
                .skip(1)
                .find(|node| !TsParenthesizedType::can_cast(node.kind()))
                .and_then(TsTypeOperatorType::cast)
                .and_then(|operator| operator.operator_token().ok())
                .is_some_and(|op| op.kind() == T![readonly]);
            mutable_array |= !readonly;
        }
        if &parent == signature.syntax() {
            break;
        }
    }
    result
}

enum ArrayKind {
    Mutable,
    Readonly,
}

fn global_array_kind(model: &SemanticModel, args: &TsTypeArguments) -> Option<ArrayKind> {
    let name = args.parent::<TsReferenceType>()?.name().ok()?;
    let id = name.as_js_reference_identifier()?;
    let kind = match id.value_token().ok()?.text_trimmed() {
        "Array" => ArrayKind::Mutable,
        "ReadonlyArray" => ArrayKind::Readonly,
        _ => return None,
    };
    is_global_reference(id, model).then_some(kind)
}

const SIGNATURE_KINDS: SyntaxKindSet<JsLanguage> = TsTypeofType::KIND_SET
    .union(JsFunctionBody::KIND_SET)
    .union(JsInitializerClause::KIND_SET);

fn can_exclude_implicit_uses(
    ctx: &RuleContext<NoUnnecessaryTypeParameters>,
    signature: &AnySignature,
) -> bool {
    // A type query such as `typeof input` can refer indirectly to the type parameter.
    let mut walk = signature.syntax().preorder_of_kinds(SIGNATURE_KINDS);
    while let Some(event) = walk.next() {
        if let WalkEvent::Enter(node) = event {
            if TsTypeofType::can_cast(node.kind()) {
                return false;
            }
            if let Some(initializer) = JsInitializerClause::cast_ref(&node)
                && is_inferred_parameter_default(&initializer)
                && !initializer_excludes_type_parameters(ctx, &initializer)
            {
                return false;
            }
            walk.skip_subtree();
        }
    }
    match signature {
        AnySignature::AnyFunctionLike(function) => match function {
            AnyFunctionLike::AnyJsFunction(function) => {
                function.return_type_annotation().is_some()
                    || ctx
                        .return_type_of_function(function)
                        .is_some_and(excludes_type_parameters)
            }
            AnyFunctionLike::JsMethodClassMember(method) => {
                member_has_no_implicit_use(ctx, &method.clone().into())
            }
            AnyFunctionLike::JsMethodObjectMember(method) => {
                method.return_type_annotation().is_some()
                    || method
                        .name()
                        .ok()
                        .and_then(|name| name.name())
                        .and_then(|name| ctx.return_type_of_member(method.syntax(), name.text()))
                        .is_some_and(excludes_type_parameters)
            }
            AnyFunctionLike::JsConstructorClassMember(_) => true,
        },
        AnySignature::AnyJsClass(class) => class
            .members()
            .into_iter()
            .all(|member| member_has_no_implicit_use(ctx, &member)),
        _ => true,
    }
}

fn member_has_no_implicit_use(
    ctx: &RuleContext<NoUnnecessaryTypeParameters>,
    member: &AnyJsClassMember,
) -> bool {
    match member {
        AnyJsClassMember::JsMethodClassMember(method)
            if method.return_type_annotation().is_none() => {}
        AnyJsClassMember::JsGetterClassMember(getter) if getter.return_type().is_none() => {}
        AnyJsClassMember::JsPropertyClassMember(property) => {
            // An unannotated field can acquire its type from a constructor assignment.
            return property
                .property_annotation()
                .and_then(|annotation| annotation.type_annotation().ok().flatten())
                .is_some()
                || property
                    .value()
                    .is_some_and(|value| initializer_excludes_type_parameters(ctx, &value));
        }
        _ => return true,
    }
    let Some(name) = member.name().ok().flatten().and_then(|name| name.name()) else {
        return false;
    };
    let ty = match name {
        ClassMemberName::Public(name) => ctx.return_type_of_member(member.syntax(), name.text()),
        ClassMemberName::Private(name) => {
            ctx.return_type_of_member(member.syntax(), &format!("#{}", name.text()))
        }
    };
    ty.is_some_and(excludes_type_parameters)
}

fn is_inferred_parameter_default(initializer: &JsInitializerClause) -> bool {
    let Some(binding) = initializer.parent::<AnyJsBindingDeclaration>() else {
        return false;
    };
    match binding
        .parent_binding_pattern_declaration()
        .unwrap_or(binding)
    {
        AnyJsBindingDeclaration::JsFormalParameter(param) => param.type_annotation().is_none(),
        AnyJsBindingDeclaration::JsRestParameter(param) => param.type_annotation().is_none(),
        _ => false,
    }
}

fn initializer_excludes_type_parameters(
    ctx: &RuleContext<NoUnnecessaryTypeParameters>,
    initializer: &JsInitializerClause,
) -> bool {
    initializer
        .expression()
        .ok()
        .and_then(|expr| ctx.type_of_expression(&expr))
        .is_some_and(excludes_type_parameters)
}

// An inferred object or function can contain a nested reference to the type parameter.
fn excludes_type_parameters(ty: InferredType<'_>) -> bool {
    ty.is_primitive() || ty.is_never()
}
