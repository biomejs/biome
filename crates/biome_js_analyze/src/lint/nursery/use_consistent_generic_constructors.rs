use crate::JsRuleAction;
use crate::services::semantic::Semantic;
use crate::utils::indexed_collection::TYPED_ARRAY_CONSTRUCTORS;
use biome_analyze::{
    FixKind, Rule, RuleDiagnostic, RuleSource, context::RuleContext, declare_lint_rule,
};
use biome_console::markup;
use biome_js_factory::make;
use biome_js_syntax::{
    AnyJsExpression, AnyTsName, AnyTsPropertyAnnotation, AnyTsType, AnyTsVariableAnnotation,
    JsFormalParameter, JsInitializerClause, JsNewExpression, JsPropertyClassMember,
    JsReferenceIdentifier, JsVariableDeclarator, T, TsTypeAnnotation, TsTypeArguments,
};
use biome_rowan::{
    AstNode, AstNodeExt, BatchMutationExt, Direction, TextRange,
    TriviaPieceKind, declare_node_union,
};
use biome_rule_options::use_consistent_generic_constructors::{
    GenericConstructorStyle, UseConsistentGenericConstructorsOptions,
};

declare_lint_rule! {
    /// Require the type arguments of a constructor call to be written in a consistent place.
    ///
    /// Type arguments can go on the type annotation (`const map: Map<string, number> = new Map();`)
    /// or on the constructor call (`const map = new Map<string, number>();`).
    /// By default, this rule requires them on the constructor call.
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```ts,expect_diagnostic
    /// const map: Map<string, number> = new Map();
    /// ```
    ///
    /// ```ts,expect_diagnostic
    /// class Cache {
    ///     keys: Set<string> = new Set();
    /// }
    /// ```
    ///
    /// ```ts,expect_diagnostic
    /// function track(seen: Set<string> = new Set()) {}
    /// ```
    ///
    /// ### Valid
    ///
    /// ```ts
    /// const map = new Map<string, number>();
    /// const set = new Set();
    /// const names: Set<string> = new Set<string>();
    /// const shapes: Collection<Shape> = new ShapeList();
    /// ```
    ///
    /// ## Options
    ///
    /// ### `style`
    ///
    /// Default: `"constructor"`
    ///
    /// Where type arguments must be written:
    /// - `"constructor"`: on the constructor call, as in `new Map<string, number>()`.
    /// - `"typeAnnotation"`: on the type annotation, as in `const map: Map<string, number> = new Map()`.
    ///
    /// :::note
    /// If your project enables the TypeScript option [`isolatedDeclarations`](https://www.typescriptlang.org/tsconfig/#isolatedDeclarations),
    /// use `"typeAnnotation"`.
    /// That option requires type annotations on exported variables, so moving the type arguments to the constructor call causes a type error.
    /// :::
    ///
    /// ```json,options
    /// {
    ///     "options": {
    ///         "style": "typeAnnotation"
    ///     }
    /// }
    /// ```
    ///
    /// #### Invalid
    ///
    /// ```ts,expect_diagnostic,use_options
    /// const map = new Map<string, number>();
    /// ```
    ///
    /// #### Valid
    ///
    /// ```ts,use_options
    /// const map: Map<string, number> = new Map();
    /// const set = new Set();
    /// ```
    pub UseConsistentGenericConstructors {
        version: "2.6.11",
        name: "useConsistentGenericConstructors",
        language: "ts",
        sources: &[RuleSource::EslintTypeScript("consistent-generic-constructors").same()],
        recommended: false,
        fix_kind: FixKind::Unsafe,
    }
}

declare_node_union! {
    pub AnyGenericConstructorTarget = JsFormalParameter | JsPropertyClassMember | JsVariableDeclarator
}

impl Rule for UseConsistentGenericConstructors {
    type Query = Semantic<AnyGenericConstructorTarget>;
    type State = ();
    type Signals = Option<Self::State>;
    type Options = UseConsistentGenericConstructorsOptions;

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        let node = ctx.query();
        let new_expression = node.new_expression()?;
        let callee = callee_name(&new_expression)?;
        let callee = callee.value_token().ok()?;
        let annotation = node.type_annotation();
        if let Some(annotation) = &annotation {
            let AnyTsType::TsReferenceType(reference) = annotation.ty().ok()?.omit_parentheses()
            else {
                return None;
            };
            let AnyTsName::JsReferenceIdentifier(name) = reference.name().ok()? else {
                return None;
            };
            let name_token = name.value_token().ok()?;
            let name_text = name_token.text_trimmed();
            if name_text != callee.text_trimmed() {
                return None;
            }
            // The built-in typed arrays have a type argument with a default that their
            // constructors don't accept, so the type arguments can't move to the constructor
            // call.
            if TYPED_ARRAY_CONSTRUCTORS.binary_search(&name_text).is_ok()
                && ctx.model().binding(&name).is_none()
            {
                return None;
            }
        }
        let has_constructor_arguments = new_expression.type_arguments().is_some();
        match ctx.options().style() {
            GenericConstructorStyle::Constructor => {
                let has_annotation_arguments = annotation
                    .and_then(|annotation| annotation_type_arguments(&annotation))
                    .is_some();
                (has_annotation_arguments && !has_constructor_arguments).then_some(())
            }
            GenericConstructorStyle::TypeAnnotation => {
                (annotation.is_none() && has_constructor_arguments).then_some(())
            }
        }
    }

    fn diagnostic(ctx: &RuleContext<Self>, _state: &Self::State) -> Option<RuleDiagnostic> {
        let style = ctx.options().style();
        Some(
            RuleDiagnostic::new(
                rule_category!(),
                ctx.query().range(),
                match style {
                    GenericConstructorStyle::Constructor => markup! {
                        "The type arguments are written on the type annotation instead of the constructor call."
                    },
                    GenericConstructorStyle::TypeAnnotation => markup! {
                        "The type arguments are written on the constructor call instead of the type annotation."
                    },
                },
            )
            .note(markup! {
                "Writing type arguments in the same place every time makes the code easier to read."
            })
            .note(match style {
                GenericConstructorStyle::Constructor => markup! {
                    "Move the type arguments to the constructor call and remove the type annotation."
                },
                GenericConstructorStyle::TypeAnnotation => markup! {
                    "Move the type arguments to a type annotation."
                },
            }),
        )
    }

    fn action(ctx: &RuleContext<Self>, _state: &Self::State) -> Option<JsRuleAction> {
        let node = ctx.query();
        let (fixed, message) = match ctx.options().style() {
            GenericConstructorStyle::Constructor => (
                move_to_constructor(node)?,
                markup! { "Move the type arguments to the constructor call." },
            ),
            GenericConstructorStyle::TypeAnnotation => (
                move_to_type_annotation(node)?,
                markup! { "Move the type arguments to a type annotation." },
            ),
        };
        let mut mutation = ctx.root().begin();
        mutation.replace_node_discard_trivia(node.clone(), fixed);
        Some(JsRuleAction::new(
            ctx.metadata().action_category(ctx.category(), ctx.group()),
            ctx.metadata().applicability(),
            message,
            mutation,
        ))
    }
}

impl AnyGenericConstructorTarget {
    fn initializer(&self) -> Option<JsInitializerClause> {
        match self {
            Self::JsFormalParameter(parameter) => parameter.initializer(),
            Self::JsPropertyClassMember(property) => property.value(),
            Self::JsVariableDeclarator(declarator) => declarator.initializer(),
        }
    }

    /// Returns the `new` expression that initializes this node, ignoring parentheses.
    fn new_expression(&self) -> Option<JsNewExpression> {
        match self.initializer()?.expression().ok()?.omit_parentheses() {
            AnyJsExpression::JsNewExpression(expression) => Some(expression),
            _ => None,
        }
    }

    /// Returns the type annotation, including the one inside an optional (`?:`) or
    /// definite (`!:`) annotation.
    fn type_annotation(&self) -> Option<TsTypeAnnotation> {
        match self {
            Self::JsFormalParameter(parameter) => parameter.type_annotation(),
            Self::JsPropertyClassMember(property) => match property.property_annotation()? {
                AnyTsPropertyAnnotation::TsTypeAnnotation(annotation) => Some(annotation),
                AnyTsPropertyAnnotation::TsOptionalPropertyAnnotation(annotation) => {
                    annotation.type_annotation()
                }
                AnyTsPropertyAnnotation::TsDefinitePropertyAnnotation(annotation) => {
                    annotation.type_annotation().ok()
                }
            },
            Self::JsVariableDeclarator(declarator) => match declarator.variable_annotation()? {
                AnyTsVariableAnnotation::TsTypeAnnotation(annotation) => Some(annotation),
                AnyTsVariableAnnotation::TsDefiniteVariableAnnotation(annotation) => {
                    annotation.type_annotation().ok()
                }
            },
        }
    }

    /// Returns a copy of this node with its type annotation replaced by `annotation`.
    ///
    /// The `?` of an optional property is kept. The `!` of a definite annotation is removed
    /// along with the type, because TypeScript doesn't allow `!` together with a value.
    fn with_type_annotation(self, annotation: Option<TsTypeAnnotation>) -> Self {
        match self {
            Self::JsFormalParameter(parameter) => parameter.with_type_annotation(annotation).into(),
            Self::JsPropertyClassMember(property) => {
                let property_annotation = match property.property_annotation() {
                    Some(AnyTsPropertyAnnotation::TsOptionalPropertyAnnotation(optional)) => {
                        Some(optional.with_type_annotation(annotation).into())
                    }
                    _ => annotation.map(AnyTsPropertyAnnotation::from),
                };
                property.with_property_annotation(property_annotation).into()
            }
            Self::JsVariableDeclarator(declarator) => declarator
                .with_variable_annotation(annotation.map(AnyTsVariableAnnotation::from))
                .into(),
        }
    }
}

/// Returns the name of the class that `expression` creates, when the class is referred to
/// by name.
fn callee_name(expression: &JsNewExpression) -> Option<JsReferenceIdentifier> {
    match expression.callee().ok()? {
        AnyJsExpression::JsIdentifierExpression(identifier) => identifier.name().ok(),
        _ => None,
    }
}

/// Returns the type arguments of the type in `annotation`, such as `<string>` in
/// `: Set<string>`.
fn annotation_type_arguments(annotation: &TsTypeAnnotation) -> Option<TsTypeArguments> {
    match annotation.ty().ok()?.omit_parentheses() {
        AnyTsType::TsReferenceType(reference) => reference.type_arguments(),
        _ => None,
    }
}

/// Builds the fix for the `"constructor"` style: removes the type annotation and adds its
/// type arguments to the constructor call.
///
/// Returns `None` when the fix would drop a comment.
fn move_to_constructor(node: &AnyGenericConstructorTarget) -> Option<AnyGenericConstructorTarget> {
    let annotation = node.type_annotation()?;
    let type_arguments = annotation_type_arguments(&annotation)?;
    // Comments inside the type arguments move with them, and comments after the annotation
    // move to the token before it. Other comments have nowhere to go.
    let annotation_range = annotation.syntax().text_range_with_trivia();
    let kept = [
        type_arguments.syntax().text_trimmed_range(),
        TextRange::new(
            annotation.syntax().text_trimmed_range().end(),
            annotation_range.end(),
        ),
    ];
    if has_dropped_comments(&annotation, &kept) {
        return None;
    }
    let annotation_trailing = annotation.syntax().last_trailing_trivia()?;
    let node = node.clone().with_type_annotation(None);

    // The token before `=` is now the token that came before the annotation.
    let before_initializer = node.initializer()?.syntax().first_token()?.prev_token()?;
    let node = node.replace_token_discard_trivia(
        before_initializer.clone(),
        before_initializer.append_trivia_pieces(annotation_trailing.pieces()),
    )?;

    let new_expression = node.new_expression()?;
    let callee = new_expression.callee().ok()?;
    let callee_trailing = callee.syntax().last_trailing_trivia()?;
    let type_arguments = type_arguments.trim_comments_and_trivia()?;
    // The callee's trailing trivia moves to the end of the new code, so that a line comment
    // after the callee doesn't swallow the added code.
    let fixed_expression = new_expression
        .clone()
        .with_callee(callee.with_trailing_trivia_pieces([])?);
    let fixed_expression = match new_expression.arguments() {
        Some(_) => fixed_expression.with_type_arguments(Some(
            type_arguments.append_trivia_pieces(callee_trailing.pieces())?,
        )),
        None => fixed_expression
            .with_type_arguments(Some(type_arguments))
            .with_arguments(Some(make::js_call_arguments(
                make::token(T!['(']),
                make::js_call_argument_list([], []),
                make::token(T![')']).with_trailing_trivia_pieces(callee_trailing.pieces()),
            ))),
    };
    node.replace_node_discard_trivia(new_expression, fixed_expression)
}

/// Builds the fix for the `"typeAnnotation"` style: removes the type arguments from the
/// constructor call and adds a type annotation with them.
///
/// Returns `None` when the fix would drop a comment.
fn move_to_type_annotation(
    node: &AnyGenericConstructorTarget,
) -> Option<AnyGenericConstructorTarget> {
    let new_expression = node.new_expression()?;
    let type_arguments = new_expression.type_arguments()?;
    // Comments before `<` are only possible after a line break, and have nowhere to go.
    // A line comment after the callee needs the line break before `<`, which the fix removes,
    // so the comment would swallow the code after it.
    let l_angle = type_arguments.syntax().first_token()?;
    if l_angle.has_leading_comments()
        || l_angle
            .prev_token()?
            .trailing_trivia()
            .pieces()
            .any(|piece| piece.is_comments() && piece.text().starts_with("//"))
    {
        return None;
    }
    let name = callee_name(&new_expression)?.value_token().ok()?;
    let type_arguments_trailing = type_arguments.syntax().last_trailing_trivia()?;
    let fixed_expression = new_expression
        .clone()
        .with_type_arguments(None)
        .with_callee(
            new_expression
                .callee()
                .ok()?
                .append_trivia_pieces(type_arguments_trailing.pieces())?,
        );

    // The annotation goes before `=`, and takes over the trailing trivia of the token there.
    let before_initializer = node.initializer()?.syntax().first_token()?.prev_token()?;
    let annotation = make::ts_type_annotation(
        make::token(T![:]).with_trailing_trivia([(TriviaPieceKind::Whitespace, " ")]),
        make::ts_reference_type(AnyTsName::JsReferenceIdentifier(
            make::js_reference_identifier(make::ident(name.text_trimmed())),
        ))
        .with_type_arguments(type_arguments.trim_comments_and_trivia()?)
        .build()
        .into(),
    )
    .with_trailing_trivia_pieces(before_initializer.trailing_trivia().pieces())?;

    let node = node.clone().replace_node_discard_trivia(new_expression, fixed_expression)?;
    let before_initializer = node.initializer()?.syntax().first_token()?.prev_token()?;
    let node = node.replace_token_discard_trivia(
        before_initializer.clone(),
        before_initializer.with_trailing_trivia_pieces([]),
    )?;
    Some(node.with_type_annotation(Some(annotation)))
}

/// Whether `annotation` contains a comment outside the ranges in `kept`.
fn has_dropped_comments(annotation: &TsTypeAnnotation, kept: &[TextRange]) -> bool {
    annotation
        .syntax()
        .descendants_tokens(Direction::Next)
        .flat_map(|token| {
            token
                .leading_trivia()
                .pieces()
                .chain(token.trailing_trivia().pieces())
        })
        .filter(|piece| piece.is_comments())
        .any(|comment| {
            let range = comment.text_range();
            !kept.iter().any(|kept| kept.contains_range(range))
        })
}
