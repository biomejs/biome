use super::*;

pub(super) fn convert_pattern(
    ctx: &ConvertCtx<'_>,
    pattern: &AnyJsBindingPattern,
) -> Result<PatternLike> {
    match pattern {
        AnyJsBindingPattern::AnyJsBinding(binding) => Ok(PatternLike::Identifier(
            convert_binding_identifier(ctx, binding.syntax())?,
        )),
        AnyJsBindingPattern::JsObjectBindingPattern(pattern) => Ok(PatternLike::ObjectPattern(
            convert_object_binding_pattern(ctx, pattern)?,
        )),
        AnyJsBindingPattern::JsArrayBindingPattern(pattern) => Ok(PatternLike::ArrayPattern(
            ArrayPattern {
                base: ctx.base(pattern.syntax().text_trimmed_range()),
                elements: pattern
                    .elements()
                    .into_iter()
                    .map(|element| {
                        match element.map_err(|_| missing("JsArrayBindingPattern", "element"))? {
                            biome_js_syntax::AnyJsArrayBindingPatternElement::JsArrayBindingPatternElement(element) => {
                                let converted = convert_pattern(
                                    ctx,
                                    &element.pattern().map_err(|_| {
                                        missing("JsArrayBindingPatternElement", "pattern")
                                    })?,
                                )?;
                                convert_optional_default_pattern(ctx, converted, element.init())
                                    .map(Some)
                            }
                            biome_js_syntax::AnyJsArrayBindingPatternElement::JsArrayBindingPatternRestElement(element) => {
                                Ok(Some(PatternLike::RestElement(RestElement {
                                    base: ctx.base(element.syntax().text_trimmed_range()),
                                    argument: Box::new(convert_pattern(
                                        ctx,
                                        &element.pattern().map_err(|_| {
                                            missing("JsArrayBindingPatternRestElement", "pattern")
                                        })?,
                                    )?),
                                    type_annotation: None,
                                    decorators: None,
                                })))
                            }
                            biome_js_syntax::AnyJsArrayBindingPatternElement::JsArrayHole(_) => Ok(None),
                        }
                    })
                    .collect::<Result<Vec<_>>>()?,
                type_annotation: None,
                decorators: None,
            },
        )),
    }
}

pub(super) fn convert_object_binding_pattern(
    ctx: &ConvertCtx<'_>,
    pattern: &JsObjectBindingPattern,
) -> Result<ObjectPattern> {
    Ok(ObjectPattern {
        base: ctx.base(pattern.syntax().text_trimmed_range()),
        properties: pattern
            .properties()
            .into_iter()
            .map(|property| {
                match property.map_err(|_| missing("JsObjectBindingPattern", "property"))? {
                    AnyJsObjectBindingPatternMember::JsObjectBindingPatternProperty(property) => {
                        let member = property
                            .member()
                            .map_err(|_| missing("JsObjectBindingPatternProperty", "member"))?;
                        let computed =
                            matches!(member, AnyJsObjectMemberName::JsComputedMemberName(_));
                        let converted = convert_pattern(
                            ctx,
                            &property.pattern().map_err(|_| {
                                missing("JsObjectBindingPatternProperty", "pattern")
                            })?,
                        )?;
                        Ok(ObjectPatternProperty::ObjectProperty(ObjectPatternProp {
                            base: ctx.base(property.syntax().text_trimmed_range()),
                            key: Box::new(convert_object_member_name(ctx, member)?),
                            value: Box::new(convert_optional_default_pattern(
                                ctx,
                                converted,
                                property.init(),
                            )?),
                            computed,
                            shorthand: false,
                            decorators: None,
                            method: None,
                        }))
                    }
                    AnyJsObjectBindingPatternMember::JsObjectBindingPatternShorthandProperty(
                        property,
                    ) => {
                        let identifier = convert_any_binding_identifier(
                            ctx,
                            &property.identifier().map_err(|_| {
                                missing("JsObjectBindingPatternShorthandProperty", "identifier")
                            })?,
                        )?;
                        Ok(ObjectPatternProperty::ObjectProperty(ObjectPatternProp {
                            base: ctx.base(property.syntax().text_trimmed_range()),
                            key: Box::new(Expression::Identifier(identifier.clone())),
                            value: Box::new(convert_optional_default_pattern(
                                ctx,
                                PatternLike::Identifier(identifier),
                                property.init(),
                            )?),
                            computed: false,
                            shorthand: true,
                            decorators: None,
                            method: None,
                        }))
                    }
                    AnyJsObjectBindingPatternMember::JsObjectBindingPatternRest(rest) => {
                        Ok(ObjectPatternProperty::RestElement(RestElement {
                            base: ctx.base(rest.syntax().text_trimmed_range()),
                            argument: Box::new(PatternLike::Identifier(
                                convert_any_binding_identifier(
                                    ctx,
                                    &rest.binding().map_err(|_| {
                                        missing("JsObjectBindingPatternRest", "binding")
                                    })?,
                                )?,
                            )),
                            type_annotation: None,
                            decorators: None,
                        }))
                    }
                    property => Err(unsupported(property.syntax())),
                }
            })
            .collect::<Result<Vec<_>>>()?,
        type_annotation: None,
        decorators: None,
    })
}

pub(super) fn convert_optional_default_pattern(
    ctx: &ConvertCtx<'_>,
    left: PatternLike,
    init: Option<biome_js_syntax::JsInitializerClause>,
) -> Result<PatternLike> {
    match init {
        Some(init) => {
            let range = optional_default_pattern_range(&left, init.syntax().text_trimmed_range());
            Ok(PatternLike::AssignmentPattern(AssignmentPattern {
                base: ctx.base(range),
                left: Box::new(left),
                right: Box::new(convert_expression(
                    ctx,
                    init.expression()
                        .map_err(|_| missing("JsInitializerClause", "expression"))?,
                )?),
                type_annotation: None,
                decorators: None,
            }))
        }
        None => Ok(left),
    }
}

fn optional_default_pattern_range(left: &PatternLike, init_range: TextRange) -> TextRange {
    let base = match left {
        PatternLike::Identifier(pattern) => &pattern.base,
        PatternLike::ObjectPattern(pattern) => &pattern.base,
        PatternLike::ArrayPattern(pattern) => &pattern.base,
        PatternLike::AssignmentPattern(pattern) => &pattern.base,
        PatternLike::RestElement(pattern) => &pattern.base,
        PatternLike::MemberExpression(pattern) => &pattern.base,
        PatternLike::TSAsExpression(pattern) => &pattern.base,
        PatternLike::TSSatisfiesExpression(pattern) => &pattern.base,
        PatternLike::TSNonNullExpression(pattern) => &pattern.base,
        PatternLike::TSTypeAssertion(pattern) => &pattern.base,
        PatternLike::TypeCastExpression(pattern) => &pattern.base,
    };
    match (base.start, base.end) {
        (Some(start), Some(end)) => TextRange::new(
            TextSize::from(start.min(u32::from(init_range.start()))),
            TextSize::from(end.max(u32::from(init_range.end()))),
        ),
        _ => init_range,
    }
}

pub(super) fn convert_assignment_pattern(
    ctx: &ConvertCtx<'_>,
    pattern: AnyJsAssignmentPattern,
) -> Result<PatternLike> {
    match pattern {
        AnyJsAssignmentPattern::AnyJsAssignment(assignment) => {
            convert_assignment_target(ctx, assignment)
        }
        AnyJsAssignmentPattern::JsArrayAssignmentPattern(pattern) => {
            Ok(PatternLike::ArrayPattern(ArrayPattern {
                base: ctx.base(pattern.syntax().text_trimmed_range()),
                elements: pattern
                    .elements()
                    .into_iter()
                    .map(|element| {
                        match element.map_err(|_| missing("JsArrayAssignmentPattern", "element"))? {
                            biome_js_syntax::AnyJsArrayAssignmentPatternElement::JsArrayAssignmentPatternElement(element) => {
                                let converted = convert_assignment_pattern(
                                    ctx,
                                    element.pattern().map_err(|_| {
                                        missing("JsArrayAssignmentPatternElement", "pattern")
                                    })?,
                                )?;
                                convert_optional_default_pattern(ctx, converted, element.init())
                                    .map(Some)
                            }
                            biome_js_syntax::AnyJsArrayAssignmentPatternElement::JsArrayAssignmentPatternRestElement(element) => {
                                Ok(Some(PatternLike::RestElement(RestElement {
                                    base: ctx.base(element.syntax().text_trimmed_range()),
                                    argument: Box::new(convert_assignment_pattern(
                                        ctx,
                                        element.pattern().map_err(|_| {
                                            missing("JsArrayAssignmentPatternRestElement", "pattern")
                                        })?,
                                    )?),
                                    type_annotation: None,
                                    decorators: None,
                                })))
                            }
                            biome_js_syntax::AnyJsArrayAssignmentPatternElement::JsArrayHole(_) => Ok(None),
                        }
                    })
                    .collect::<Result<Vec<_>>>()?,
                type_annotation: None,
                decorators: None,
            }))
        }
        AnyJsAssignmentPattern::JsObjectAssignmentPattern(pattern) => {
            Ok(PatternLike::ObjectPattern(ObjectPattern {
                base: ctx.base(pattern.syntax().text_trimmed_range()),
                properties: pattern
                    .properties()
                    .into_iter()
                    .map(|property| convert_object_assignment_pattern_member(ctx, property.map_err(|_| missing("JsObjectAssignmentPattern", "property"))?))
                    .collect::<Result<Vec<_>>>()?,
                type_annotation: None,
                decorators: None,
            }))
        }
    }
}

fn convert_object_assignment_pattern_member(
    ctx: &ConvertCtx<'_>,
    property: biome_js_syntax::AnyJsObjectAssignmentPatternMember,
) -> Result<ObjectPatternProperty> {
    match property {
        biome_js_syntax::AnyJsObjectAssignmentPatternMember::JsObjectAssignmentPatternProperty(property) => {
            let member = property
                .member()
                .map_err(|_| missing("JsObjectAssignmentPatternProperty", "member"))?;
            let computed = matches!(member, AnyJsObjectMemberName::JsComputedMemberName(_));
            let converted = convert_assignment_pattern(
                ctx,
                property
                    .pattern()
                    .map_err(|_| missing("JsObjectAssignmentPatternProperty", "pattern"))?,
            )?;
            Ok(ObjectPatternProperty::ObjectProperty(ObjectPatternProp {
                base: ctx.base(property.syntax().text_trimmed_range()),
                key: Box::new(convert_object_member_name(ctx, member)?),
                value: Box::new(convert_optional_default_pattern(ctx, converted, property.init())?),
                computed,
                shorthand: false,
                decorators: None,
                method: None,
            }))
        }
        biome_js_syntax::AnyJsObjectAssignmentPatternMember::JsObjectAssignmentPatternShorthandProperty(property) => {
            let identifier = match convert_assignment(
                ctx,
                AnyJsAssignment::JsIdentifierAssignment(
                    property
                        .identifier()
                        .map_err(|_| missing("JsObjectAssignmentPatternShorthandProperty", "identifier"))?,
                ),
            )? {
                Expression::Identifier(identifier) => identifier,
                _ => return Err(unsupported(property.syntax())),
            };
            Ok(ObjectPatternProperty::ObjectProperty(ObjectPatternProp {
                base: ctx.base(property.syntax().text_trimmed_range()),
                key: Box::new(Expression::Identifier(identifier.clone())),
                value: Box::new(convert_optional_default_pattern(
                    ctx,
                    PatternLike::Identifier(identifier),
                    property.init(),
                )?),
                computed: false,
                shorthand: true,
                decorators: None,
                method: None,
            }))
        }
        biome_js_syntax::AnyJsObjectAssignmentPatternMember::JsObjectAssignmentPatternRest(rest) => {
            let argument = convert_assignment_target(ctx, rest.target().map_err(|_| missing("JsObjectAssignmentPatternRest", "target"))?)?;
            Ok(ObjectPatternProperty::RestElement(RestElement {
                base: ctx.base(rest.syntax().text_trimmed_range()),
                argument: Box::new(argument),
                type_annotation: None,
                decorators: None,
            }))
        }
        property => Err(unsupported(property.syntax())),
    }
}

/// Converts the target of an assignment into the pattern that an assignment
/// or a destructuring holds.
fn convert_assignment_target(
    ctx: &ConvertCtx<'_>,
    assignment: AnyJsAssignment,
) -> Result<PatternLike> {
    match convert_assignment(ctx, assignment)? {
        Expression::Identifier(identifier) => Ok(PatternLike::Identifier(identifier)),
        Expression::MemberExpression(member) => Ok(PatternLike::MemberExpression(member)),
        Expression::TSAsExpression(expression) => Ok(PatternLike::TSAsExpression(expression)),
        Expression::TSSatisfiesExpression(expression) => {
            Ok(PatternLike::TSSatisfiesExpression(expression))
        }
        Expression::TSNonNullExpression(expression) => {
            Ok(PatternLike::TSNonNullExpression(expression))
        }
        Expression::TSTypeAssertion(expression) => Ok(PatternLike::TSTypeAssertion(expression)),
        _ => Err(ReactCompilerError::CompilerOutput(
            "unsupported assignment target".to_string(),
        )),
    }
}

pub(super) fn convert_assignment(
    ctx: &ConvertCtx<'_>,
    assignment: AnyJsAssignment,
) -> Result<Expression> {
    match assignment {
        AnyJsAssignment::JsIdentifierAssignment(identifier) => {
            let token = identifier
                .name_token()
                .map_err(|_| missing("JsIdentifierAssignment", "name_token"))?;
            Ok(Expression::Identifier(Identifier {
                base: ctx.base(identifier.syntax().text_trimmed_range()),
                name: token.text_trimmed().to_string(),
                type_annotation: None,
                optional: None,
                decorators: None,
            }))
        }
        AnyJsAssignment::JsStaticMemberAssignment(member) => {
            Ok(Expression::MemberExpression(MemberExpression {
                base: ctx.base(member.syntax().text_trimmed_range()),
                object: Box::new(convert_expression(
                    ctx,
                    member
                        .object()
                        .map_err(|_| missing("JsStaticMemberAssignment", "object"))?,
                )?),
                property: Box::new(convert_static_member_name(
                    ctx,
                    member
                        .member()
                        .map_err(|_| missing("JsStaticMemberAssignment", "member"))?,
                )?),
                computed: false,
            }))
        }
        AnyJsAssignment::JsComputedMemberAssignment(member) => {
            Ok(Expression::MemberExpression(MemberExpression {
                base: ctx.base(member.syntax().text_trimmed_range()),
                object: Box::new(convert_expression(
                    ctx,
                    member
                        .object()
                        .map_err(|_| missing("JsComputedMemberAssignment", "object"))?,
                )?),
                property: Box::new(convert_expression(
                    ctx,
                    member
                        .member()
                        .map_err(|_| missing("JsComputedMemberAssignment", "member"))?,
                )?),
                computed: true,
            }))
        }
        AnyJsAssignment::JsParenthesizedAssignment(assignment) => convert_assignment(
            ctx,
            assignment
                .assignment()
                .map_err(|_| missing("JsParenthesizedAssignment", "assignment"))?,
        ),
        AnyJsAssignment::TsAsAssignment(assignment) => {
            Ok(Expression::TSAsExpression(TSAsExpression {
                base: ctx.base(assignment.syntax().text_trimmed_range()),
                expression: Box::new(convert_assignment(
                    ctx,
                    assignment
                        .assignment()
                        .map_err(|_| missing("TsAsAssignment", "assignment"))?,
                )?),
                type_annotation: react_compiler_ast::common::RawNode::null(),
            }))
        }
        AnyJsAssignment::TsSatisfiesAssignment(assignment) => {
            Ok(Expression::TSSatisfiesExpression(TSSatisfiesExpression {
                base: ctx.base(assignment.syntax().text_trimmed_range()),
                expression: Box::new(convert_assignment(
                    ctx,
                    assignment
                        .assignment()
                        .map_err(|_| missing("TsSatisfiesAssignment", "assignment"))?,
                )?),
                type_annotation: react_compiler_ast::common::RawNode::null(),
            }))
        }
        AnyJsAssignment::TsNonNullAssertionAssignment(assignment) => {
            Ok(Expression::TSNonNullExpression(TSNonNullExpression {
                base: ctx.base(assignment.syntax().text_trimmed_range()),
                expression: Box::new(convert_assignment(
                    ctx,
                    assignment
                        .assignment()
                        .map_err(|_| missing("TsNonNullAssertionAssignment", "assignment"))?,
                )?),
            }))
        }
        AnyJsAssignment::TsTypeAssertionAssignment(assignment) => {
            Ok(Expression::TSTypeAssertion(TSTypeAssertion {
                base: ctx.base(assignment.syntax().text_trimmed_range()),
                expression: Box::new(convert_assignment(
                    ctx,
                    assignment
                        .assignment()
                        .map_err(|_| missing("TsTypeAssertionAssignment", "assignment"))?,
                )?),
                type_annotation: react_compiler_ast::common::RawNode::null(),
            }))
        }
        AnyJsAssignment::JsBogusAssignment(assignment) => Err(unsupported(assignment.syntax())),
    }
}

pub(super) fn convert_reference_identifier(
    ctx: &ConvertCtx<'_>,
    identifier: &JsIdentifierExpression,
) -> Result<Identifier> {
    let name = identifier
        .name()
        .map_err(|_| missing("JsIdentifierExpression", "name"))?;
    let name_token = name
        .value_token()
        .map_err(|_| missing("JsReferenceIdentifier", "value_token"))?;
    Ok(Identifier {
        base: ctx.base(identifier.syntax().text_trimmed_range()),
        name: name_token.text_trimmed().to_string(),
        type_annotation: None,
        optional: None,
        decorators: None,
    })
}

pub(super) fn convert_binding_identifier(
    ctx: &ConvertCtx<'_>,
    syntax: &JsSyntaxNode,
) -> Result<Identifier> {
    // TS type-level names (`type`/`interface`) are `TsIdentifierBinding` rather
    // than `JsIdentifierBinding`; both expose a `name_token`.
    let name = if let Some(binding) = JsIdentifierBinding::cast(syntax.clone()) {
        binding
            .name_token()
            .map_err(|_| missing("JsIdentifierBinding", "name_token"))?
    } else if let Some(binding) = biome_js_syntax::TsIdentifierBinding::cast(syntax.clone()) {
        binding
            .name_token()
            .map_err(|_| missing("TsIdentifierBinding", "name_token"))?
    } else {
        return Err(unsupported(syntax));
    };
    Ok(Identifier {
        base: ctx.base(syntax.text_trimmed_range()),
        name: name.text_trimmed().to_string(),
        type_annotation: None,
        optional: None,
        decorators: None,
    })
}

pub(super) fn convert_any_binding_identifier(
    ctx: &ConvertCtx<'_>,
    binding: &AnyJsBinding,
) -> Result<Identifier> {
    convert_binding_identifier(ctx, binding.syntax())
}
