use crate::globals::global_type_name;
use crate::{
    CallArgumentType, Class, DestructureField, ExtendsType, Function, FunctionParameter,
    FunctionParameterBinding, GenericTypeParameter, ImportSymbol, Interface, Literal,
    MergedReference, NamedFunctionParameter, Object, ObjectLiteral, PatternFunctionParameter,
    RawTypeId, ReturnType, TypeData, TypeImportQualifier, TypeInstance, TypeMember, TypeMemberKind,
    TypeReference, TypeReferenceQualifier, TypeofAwaitExpression, TypeofExpression, Union,
};
use biome_formatter::rowan::RowanSource;
use biome_formatter::rowan::prelude::*;
use biome_formatter::{
    FormatContext, FormatOptions, IndentStyle, IndentWidth, LineEnding, LineWidth,
    SourceMapGeneration, TrailingNewline, TransformSourceMap,
};
use biome_formatter::{format_args, write};
use biome_resolver::ResolvedPath;
use biome_rowan::Text;
use std::fmt::Debug;
use std::ops::Deref;

pub struct FormatTypeOptions;

impl FormatOptions for FormatTypeOptions {
    fn indent_style(&self) -> IndentStyle {
        IndentStyle::Space
    }

    fn indent_width(&self) -> IndentWidth {
        IndentWidth::try_from(2).unwrap()
    }

    fn line_width(&self) -> LineWidth {
        LineWidth::default()
    }

    fn line_ending(&self) -> LineEnding {
        LineEnding::Lf
    }

    fn trailing_newline(&self) -> TrailingNewline {
        TrailingNewline::default()
    }

    fn as_print_options(&self) -> PrinterOptions {
        PrinterOptions {
            indent_width: self.indent_width(),
            print_width: self.line_width().into(),
            line_ending: self.line_ending(),
            indent_style: self.indent_style(),
            source_map_generation: SourceMapGeneration::default(),
        }
    }
}

pub struct FormatTypeContext;

impl FormatContext for FormatTypeContext {
    type Options = FormatTypeOptions;
    type Source = RowanSource;

    fn options(&self) -> &Self::Options {
        &FormatTypeOptions
    }

    fn source_map(&self) -> Option<&TransformSourceMap> {
        None
    }
}

impl std::fmt::Display for TypeData {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let formatted = biome_formatter::format!(FormatTypeContext, [&self])
            .expect("Formatting not to throw any FormatErrors");
        f.write_str(
            formatted
                .print()
                .expect("Expected a valid document")
                .as_code(),
        )
    }
}

impl Format<FormatTypeContext> for TypeData {
    fn fmt(&self, f: &mut Formatter<FormatTypeContext>) -> FormatResult<()> {
        match self {
            Self::Unknown => write!(f, [token("unknown")]),
            Self::Global => write!(f, [token("globalThis")]),
            Self::BigInt => write!(f, [token("BigInt")]),
            Self::Boolean => write!(f, [token("boolean")]),
            Self::Null => write!(f, [token("null")]),
            Self::Number => write!(f, [token("number")]),
            Self::String => write!(f, [token("string")]),
            Self::Symbol => write!(f, [token("symbol")]),
            Self::Undefined => write!(f, [token("undefined")]),
            Self::Conditional => write!(f, [token("conditional")]),
            Self::ImportNamespace(module_id) => write!(
                f,
                [text(&std::format!("namespace for {module_id:?}"), None)]
            ),
            Self::Class(class) => write!(f, [&class.as_ref()]),
            Self::Constructor(ty) => write!(f, [FmtVerbatim(ty.as_ref())]),
            Self::Function(function) => write!(f, [&function.as_ref()]),
            Self::Interface(interface) => write!(f, [&interface.as_ref()]),
            Self::Module(ty) => write!(f, [FmtVerbatim(ty.as_ref())]),
            Self::Namespace(ty) => write!(f, [FmtVerbatim(ty.as_ref())]),
            Self::Object(object) => write!(f, [object.as_ref()]),
            Self::Tuple(ty) => write!(f, [FmtVerbatim(&ty.as_ref())]),
            Self::Generic(generic) => write!(f, [&generic.as_ref()]),
            Self::Intersection(ty) => write!(f, [FmtVerbatim(&ty.as_ref())]),
            Self::Union(union) => write!(f, [&union.as_ref()]),
            Self::TypeOperator(ty) => write!(f, [FmtVerbatim(&ty.as_ref())]),
            Self::IndexedAccess(ty) => write!(f, [FmtVerbatim(ty.as_ref())]),
            Self::MappedType(ty) => write!(f, [FmtVerbatim(ty.as_ref())]),
            Self::Extends(ty) => write!(f, [ty.as_ref()]),
            Self::Literal(ty) => write!(f, [&ty.as_ref()]),
            Self::InstanceOf(ty) => write!(
                f,
                [&format_args![token("instanceof"), space(), &ty.as_ref()]]
            ),
            Self::Reference(reference) => write!(f, [reference]),
            Self::MergedReference(reference) => write!(f, [reference.as_ref()]),
            Self::TypeofExpression(expression) => write!(f, [&expression.as_ref()]),
            Self::TypeofType(reference) => {
                write!(
                    f,
                    [&format_args![token("typeof"), space(), reference.as_ref()]]
                )
            }
            Self::TypeofValue(ty) => {
                write!(f, [&format_args![token("typeof"), space(), &ty.identifier]])
            }
            Self::AnyKeyword => write!(f, [token("any")]),
            Self::NeverKeyword => write!(f, [token("never")]),
            Self::ObjectKeyword => write!(f, [token("object")]),
            Self::ThisKeyword => write!(f, [token("this")]),
            Self::UnknownKeyword => write!(f, [token("unknown")]),
            Self::VoidKeyword => write!(f, [token("void")]),
        }
    }
}

impl Format<FormatTypeContext> for ExtendsType {
    fn fmt(&self, f: &mut Formatter<FormatTypeContext>) -> FormatResult<()> {
        let infer_types = format_with(|f| {
            if self.infer_types.is_empty() {
                return Ok(());
            }
            write!(f, [space(), token("infer"), space(), token("[")])?;
            for (index, infer) in self.infer_types.iter().enumerate() {
                if index > 0 {
                    write!(f, [token(","), space()])?;
                }
                write!(f, [infer])?;
            }
            write!(f, [token("]")])
        });
        write!(
            f,
            [&format_args![
                token("("),
                &self.check_type,
                space(),
                token("extends"),
                space(),
                &self.extends_type,
                space(),
                token("?"),
                space(),
                &self.true_type,
                space(),
                token(":"),
                space(),
                &self.false_type,
                token(")"),
                infer_types,
                self.distributive
                    .then_some(format_args![space(), token("distributive")])
            ]]
        )
    }
}

impl Format<FormatTypeContext> for Object {
    fn fmt(&self, f: &mut Formatter<FormatTypeContext>) -> FormatResult<()> {
        let prototype = format_with(|f| {
            if let Some(prototype) = self.prototype.as_ref() {
                write!(f, [prototype])
            } else {
                write!(f, [token("No prototype")])
            }
        });
        // Objects with a complete member list are the common case, so the
        // marker is only printed when it carries information.
        let unknown_members = format_with(|f| {
            if self.has_unknown_members {
                write!(f, [token("unknown members"), hard_line_break()])
            } else {
                Ok(())
            }
        });
        write!(
            f,
            [&format_args![
                token("Object"),
                space(),
                token("{"),
                &group(&block_indent(&format_args![
                    unknown_members,
                    token("prototype:"),
                    space(),
                    prototype,
                    hard_line_break(),
                    token("members:"),
                    space(),
                    FmtTypeMembers(self.members.as_ref()),
                ])),
                token("}")
            ]]
        )
    }
}

impl Format<FormatTypeContext> for Function {
    fn fmt(&self, f: &mut Formatter<FormatTypeContext>) -> FormatResult<()> {
        let is_async = format_with(|f| {
            if self.is_async {
                write!(f, [&format_args![token("async")]])
            } else {
                write!(f, [&format_args![token("sync")]])
            }
        });

        let name = format_with(|f| {
            if let Some(name) = &self.name {
                write!(f, [text(&std::format!("\"{name}\""), None)])
            } else {
                Ok(())
            }
        });

        write!(
            f,
            [&format_args![
                is_async,
                space(),
                token("Function"),
                space(),
                name,
                space(),
                token("{"),
                &group(&soft_block_indent(&format_args![
                    token("accepts:"),
                    space(),
                    token("{"),
                    &group(&block_indent(&format_args![
                        token("params:"),
                        space(),
                        FmtFunctionParameters(&self.parameters),
                        hard_line_break(),
                        token("type_args:"),
                        space(),
                        FmtTypeReferences(&self.type_parameters),
                    ])),
                    token("}"),
                    hard_line_break(),
                    token("returns:"),
                    space(),
                    &self.return_type,
                    space(),
                ])),
                token("}"),
            ]]
        )
    }
}

impl Format<FormatTypeContext> for ReturnType {
    fn fmt(&self, f: &mut Formatter<FormatTypeContext>) -> FormatResult<()> {
        match self {
            Self::Type(ty) => {
                write!(f, [&ty])
            }
            Self::Predicate(ty) => write!(f, [FmtVerbatim(&ty)]),
            Self::Asserts(ty) => write!(f, [FmtVerbatim(&ty)]),
            Self::InferredPredicate(ty) => write!(f, [FmtVerbatim(&ty)]),
        }
    }
}

impl Format<FormatTypeContext> for FunctionParameter {
    fn fmt(&self, f: &mut Formatter<FormatTypeContext>) -> FormatResult<()> {
        match self {
            Self::Named(named) => write!(f, [named]),
            Self::Pattern(pattern) => write!(f, [pattern]),
        }
    }
}

impl Format<FormatTypeContext> for NamedFunctionParameter {
    fn fmt(&self, f: &mut Formatter<FormatTypeContext>) -> FormatResult<()> {
        let optional = format_with(|f| {
            if self.is_optional {
                write!(f, [&format_args![token("optional")]])
            } else {
                write!(f, [&format_args![token("required")]])
            }
        });
        write!(
            f,
            [&group(&block_indent(&format_args![
                optional,
                space(),
                self.name,
                token(":"),
                space(),
                &self.ty,
            ]))]
        )
    }
}

impl Format<FormatTypeContext> for PatternFunctionParameter {
    fn fmt(&self, f: &mut Formatter<FormatTypeContext>) -> FormatResult<()> {
        let bindings = format_with(|f| {
            if !self.bindings.is_empty() {
                write!(
                    f,
                    [&format_args![
                        space(),
                        token("(bindings:"),
                        space(),
                        FmtFunctionParameterBindings(&self.bindings),
                        token(")")
                    ]]
                )
            } else {
                Ok(())
            }
        });
        if self.is_rest {
            write!(
                f,
                [&group(&format_args![
                    token("..."),
                    bindings,
                    token(":"),
                    space(),
                    &self.ty,
                ])]
            )
        } else {
            let optional = format_with(|f| {
                if self.is_optional {
                    write!(f, [&format_args![token("optional")]])
                } else {
                    write!(f, [&format_args![token("required")]])
                }
            });
            write!(
                f,
                [&group(&block_indent(&format_args![
                    optional,
                    space(),
                    bindings,
                    token(":"),
                    space(),
                    &self.ty
                ]))]
            )
        }
    }
}

impl Format<FormatTypeContext> for TypeMember {
    fn fmt(&self, f: &mut Formatter<FormatTypeContext>) -> FormatResult<()> {
        write!(
            f,
            [&format_args![
                &self.kind,
                token(":"),
                space(),
                &group(&soft_block_indent(&self.ty)),
            ]]
        )
    }
}

impl Format<FormatTypeContext> for TypeMemberKind {
    fn fmt(&self, formatter: &mut Formatter<FormatTypeContext>) -> FormatResult<()> {
        if matches!(
            self,
            Self::ReadonlyNamed(_) | Self::ReadonlyNamedOptional(_)
        ) {
            write!(formatter, [token("readonly"), space()])?;
        }
        match self {
            Self::CallSignature | Self::ConstAssertedCallSignature => {
                write!(formatter, [token("()")])
            }
            Self::Constructor | Self::ConstAssertedConstructor => {
                write!(formatter, [token("constructor")])
            }
            Self::Getter(name) | Self::ConstAssertedGetter(name) => {
                let quoted = std::format!("get \"{name}\"");
                write!(formatter, [text(&quoted, None)])
            }
            Self::IndexSignature(index_signature_type)
            | Self::ConstAssertedIndexSignature(index_signature_type) => {
                write!(formatter, [token("["), index_signature_type, token("]")])
            }
            Self::ComputedStatic(key_type) | Self::ConstAssertedComputedStatic(key_type) => {
                write!(
                    formatter,
                    [
                        token("static computed"),
                        space(),
                        token("["),
                        key_type,
                        token("]")
                    ]
                )
            }
            Self::ComputedValue(key_type) | Self::ConstAssertedComputedValue(key_type) => {
                write!(
                    formatter,
                    [token("computed"), space(), token("["), key_type, token("]")]
                )
            }
            Self::Named(name) | Self::ConstAssertedNamed(name) | Self::ReadonlyNamed(name) => {
                let quoted = std::format!("\"{name}\"");
                write!(formatter, [text(&quoted, None)])
            }
            Self::NamedOptional(name)
            | Self::ConstAssertedNamedOptional(name)
            | Self::ReadonlyNamedOptional(name) => {
                let quoted = std::format!("\"{name}\"?");
                write!(formatter, [text(&quoted, None)])
            }
            Self::NamedStatic(name) | Self::ConstAssertedNamedStatic(name) => {
                let quoted = std::format!("static \"{name}\"");
                write!(formatter, [text(&quoted, None)])
            }
        }
    }
}

impl Format<FormatTypeContext> for TypeofAwaitExpression {
    fn fmt(
        &self,
        f: &mut biome_formatter::formatter::Formatter<FormatTypeContext>,
    ) -> FormatResult<()> {
        write!(
            f,
            [&format_args![group(&soft_block_indent(&self.argument))]]
        )
    }
}

impl Format<FormatTypeContext> for TypeofExpression {
    fn fmt(
        &self,
        f: &mut biome_formatter::formatter::Formatter<FormatTypeContext>,
    ) -> FormatResult<()> {
        match self {
            Self::Addition(addition) => {
                write!(
                    f,
                    [&group(&format_args![
                        &addition.left,
                        soft_line_break_or_space(),
                        token("+"),
                        soft_line_break_or_space(),
                        &addition.right,
                    ])]
                )
            }
            Self::Await(await_expression) => {
                write!(
                    f,
                    [&format_args![
                        token("Await"),
                        token("("),
                        group(&soft_block_indent(await_expression)),
                        token(")")
                    ]]
                )
            }
            Self::BitwiseNot(expr) => {
                write!(f, [&format_args![token("~"), &expr.argument]])
            }
            Self::Call(call) => {
                write!(
                    f,
                    [&format_args![
                        token("Call"),
                        space(),
                        call.callee,
                        token("("),
                        group(&soft_block_indent(&FmtCallArgumentType(&call.arguments))),
                        token(")")
                    ]]
                )
            }
            Self::CallArgument(argument) => {
                write!(f, [token("CallArgument"), space()])?;
                if argument.is_constructor {
                    write!(f, [token("new"), space()])?;
                }
                write!(
                    f,
                    [&format_args![
                        argument.callee,
                        token("("),
                        group(&soft_block_indent(&FmtCallArgumentType(
                            &argument.arguments
                        ))),
                        token(")"),
                        token("["),
                        text(&argument.index.to_string(), None),
                        token("]"),
                    ]]
                )
            }
            Self::Conditional(conditional) => {
                write!(
                    f,
                    [&group(&format_args![
                        &conditional.test,
                        soft_line_break_or_space(),
                        token("?"),
                        soft_line_break_or_space(),
                        &conditional.consequent,
                        soft_line_break_or_space(),
                        token(":"),
                        soft_line_break_or_space(),
                        &conditional.alternate
                    ])]
                )
            }
            Self::DefaultedParameter(parameter) => {
                write!(
                    f,
                    [&format_args![
                        token("DefaultedParameter"),
                        token("("),
                        group(&soft_block_indent(&format_args![
                            &parameter.ty,
                            token(","),
                            soft_line_break_or_space(),
                            &parameter.default
                        ])),
                        token(")")
                    ]]
                )
            }
            Self::Destructure(destructure) => match &destructure.destructure_field {
                DestructureField::Index { index, .. } => {
                    write!(
                        f,
                        [&format_args![
                            destructure.ty,
                            token("["),
                            text(&index.to_string(), None),
                            token("]")
                        ]]
                    )
                }
                DestructureField::Name { name, .. } => {
                    write!(f, [&format_args![destructure.ty, token("."), name]])
                }
                DestructureField::RestExcept(names) => {
                    write!(
                        f,
                        [&format_args![
                            token("{"),
                            FmtNames(names),
                            token("..."),
                            destructure.ty,
                            token("}")
                        ]]
                    )
                }
                DestructureField::RestFrom(index) => {
                    write!(
                        f,
                        [&format_args![
                            token("["),
                            text(&std::format!("({index} others)"), None),
                            token("..."),
                            destructure.ty,
                            token("]")
                        ]]
                    )
                }
            },
            Self::ComputedMember(expr) => write!(
                f,
                [
                    &expr.object,
                    token(if expr.is_optional_chain { "?.[" } else { "[" }),
                    &expr.member,
                    token("]"),
                ]
            ),
            Self::Index(expr) => {
                write!(
                    f,
                    [&format_args![
                        &expr.object,
                        text(&std::format!("[{}]", expr.index), None),
                    ]]
                )
            }
            Self::OptionalChainIndex(expr) => {
                write!(
                    f,
                    [&format_args![
                        &expr.object,
                        text(&std::format!("?.[{}]", expr.index), None),
                    ]]
                )
            }
            Self::ImplicitReturn(_) => write!(f, [&format_args![token("implicit_return")]]),
            Self::InferredPredicate(_) => {
                write!(f, [&format_args![token("inferred_predicate")]])
            }
            Self::IterableValueOf(expr) => {
                write!(
                    f,
                    [&format_args![&group(&format_args![
                        token("iterable_value_of"),
                        soft_line_break_or_space(),
                        &expr.ty
                    ])]]
                )
            }
            Self::LogicalAnd(expr) => {
                write!(
                    f,
                    [&format_args![&group(&format_args![
                        &expr.left,
                        soft_line_break_or_space(),
                        token("&&"),
                        soft_line_break_or_space(),
                        &expr.right
                    ])]]
                )
            }
            Self::LogicalOr(expr) => {
                write!(
                    f,
                    [&format_args![&group(&format_args![
                        &expr.left,
                        soft_line_break_or_space(),
                        token("||"),
                        soft_line_break_or_space(),
                        &expr.right
                    ])]]
                )
            }
            Self::New(expr) => {
                write!(f, [&format_args![token("new"), space(), &expr.callee]])
            }
            Self::Parameter(parameter) => {
                write!(
                    f,
                    [&format_args![
                        token("Parameter"),
                        space(),
                        parameter.function,
                        token("["),
                        text(&parameter.index.to_string(), None),
                        token("]"),
                    ]]
                )
            }
            Self::NullishCoalescing(expr) => {
                write!(
                    f,
                    [&format_args![&group(&format_args![
                        &expr.left,
                        soft_line_break_or_space(),
                        token("??"),
                        soft_line_break_or_space(),
                        &expr.right
                    ])]]
                )
            }
            Self::StaticMember(expr) => {
                write!(f, [&format_args![&expr.object, token("."), &expr.member]])
            }
            Self::OptionalChainStaticMember(expr) => {
                write!(f, [&format_args![&expr.object, token("?."), &expr.member]])
            }
            Self::Super(_) => write!(f, [&format_args![token("super")]]),
            Self::This(_) => write!(f, [&format_args![token("this")]]),
            Self::Typeof(expr) => {
                write!(f, [&format_args![token("typeof"), space(), &expr.argument]])
            }
            Self::UnaryMinus(expr) => {
                write!(f, [&format_args![token("-"), &expr.argument]])
            }
            Self::WidenedLiteral(expr) => write!(
                f,
                [&format_args![
                    token(if expr.is_return_type {
                        "widened return"
                    } else {
                        "widened"
                    }),
                    space(),
                    &expr.value
                ]]
            ),
        }
    }
}

impl Format<FormatTypeContext> for GenericTypeParameter {
    fn fmt(&self, f: &mut Formatter<FormatTypeContext>) -> FormatResult<()> {
        if self.is_const {
            write!(f, [token("const"), space()])?;
        }
        let constraint = format_with(|f| {
            if self.constraint.is_known() {
                write!(f, [space(), token("extends"), space(), &self.constraint])
            } else {
                Ok(())
            }
        });

        let default = format_with(|f| {
            if self.default.is_known() {
                write!(f, [space(), token("="), space(), &self.constraint])
            } else {
                Ok(())
            }
        });

        write!(
            f,
            [&format_args![text(&self.name, None), constraint, default]]
        )
    }
}

impl Format<FormatTypeContext> for TypeReference {
    fn fmt(&self, f: &mut Formatter<FormatTypeContext>) -> FormatResult<()> {
        match self {
            Self::Qualifier(qualifier) => {
                write!(
                    f,
                    [&format_args![
                        token("unresolved reference"),
                        space(),
                        qualifier.as_ref()
                    ]]
                )
            }
            Self::Resolved(resolved) => match resolved {
                RawTypeId::Global(id) => {
                    if let Some(name) = global_type_name(id.as_type_id()) {
                        write!(f, [token(name)])
                    } else {
                        write!(
                            f,
                            [&format_args![
                                token("Global"),
                                space(),
                                text(&std::format!("{id:?}"), None),
                            ]]
                        )
                    }
                }
                RawTypeId::Local(id) => {
                    write!(
                        f,
                        [&format_args![
                            token("Local"),
                            space(),
                            text(&std::format!("{id:?}"), None),
                        ]]
                    )
                }
            },
            Self::Import(import) => write!(f, [import.as_ref()]),
        }
    }
}

impl Format<FormatTypeContext> for TypeReferenceQualifier {
    fn fmt(&self, f: &mut Formatter<FormatTypeContext>) -> FormatResult<()> {
        let type_args = format_with(|f| {
            if self.type_parameters.is_empty() {
                Ok(())
            } else {
                write!(f, [token("<")])?;
                for (index, param) in self.type_parameters.iter().enumerate() {
                    write!(f, [param])?;
                    if index != self.type_parameters.len() - 1 {
                        write!(f, [token(","), space()])?;
                    }
                }
                write!(f, [token(">")])
            }
        });

        let scope_id = format_with(|f| {
            write!(
                f,
                [&format_args![
                    space(),
                    text(&std::format!("(scope ID: {})", self.scope_id.index()), None)
                ]]
            )
        });

        write!(f, [token("\"")])?;
        for (index, part) in self.path.iter().enumerate() {
            write!(f, [text(part, None)])?;
            if index != self.path.len() - 1 {
                write!(f, [token(".")])?;
            }
        }
        write!(f, [token("\""), type_args, scope_id])?;
        Ok(())
    }
}

impl Format<FormatTypeContext> for TypeImportQualifier {
    fn fmt(&self, f: &mut Formatter<FormatTypeContext>) -> FormatResult<()> {
        write!(
            f,
            [
                self.symbol,
                space(),
                token("from"),
                space(),
                self.specifier.as_ref()
            ]
        )
    }
}

impl Format<FormatTypeContext> for MergedReference {
    fn fmt(&self, f: &mut Formatter<FormatTypeContext>) -> FormatResult<()> {
        write!(
            f,
            [&format_args![
                token("("),
                token("type:"),
                space(),
                &self.ty,
                token(","),
                space(),
                token("value:"),
                space(),
                &self.value_ty,
                token(","),
                space(),
                token("namespace:"),
                space(),
                &self.namespace_ty,
                token(")")
            ]]
        )
    }
}

impl Format<FormatTypeContext> for Class {
    fn fmt(&self, f: &mut Formatter<FormatTypeContext>) -> FormatResult<()> {
        let name = format_with(|f| {
            if let Some(name) = &self.name {
                write!(f, [text(&std::format!("\"{name}\""), None)])
            } else {
                Ok(())
            }
        });
        let extends = format_with(|f| {
            if let Some(extends) = &self.extends {
                write!(f, [extends])
            } else {
                write!(f, [token("none")])
            }
        });
        // Printed only for a class that interfaces merge into.
        let interface_bases = format_with(|f| {
            if self.interface_bases.is_empty() {
                Ok(())
            } else {
                write!(
                    f,
                    [
                        token("interface_bases:"),
                        space(),
                        FmtTypeReferences(self.interface_bases.as_ref()),
                        hard_line_break()
                    ]
                )
            }
        });

        write!(
            f,
            [&format_args![
                token("class"),
                space(),
                name,
                space(),
                token("{"),
                &group(&block_indent(&format_args![
                    token("extends:"),
                    space(),
                    extends,
                    hard_line_break(),
                    token("implements:"),
                    space(),
                    FmtTypeReferences(self.implements.as_ref()),
                    hard_line_break(),
                    interface_bases,
                    token("type_args:"),
                    space(),
                    FmtTypeReferences(&self.type_parameters),
                ])),
                token("}")
            ]]
        )
    }
}

impl Format<FormatTypeContext> for Interface {
    fn fmt(&self, f: &mut Formatter<FormatTypeContext>) -> FormatResult<()> {
        write!(
            f,
            [&format_args![
                token("interface"),
                space(),
                text(&std::format!("\"{}\"", self.name), None),
                space(),
                token("{"),
                &group(&block_indent(&format_args![
                    token("extends:"),
                    space(),
                    FmtTypeReferences(self.extends.as_ref()),
                    hard_line_break(),
                    token("type_args:"),
                    space(),
                    FmtTypeReferences(&self.type_parameters),
                    hard_line_break(),
                    token("members:"),
                    space(),
                    FmtTypeMembers(self.members.as_ref()),
                ])),
                token("}")
            ]]
        )
    }
}

impl Format<FormatTypeContext> for Literal {
    fn fmt(&self, f: &mut Formatter<FormatTypeContext>) -> FormatResult<()> {
        match self {
            Self::BigInt(bigint_text) => {
                write!(f, [token("bigint:"), space(), text(bigint_text, None)])
            }
            Self::Boolean(lit) => write!(
                f,
                [
                    token("bool:"),
                    space(),
                    text(lit.as_bool().to_string().as_str(), None)
                ]
            ),
            Self::Number(lit) => {
                write!(f, [token("number:"), space(), text(lit.as_str(), None)])
            }
            Self::Object(obj) => write!(f, [&obj]),
            Self::RegExp(regex) => write!(
                f,
                [
                    token("regex:"),
                    space(),
                    token("/"),
                    text(&regex.pattern, None),
                    token("/"),
                    text(&regex.flags, None)
                ]
            ),
            Self::String(lit) => write!(f, [token("string:"), space(), text(lit.as_str(), None)]),
            Self::Template(tmpl) => write!(f, [token("string:"), space(), text(tmpl, None)]),
        }
    }
}

impl Format<FormatTypeContext> for ObjectLiteral {
    fn fmt(&self, f: &mut Formatter<FormatTypeContext>) -> FormatResult<()> {
        write!(
            f,
            [&format_args![
                token("ObjectLiteral"),
                space(),
                token("{"),
                &group(&soft_block_indent(&format_args![
                    token("members:"),
                    space(),
                    FmtTypeMembers(self.0.as_ref())
                ])),
                token("}")
            ]]
        )
    }
}

impl Format<FormatTypeContext> for TypeInstance {
    fn fmt(&self, f: &mut Formatter<FormatTypeContext>) -> FormatResult<()> {
        let type_args = format_with(|f| {
            if self.type_parameters.is_empty() {
                Ok(())
            } else {
                write!(f, [token("<")])?;
                for (index, param) in self.type_parameters.iter().enumerate() {
                    write!(f, [param])?;
                    if index != self.type_parameters.len() - 1 {
                        write!(f, [token(","), space()])?;
                    }
                }
                write!(f, [token(">")])
            }
        });

        write!(f, [&format_args![self.ty, type_args]])
    }
}

impl Format<FormatTypeContext> for Union {
    fn fmt(&self, f: &mut Formatter<FormatTypeContext>) -> FormatResult<()> {
        let references = format_with(|f| {
            for (index, reference) in self.0.iter().enumerate() {
                write!(f, [&format_args![reference]])?;
                if index != self.0.len() - 1 {
                    write!(f, [space(), token("|"), space()])?;
                }
            }
            Ok(())
        });

        write!(f, [&format_args![references]])
    }
}

impl Format<FormatTypeContext> for ResolvedPath {
    fn fmt(
        &self,
        f: &mut biome_formatter::formatter::Formatter<FormatTypeContext>,
    ) -> FormatResult<()> {
        let value = self.deref();
        if let Ok(value) = value {
            let quoted = std::format!("\"{}\"", value.as_str().replace('\\', "/"));
            write!(f, [text(&quoted, None)])?;
        }

        Ok(())
    }
}

impl Format<FormatTypeContext> for ImportSymbol {
    fn fmt(
        &self,
        f: &mut biome_formatter::formatter::Formatter<FormatTypeContext>,
    ) -> FormatResult<()> {
        let import = format_with(|f| match self {
            Self::Default => write!(f, [token("Default")]),
            Self::Named(name) => {
                write!(f, [text(name, None)])
            }
            Self::All => write!(f, [token("All")]),
        });
        write!(
            f,
            [&format_args![token("Import Symbol:"), space(), &import]]
        )
    }
}

// #region Format utilities

struct FmtFunctionParameters<'a>(&'a [FunctionParameter]);
impl Format<FormatTypeContext> for FmtFunctionParameters<'_> {
    fn fmt(&self, f: &mut Formatter<FormatTypeContext>) -> FormatResult<()> {
        if self.0.is_empty() {
            return write!(f, [token("[]")]);
        }

        let function_parameters = format_with(|f| {
            let separator = format_with(|f| write!(f, [&format_args![soft_line_break_or_space()]]));
            let mut joiner = f.join_with(separator);
            for part in self.0 {
                joiner.entry(&format_args![part]);
            }
            joiner.finish()
        });
        write!(
            f,
            [&format_args![token("["), &function_parameters, token("]")]]
        )
    }
}

struct FmtFunctionParameterBindings<'a>(&'a [FunctionParameterBinding]);
impl Format<FormatTypeContext> for FmtFunctionParameterBindings<'_> {
    fn fmt(&self, f: &mut Formatter<FormatTypeContext>) -> FormatResult<()> {
        if self.0.is_empty() {
            return Ok(());
        }

        let function_parameters = format_with(|f| {
            let separator =
                format_with(|f| write!(f, [&format_args![token(","), soft_line_break_or_space()]]));
            let mut joiner = f.join_with(separator);
            for part in self.0 {
                joiner.entry(&format_args![&part.name, token(":"), space(), &part.ty]);
            }
            joiner.finish()
        });
        write!(f, [&function_parameters])
    }
}

struct FmtTypeMembers<'a>(&'a [TypeMember]);

impl Format<FormatTypeContext> for FmtTypeMembers<'_> {
    fn fmt(&self, f: &mut Formatter<FormatTypeContext>) -> FormatResult<()> {
        write!(f, [token("[")])?;

        let types = format_with(|f| {
            let separator =
                format_with(|f| write!(f, [&format_args![token(","), soft_line_break_or_space()]]));
            let mut joiner = f.join_with(separator);
            for part in self.0 {
                joiner.entry(&format_args![part]);
            }
            joiner.finish()
        });
        write!(
            f,
            [&format_args![group(&soft_block_indent(&types)), token("]")]]
        )
    }
}

struct FmtTypeReferences<'a>(&'a [TypeReference]);

impl Format<FormatTypeContext> for FmtTypeReferences<'_> {
    fn fmt(&self, f: &mut Formatter<FormatTypeContext>) -> FormatResult<()> {
        write!(f, [token("[")])?;

        let references = format_with(|f| {
            let separator =
                format_with(|f| write!(f, [&format_args![token(","), soft_line_break_or_space()]]));
            let mut joiner = f.join_with(separator);
            for part in self.0 {
                joiner.entry(&format_args![part]);
            }
            joiner.finish()
        });
        write!(
            f,
            [&format_args![
                group(&soft_block_indent(&references)),
                token("]")
            ]]
        )
    }
}

impl Format<FormatTypeContext> for Text {
    fn fmt(&self, f: &mut Formatter<FormatTypeContext>) -> FormatResult<()> {
        write!(f, [&format_args![text(self, None)]])
    }
}

struct FmtCallArgumentType<'a>(&'a [CallArgumentType]);

impl Format<FormatTypeContext> for FmtCallArgumentType<'_> {
    fn fmt(
        &self,
        f: &mut biome_formatter::formatter::Formatter<FormatTypeContext>,
    ) -> FormatResult<()> {
        if self.0.is_empty() {
            return write!(f, [token("No parameters")]);
        }

        let type_parameters = format_with(|f| {
            let mut joiner = f.join_with(soft_line_break());
            for part in self.0 {
                match part {
                    CallArgumentType::Argument(ty) => joiner.entry(&format_args![ty]),
                    CallArgumentType::Spread(ty) => joiner.entry(&format_args![token("..."), ty]),
                };
            }
            joiner.finish()
        });
        write!(f, [&format_args![&type_parameters]])
    }
}

struct FmtNames<'a>(&'a [Text]);

impl Format<FormatTypeContext> for FmtNames<'_> {
    fn fmt(
        &self,
        f: &mut biome_formatter::formatter::Formatter<FormatTypeContext>,
    ) -> FormatResult<()> {
        if self.0.is_empty() {
            return Ok(());
        }

        let types = format_with(|f| {
            let mut joiner = f.join_with(soft_line_break());
            for part in self.0 {
                joiner.entry(&format_args![part]);
            }
            joiner.finish()
        });
        write!(f, [&format_args![&types]])
    }
}

struct FmtVerbatim<'a, T>(&'a T);

impl<T> Format<FormatTypeContext> for FmtVerbatim<'_, T>
where
    T: Debug,
{
    fn fmt(&self, f: &mut Formatter<FormatTypeContext>) -> FormatResult<()> {
        let verbatim_text = std::format!("{:#?}", self.0);
        write!(f, [&format_args![text(&verbatim_text, None),]])
    }
}

// #endregion
