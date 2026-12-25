use std::ops::{BitOr, Sub};

use crate::parser::{RecoveryError, RecoveryResult};
use crate::prelude::*;
use crate::state::{EnterType, SignatureFlags};
use crate::syntax::binding::is_nth_at_identifier_binding;
use crate::syntax::expr::{
    ExpressionContext, is_at_binary_operator, is_at_expression, is_at_identifier,
    is_nth_at_identifier, is_nth_at_identifier_or_keyword, parse_big_int_literal_expression,
    parse_identifier, parse_literal_expression, parse_name, parse_number_literal_expression,
    parse_reference_identifier, parse_template_elements,
};
use crate::syntax::function::{
    ParameterContext, parse_formal_parameter, parse_parameter_list, skip_parameter_start,
};
use crate::syntax::js_parse_error::{
    decorators_not_allowed, expected_identifier, expected_object_member_name, expected_parameter,
    expected_parameters, expected_property_or_signature, modifier_already_seen,
    modifier_must_precede_modifier,
};
use crate::syntax::metavariable::parse_metavariable;
use crate::syntax::module::ImportAssertionList;
use crate::syntax::object::{
    is_at_object_member_name, is_nth_at_type_member_name, parse_object_member_name,
};
use crate::syntax::stmt::optional_semi;
use crate::syntax::typescript::try_parse;
use crate::syntax::typescript::ts_parse_error::{
    expected_ts_type, expected_ts_type_parameter, infer_not_allowed,
    ts_const_modifier_cannot_appear_on_a_type_parameter,
    ts_in_out_modifier_cannot_appear_on_a_type_parameter,
};
use biome_parser::parse_lists::{ParseNodeList, ParseSeparatedList};
use enumflags2::{BitFlags, bitflags, make_bitflags};
use smallvec::SmallVec;

use crate::JsSyntaxFeature::TypeScript;
use crate::lexer::JsLexContext;
use crate::span::Span;
use crate::syntax::class::parse_decorators;
use crate::{Absent, JsParser, ParseRecoveryTokenSet, ParsedSyntax, Present};
use biome_js_syntax::JsSyntaxKind::TS_TYPE_ANNOTATION;
use biome_js_syntax::T;
use biome_js_syntax::{JsSyntaxKind::*, *};

use super::ts_parse_error::expected_ts_import_type_with_arguments;
use super::{MemberParent, expect_ts_index_signature_member, is_at_ts_index_signature_member};

#[derive(Debug, Copy, Clone, Eq, PartialEq)]
#[bitflags]
#[repr(u8)]
enum ContextFlag {
    DisallowConditionalTypes = 1 << 0,
    AllowInOutModifier = 1 << 1,
    AllowConstModifier = 1 << 2,
    InConditionalExtends = 1 << 3,
    TypeOrInterfaceDeclaration = 1 << 4,
}

/// Context tracking state that applies to the parsing of all types
#[derive(Debug, Default, Copy, Clone)]
pub(crate) struct TypeContext(BitFlags<ContextFlag>);

impl TypeContext {
    /// Whether conditional types `extends string ? string : number` are allowed in the current context.
    ///
    /// By default, conditional types are allowed.
    pub const DISALLOW_CONDITIONAL_TYPES: Self =
        Self(make_bitflags!(ContextFlag::{DisallowConditionalTypes}));

    /// Whether 'in' and 'out' modifiers are allowed in the current context.
    ///
    /// By default, 'in' and 'out' modifiers are not allowed.
    pub const ALLOW_IN_OUT_MODIFIER: Self = Self(make_bitflags!(ContextFlag::{AllowInOutModifier}));

    /// Whether 'const' modifier is allowed in the current context.
    ///
    /// By default, 'const' modifier is not allowed.
    pub const ALLOW_CONST_MODIFIER: Self = Self(make_bitflags!(ContextFlag::{AllowConstModifier}));

    /// Whether the parser is inside a conditional extends
    pub const IN_CONDITIONAL_EXTENDS: Self =
        Self(make_bitflags!(ContextFlag::{InConditionalExtends}));

    /// Whether the current context is within a type or interface declaration
    pub const TYPE_OR_INTERFACE_DECLARATION: Self =
        Self(make_bitflags!(ContextFlag::{TypeOrInterfaceDeclaration}));

    pub fn contains(&self, other: impl Into<Self>) -> bool {
        self.0.contains(other.into().0)
    }

    pub(crate) fn and_allow_conditional_types(self, allow: bool) -> Self {
        self.and(Self::DISALLOW_CONDITIONAL_TYPES, !allow)
    }

    pub(crate) fn and_allow_in_out_modifier(self, allow: bool) -> Self {
        self.and(Self::ALLOW_IN_OUT_MODIFIER, allow)
    }

    pub(crate) fn and_allow_const_modifier(self, allow: bool) -> Self {
        self.and(Self::ALLOW_CONST_MODIFIER, allow)
    }

    pub(crate) fn and_in_conditional_extends(self, allow: bool) -> Self {
        self.and(Self::IN_CONDITIONAL_EXTENDS, allow)
    }

    pub(crate) fn and_type_or_interface_declaration(self, allow: bool) -> Self {
        self.and(Self::TYPE_OR_INTERFACE_DECLARATION, allow)
    }

    pub(crate) fn is_conditional_type_allowed(&self) -> bool {
        !self.contains(Self::DISALLOW_CONDITIONAL_TYPES)
    }

    pub(crate) fn is_in_out_modifier_allowed(&self) -> bool {
        self.contains(Self::ALLOW_IN_OUT_MODIFIER)
    }

    pub(crate) fn is_const_modifier_allowed(&self) -> bool {
        self.contains(Self::ALLOW_CONST_MODIFIER)
    }

    pub(crate) fn in_conditional_extends(&self) -> bool {
        self.contains(Self::IN_CONDITIONAL_EXTENDS)
    }

    pub(crate) fn is_in_type_or_interface_declaration(&self) -> bool {
        self.contains(Self::TYPE_OR_INTERFACE_DECLARATION)
    }

    /// Adds the `flag` if `set` is `true`, otherwise removes the `flag`
    fn and(self, flag: Self, set: bool) -> Self {
        if set { self | flag } else { self - flag }
    }
}

impl BitOr for TypeContext {
    type Output = Self;

    fn bitor(self, rhs: Self) -> Self::Output {
        Self(self.0 | rhs.0)
    }
}

impl Sub for TypeContext {
    type Output = Self;

    fn sub(self, rhs: Self) -> Self::Output {
        Self(self.0 & !rhs.0)
    }
}

pub(crate) fn is_reserved_type_name(name: &str) -> bool {
    matches!(
        name,
        "string"
            | "null"
            | "number"
            | "object"
            | "any"
            | "unknown"
            | "boolean"
            | "bigint"
            | "symbol"
            | "void"
            | "never"
            | "undefined"
    )
}

pub(crate) fn is_reserved_module_name(name: &str) -> bool {
    name.len() == 4 && matches!(name, "void" | "null")
}

pub(crate) fn parse_ts_type_annotation(p: &mut JsParser, context: TypeContext) -> ParsedSyntax {
    if !p.at(T![:]) {
        return Absent;
    }

    let m = p.start();
    p.bump(T![:]);
    parse_ts_type(p, context).or_add_diagnostic(p, expected_ts_type);
    Present(m.complete(p, TS_TYPE_ANNOTATION))
}

pub(crate) fn parse_ts_return_type_annotation(
    p: &mut JsParser,
    context: TypeContext,
) -> ParsedSyntax {
    if !p.at(T![:]) {
        return Absent;
    }

    let m = p.start();
    p.bump(T![:]);
    parse_ts_return_type(p, context).or_add_diagnostic(p, expected_ts_type);
    Present(m.complete(p, TS_RETURN_TYPE_ANNOTATION))
}

fn parse_ts_call_signature(p: &mut JsParser, context: TypeContext) {
    parse_ts_type_parameters(p, context).ok();
    parse_parameter_list(
        p,
        ParameterContext::Declaration,
        context,
        SignatureFlags::empty(),
    )
    .or_add_diagnostic(p, expected_parameters);
    parse_ts_return_type_annotation(p, context).ok();
}

fn parse_ts_type_parameter_name(p: &mut JsParser) -> ParsedSyntax {
    parse_identifier(p, TS_TYPE_PARAMETER_NAME)
}

pub(crate) fn parse_ts_type_parameters(p: &mut JsParser, context: TypeContext) -> ParsedSyntax {
    if !is_nth_at_ts_type_parameters(p, 0) {
        return Absent;
    }

    let m = p.start();
    p.bump(T![<]);

    if p.at(T![>]) && !context.is_in_type_or_interface_declaration() {
        p.error(expected_ts_type_parameter(p, p.cur_range()));
    }

    TsTypeParameterList(context).parse_list(p);
    p.expect(T![>]);

    Present(m.complete(p, TS_TYPE_PARAMETERS))
}

pub(crate) fn parse_generic_type_parameters(p: &mut JsParser) -> CompletedMarker {
    let list =
        TsTypeParameterList(TypeContext::default().and_allow_const_modifier(true)).parse_list(p);

    if p.at(EOF) {
        return list;
    }

    p.expect(T![,]);
    let bogus = list.precede(p);
    while !p.at(EOF) {
        p.bump_any();
    }
    bogus.complete(p, JS_BOGUS)
}

struct TsTypeParameterList(TypeContext);

impl ParseSeparatedList for TsTypeParameterList {
    type Kind = JsSyntaxKind;
    type Parser<'source> = JsParser<'source>;

    const LIST_KIND: Self::Kind = TS_TYPE_PARAMETER_LIST;

    fn parse_element(&mut self, p: &mut JsParser) -> ParsedSyntax {
        parse_ts_type_parameter(p, self.0)
    }

    fn is_at_list_end(&self, p: &mut JsParser) -> bool {
        // Framework generic attributes have no closing `>`, so their lists end
        // at the end of the file, even after a trailing comma.
        if p.source_type().is_generics_list() && p.at(EOF) {
            return true;
        }

        p.at(T![>])
    }

    fn recover(&mut self, p: &mut JsParser, parsed_element: ParsedSyntax) -> RecoveryResult {
        parsed_element.or_recover_with_token_set(
            p,
            &ParseRecoveryTokenSet::new(
                TS_BOGUS_TYPE,
                token_set![T![>], T![,], T![ident], T![yield], T![await]],
            )
            .enable_recovery_on_line_break(),
            expected_ts_type_parameter,
        )
    }

    fn separating_element_kind(&mut self) -> JsSyntaxKind {
        T![,]
    }

    fn allow_trailing_separating_element(&self) -> bool {
        true
    }
}

fn parse_ts_type_parameter(p: &mut JsParser, context: TypeContext) -> ParsedSyntax {
    let m = p.start();
    parse_ts_type_parameter_modifiers(p, context).ok();

    let name = parse_ts_type_parameter_name(p);
    parse_ts_type_constraint_clause(p, context).ok();
    parse_ts_default_type_clause(p).ok();

    if name.is_absent() {
        m.abandon(p);
        Absent
    } else {
        Present(m.complete(p, TS_TYPE_PARAMETER))
    }
}

#[derive(Eq, PartialEq, Clone, Copy, Debug)]
enum TypeParameterModifierKind {
    In,
    Out,
    Const,
}

/// Stores the range of a parsed modifier with its kind
#[derive(Eq, PartialEq, Clone, Copy, Debug)]
struct TypeParameterModifier {
    kind: TypeParameterModifierKind,
    range: TextRange,
}

impl TypeParameterModifier {
    const fn as_syntax_kind(&self) -> JsSyntaxKind {
        match self.kind {
            TypeParameterModifierKind::In => TS_IN_MODIFIER,
            TypeParameterModifierKind::Out => TS_OUT_MODIFIER,
            TypeParameterModifierKind::Const => TS_CONST_MODIFIER,
        }
    }
}

#[derive(Debug, Default)]
struct ClassMemberModifierList(SmallVec<[TypeParameterModifier; 3]>);

impl ClassMemberModifierList {
    fn add_modifier(&mut self, modifier: TypeParameterModifier) {
        self.0.push(modifier);
    }

    fn find(&self, modifier_kind: &TypeParameterModifierKind) -> Option<&TypeParameterModifier> {
        self.0
            .iter()
            .find(|predicate| predicate.kind == *modifier_kind)
    }
}

pub(crate) fn is_nth_at_type_parameter_modifier(p: &mut JsParser, n: usize) -> bool {
    match p.nth(n) {
        T![in] | T![out] | T![const] => !p.nth_at(n + 1, T![,]) && !p.nth_at(n + 1, T![>]),
        _ => false,
    }
}

fn parse_ts_type_parameter_modifiers(p: &mut JsParser, context: TypeContext) -> ParsedSyntax {
    let list = p.start();
    let mut modifiers = ClassMemberModifierList::default();

    while is_nth_at_type_parameter_modifier(p, 0) {
        let modifier_kind = match p.cur() {
            T![in] => TypeParameterModifierKind::In,
            T![out] => TypeParameterModifierKind::Out,
            T![const] => TypeParameterModifierKind::Const,
            _ => unreachable!("keywords that are not 'in', 'out' and 'const' are checked earlier"),
        };
        let m = p.start();
        let text_range = p.cur_range();
        p.bump_any();

        if matches!(
            modifier_kind,
            TypeParameterModifierKind::In | TypeParameterModifierKind::Out,
        ) && !context.is_in_out_modifier_allowed()
        {
            p.error(ts_in_out_modifier_cannot_appear_on_a_type_parameter(
                p, text_range,
            ));
            m.abandon(p);
            continue;
        }

        if matches!(modifier_kind, TypeParameterModifierKind::Const)
            && !context.is_const_modifier_allowed()
        {
            p.error(ts_const_modifier_cannot_appear_on_a_type_parameter(
                p, text_range,
            ));
            m.abandon(p);
            continue;
        }

        // check for duplicate modifiers
        if let Some(existing_modifier) = modifiers.find(&modifier_kind) {
            p.error(modifier_already_seen(
                p,
                text_range,
                existing_modifier.range,
            ));
            m.abandon(p);
            continue;
        }

        // check for modifier precedence
        if let Some(ts_out_modifier) = modifiers.find(&TypeParameterModifierKind::Out)
            && modifier_kind == TypeParameterModifierKind::In
        {
            p.error(modifier_must_precede_modifier(
                p,
                text_range,
                ts_out_modifier.range,
            ));
            m.abandon(p);
            continue;
        }

        let modifier = TypeParameterModifier {
            kind: modifier_kind,
            range: text_range,
        };
        modifiers.add_modifier(modifier);
        m.complete(p, modifier.as_syntax_kind());
    }

    Present(list.complete(p, TS_TYPE_PARAMETER_MODIFIER_LIST))
}

fn parse_ts_type_constraint_clause(p: &mut JsParser, context: TypeContext) -> ParsedSyntax {
    if !p.at(T![extends]) {
        return Absent;
    }

    let m = p.start();
    p.expect(T![extends]);

    parse_ts_type(p, context).or_add_diagnostic(p, expected_ts_type);
    Present(m.complete(p, TS_TYPE_CONSTRAINT_CLAUSE))
}

fn parse_ts_default_type_clause(p: &mut JsParser) -> ParsedSyntax {
    if !p.at(T![=]) {
        return Absent;
    }

    let m = p.start();
    p.bump(T![=]);
    parse_ts_type(p, TypeContext::default()).or_add_diagnostic(p, expected_ts_type);
    Present(m.complete(p, TS_DEFAULT_TYPE_CLAUSE))
}

fn is_nth_at_ts_type_parameters(p: &mut JsParser, n: usize) -> bool {
    p.nth_at(n, T![<])
}

#[inline(always)]
pub(crate) fn parse_ts_type(p: &mut JsParser, context: TypeContext) -> ParsedSyntax {
    p.with_state(EnterType, |p| {
        if is_at_constructor_type(p) {
            return parse_ts_constructor_type(p, context);
        }

        if is_at_function_type(p) {
            return parse_ts_function_type(p, context);
        }

        let left = parse_ts_union_type_or_higher(p, context);

        if context.is_conditional_type_allowed() {
            left.map(|left| {
                if !p.has_preceding_line_break() && p.at(T![extends]) {
                    let m = left.precede(p);
                    p.expect(T![extends]);

                    parse_ts_type(
                        p,
                        context
                            .and_allow_conditional_types(false)
                            .and_in_conditional_extends(true),
                    )
                    .or_add_diagnostic(p, expected_ts_type);
                    p.expect(T![?]);
                    parse_ts_type(p, context).or_add_diagnostic(p, expected_ts_type);
                    p.expect(T![:]);
                    parse_ts_type(p, context).or_add_diagnostic(p, expected_ts_type);
                    m.complete(p, TS_CONDITIONAL_TYPE)
                } else {
                    left
                }
            })
        } else {
            left
        }
    })
}

fn parse_ts_union_type_or_higher(p: &mut JsParser, context: TypeContext) -> ParsedSyntax {
    parse_ts_union_or_intersection_type(p, IntersectionOrUnionType::Union, context)
}

fn parse_ts_intersection_type_or_higher(p: &mut JsParser, context: TypeContext) -> ParsedSyntax {
    parse_ts_union_or_intersection_type(p, IntersectionOrUnionType::Intersection, context)
}

#[derive(Debug, Copy, Clone, Eq, PartialEq)]
enum IntersectionOrUnionType {
    Intersection,
    Union,
}

impl IntersectionOrUnionType {
    #[inline]
    fn operator(&self) -> JsSyntaxKind {
        match self {
            Self::Union => T![|],
            Self::Intersection => T![&],
        }
    }

    #[inline]
    fn list_kind(&self) -> JsSyntaxKind {
        match self {
            Self::Union => TS_UNION_TYPE_VARIANT_LIST,
            Self::Intersection => TS_INTERSECTION_TYPE_ELEMENT_LIST,
        }
    }

    #[inline]
    fn kind(&self) -> JsSyntaxKind {
        match self {
            Self::Union => TS_UNION_TYPE,
            Self::Intersection => TS_INTERSECTION_TYPE,
        }
    }

    #[inline]
    fn parse_element(&self, p: &mut JsParser, context: TypeContext) -> ParsedSyntax {
        match self {
            Self::Union => parse_ts_intersection_type_or_higher(p, context),
            Self::Intersection => parse_ts_primary_type(p, context),
        }
    }
}

#[inline]
fn parse_ts_union_or_intersection_type(
    p: &mut JsParser,
    ty_kind: IntersectionOrUnionType,
    context: TypeContext,
) -> ParsedSyntax {
    // Leading operator: `& A & B`
    if p.at(ty_kind.operator()) {
        let m = p.start();
        p.bump(ty_kind.operator());
        let list = p.start();
        ty_kind
            .parse_element(p, context)
            .or_add_diagnostic(p, expected_ts_type);

        eat_ts_union_or_intersection_type_elements(p, ty_kind, context);

        list.complete(p, ty_kind.list_kind());

        Present(m.complete(p, ty_kind.kind()))
    } else {
        let first = ty_kind.parse_element(p, context);

        if p.at(ty_kind.operator()) {
            let list = first.precede(p);

            eat_ts_union_or_intersection_type_elements(p, ty_kind, context);

            let completed_list = list.complete(p, ty_kind.list_kind());
            let m = completed_list.precede(p);
            Present(m.complete(p, ty_kind.kind()))
        } else {
            // Not a union or intersection type
            first
        }
    }
}

#[inline]
fn eat_ts_union_or_intersection_type_elements(
    p: &mut JsParser,
    ty_kind: IntersectionOrUnionType,
    context: TypeContext,
) {
    while p.at(ty_kind.operator()) {
        p.bump(ty_kind.operator());

        ty_kind
            .parse_element(p, context)
            .or_add_diagnostic(p, expected_ts_type);
    }
}

fn parse_ts_primary_type(p: &mut JsParser, context: TypeContext) -> ParsedSyntax {
    if p.at(T![infer]) {
        let m = p.start();
        p.expect(T![infer]);
        parse_ts_type_parameter_name(p).or_add_diagnostic(p, expected_identifier);
        try_parse_constraint_of_infer_type(p, context).ok();

        return if context.in_conditional_extends() {
            Present(m.complete(p, TS_INFER_TYPE))
        } else {
            let infer_type = m.complete(p, TS_BOGUS_TYPE);
            p.error(infer_not_allowed(p, infer_type.range(p)));

            Present(infer_type)
        };
    }

    let is_type_operator = matches!(p.cur(), T![unique] | T![keyof] | T![readonly]);
    if is_type_operator {
        let m = p.start();
        p.bump_any();
        parse_ts_primary_type(p, context).or_add_diagnostic(p, expected_ts_type);
        return Present(m.complete(p, TS_TYPE_OPERATOR_TYPE));
    }

    parse_postfix_type_or_higher(p, context.and_allow_conditional_types(true))
}

fn try_parse_constraint_of_infer_type(p: &mut JsParser, context: TypeContext) -> ParsedSyntax {
    if !p.at(T![extends]) {
        return Absent;
    }

    try_parse(p, |p| {
        let parsed = parse_ts_type_constraint_clause(p, context.and_allow_conditional_types(false))
            .expect("Type constraint clause because parser is positioned at expect clause");

        // Rewind if conditional types are allowed, and the parser is at the `?` token because
        // this should instead be parsed as a conditional type.
        if context.is_conditional_type_allowed() && p.at(T![?]) {
            Err(())
        } else {
            Ok(Present(parsed))
        }
    })
    .unwrap_or(Absent)
}

fn parse_postfix_type_or_higher(p: &mut JsParser, context: TypeContext) -> ParsedSyntax {
    parse_ts_non_array_type(p, context).map(|primary_type| {
        let mut left = primary_type;

        while p.at(T!['[']) && !p.has_preceding_line_break() {
            let m = left.precede(p);
            p.bump(T!['[']);

            left = if parse_ts_type(p, context).is_present() {
                p.expect(T![']']);
                m.complete(p, TS_INDEXED_ACCESS_TYPE)
            } else {
                p.expect(T![']']);
                m.complete(p, TS_ARRAY_TYPE)
            }
        }

        left
    })
}

fn parse_ts_non_array_type(p: &mut JsParser, context: TypeContext) -> ParsedSyntax {
    match p.cur() {
        T!['('] => parse_ts_parenthesized_type(p, context),
        T!['{'] => {
            if is_at_start_of_mapped_type(p) {
                parse_ts_mapped_type(p, context)
            } else {
                parse_ts_object_type(p, context)
            }
        }
        T!['['] => parse_ts_tuple_type(p, context),
        T![void] => {
            let m = p.start();
            p.expect(T![void]);
            Present(m.complete(p, TS_VOID_TYPE))
        }
        JS_NUMBER_LITERAL | JS_STRING_LITERAL | TRUE_KW | FALSE_KW | T![null] => {
            parse_ts_literal_type(p)
        }
        BACKTICK => parse_ts_template_literal_type(p, context),
        T![-] if p.nth_at(1, JS_NUMBER_LITERAL) => parse_ts_literal_type(p),
        T![this] => parse_ts_this_type(p),
        T![typeof] => {
            if p.nth_at(1, T![import]) {
                parse_ts_import_type(p, context)
            } else {
                parse_ts_typeof_type(p, context)
            }
        }
        T![import] => parse_ts_import_type(p, context),
        t if t.is_metavariable() => parse_metavariable(p),
        _ => {
            if !p.nth_at(1, T![.]) {
                let mapping = match p.cur() {
                    T![any] => Some(TS_ANY_TYPE),
                    T![unknown] => Some(TS_UNKNOWN_TYPE),
                    T![number] => Some(TS_NUMBER_TYPE),
                    T![object] => Some(TS_NON_PRIMITIVE_TYPE),
                    T![boolean] => Some(TS_BOOLEAN_TYPE),
                    T![bigint] => Some(TS_BIGINT_TYPE),
                    T![string] => Some(TS_STRING_TYPE),
                    T![symbol] => Some(TS_SYMBOL_TYPE),
                    T![undefined] => Some(TS_UNDEFINED_TYPE),
                    T![never] => Some(TS_NEVER_TYPE),
                    _ => None,
                };

                if let Some(literal_type_kind) = mapping {
                    let m = p.start();
                    p.bump_any();
                    return Present(m.complete(p, literal_type_kind));
                }
            }

            parse_ts_reference_type(p, context)
        }
    }
}

pub(crate) fn parse_ts_reference_type(p: &mut JsParser, context: TypeContext) -> ParsedSyntax {
    parse_ts_name(p).map(|name| {
        let m = name.precede(p);

        if !p.has_preceding_line_break() {
            parse_ts_type_arguments(p, context).ok();
        }

        m.complete(p, TS_REFERENCE_TYPE)
    })
}

pub(crate) fn parse_ts_name(p: &mut JsParser) -> ParsedSyntax {
    let mut left = if p.cur().is_non_contextual_keyword() && !p.cur().is_future_reserved_keyword() {
        let m = p.start();
        p.bump_remap(T![ident]);
        Present(m.complete(p, JS_REFERENCE_IDENTIFIER))
    } else {
        parse_reference_identifier(p)
    };

    while p.at(T![.]) {
        let m = left.precede_or_add_diagnostic(p, expected_identifier);
        p.bump(T![.]);
        parse_name(p).or_add_diagnostic(p, expected_identifier);
        left = Present(m.complete(p, TS_QUALIFIED_NAME));
    }

    left
}

fn parse_ts_typeof_type(p: &mut JsParser, context: TypeContext) -> ParsedSyntax {
    if !p.at(T![typeof]) {
        return Absent;
    }

    let m = p.start();
    p.expect(T![typeof]);
    parse_ts_name(p).or_add_diagnostic(p, expected_identifier);
    if !p.has_preceding_line_break() {
        parse_ts_type_arguments(p, context).ok();
    }

    Present(m.complete(p, TS_TYPEOF_TYPE))
}

fn parse_ts_this_type(p: &mut JsParser) -> ParsedSyntax {
    if !p.at(T![this]) {
        return Absent;
    }

    let m = p.start();
    p.expect(T![this]);
    Present(m.complete(p, TS_THIS_TYPE))
}

fn parse_ts_parenthesized_type(p: &mut JsParser, context: TypeContext) -> ParsedSyntax {
    if !p.at(T!['(']) {
        return Absent;
    }

    let m = p.start();
    p.bump(T!['(']);
    parse_ts_type(p, context).or_add_diagnostic(p, expected_ts_type);
    p.expect(T![')']);
    Present(m.complete(p, TS_PARENTHESIZED_TYPE))
}

fn is_at_start_of_mapped_type(p: &mut JsParser) -> bool {
    if !p.at(T!['{']) {
        return false;
    }

    if p.nth_at(1, T![+]) || p.nth_at(1, T![-]) {
        return p.nth_at(2, T![readonly]);
    }

    let mut offset = 1;

    if p.nth_at(offset, T![readonly]) {
        offset += 1;
    }

    p.nth_at(offset, T!['['])
        && (is_nth_at_identifier(p, offset + 1) || p.nth(offset + 1).is_keyword())
        && p.nth_at(offset + 2, T![in])
}

fn parse_ts_mapped_type(p: &mut JsParser, context: TypeContext) -> ParsedSyntax {
    if !p.at(T!['{']) {
        return Absent;
    }

    let m = p.start();
    p.bump(T!['{']);
    parse_ts_mapped_type_readonly_modifier_clause(p).ok();
    p.expect(T!['[']);
    parse_ts_type_parameter_name(p).or_add_diagnostic(p, expected_ts_type_parameter);
    p.expect(T![in]);
    parse_ts_type(p, context).or_add_diagnostic(p, expected_ts_type);
    parse_ts_mapped_type_as_clause(p, context).ok();
    p.expect(T![']']);
    parse_ts_mapped_type_optional_modifier_clause(p).ok();
    parse_ts_type_annotation(p, context).ok();
    p.eat(T![;]);
    p.expect(T!['}']);

    Present(m.complete(p, TS_MAPPED_TYPE))
}

fn parse_ts_mapped_type_as_clause(p: &mut JsParser, context: TypeContext) -> ParsedSyntax {
    if !p.at(T![as]) {
        return Absent;
    }

    let m = p.start();
    p.bump_remap(T![as]);
    parse_ts_type(p, context).or_add_diagnostic(p, expected_ts_type);
    Present(m.complete(p, TS_MAPPED_TYPE_AS_CLAUSE))
}

fn parse_ts_mapped_type_readonly_modifier_clause(p: &mut JsParser) -> ParsedSyntax {
    if p.at(T![readonly]) {
        let m = p.start();
        p.expect(T![readonly]);
        Present(m.complete(p, TS_MAPPED_TYPE_READONLY_MODIFIER_CLAUSE))
    } else if p.at(T![+]) || p.at(T![-]) {
        let m = p.start();
        p.bump_any();
        p.expect(T![readonly]);
        Present(m.complete(p, TS_MAPPED_TYPE_READONLY_MODIFIER_CLAUSE))
    } else {
        Absent
    }
}

fn parse_ts_mapped_type_optional_modifier_clause(p: &mut JsParser) -> ParsedSyntax {
    match p.cur() {
        T![?] => {
            let m = p.start();
            p.bump(T![?]);
            Present(m.complete(p, TS_MAPPED_TYPE_OPTIONAL_MODIFIER_CLAUSE))
        }
        T![-] | T![+] => {
            let m = p.start();
            p.bump_any();
            p.expect(T![?]);
            Present(m.complete(p, TS_MAPPED_TYPE_OPTIONAL_MODIFIER_CLAUSE))
        }
        _ => Absent,
    }
}

fn parse_ts_import_type(p: &mut JsParser, context: TypeContext) -> ParsedSyntax {
    if !p.at(T![typeof]) && !p.at(T![import]) {
        return Absent;
    }

    let m = p.start();
    p.eat(T![typeof]);
    p.expect(T![import]);

    parse_ts_import_type_arguments(p, context)
        .or_add_diagnostic(p, expected_ts_import_type_with_arguments);

    if p.at(T![.]) {
        let qualifier = p.start();
        p.bump(T![.]);
        parse_ts_name(p).or_add_diagnostic(p, expected_identifier);
        qualifier.complete(p, TS_IMPORT_TYPE_QUALIFIER);
    }

    parse_ts_type_arguments(p, context).ok();

    Present(m.complete(p, TS_IMPORT_TYPE))
}

fn parse_ts_object_type(p: &mut JsParser, context: TypeContext) -> ParsedSyntax {
    if !p.at(T!['{']) {
        return Absent;
    }

    let m = p.start();
    p.bump(T!['{']);
    TypeMembers::new(context).parse_list(p);
    p.expect(T!['}']);
    Present(m.complete(p, TS_OBJECT_TYPE))
}

#[derive(Debug, Default)]
pub(crate) struct TypeMembers {
    context: TypeContext,
}

impl TypeMembers {
    pub fn new(context: TypeContext) -> Self {
        Self { context }
    }
}

impl ParseNodeList for TypeMembers {
    type Kind = JsSyntaxKind;
    type Parser<'source> = JsParser<'source>;

    const LIST_KIND: Self::Kind = TS_TYPE_MEMBER_LIST;

    fn parse_element(&mut self, p: &mut JsParser) -> ParsedSyntax {
        if p.cur().is_metavariable() {
            parse_metavariable(p)
        } else {
            parse_ts_type_member(p, self.context)
        }
    }

    fn is_at_list_end(&self, p: &mut JsParser) -> bool {
        p.at(T!['}'])
    }

    fn recover(&mut self, p: &mut JsParser, member: ParsedSyntax) -> RecoveryResult {
        member.or_recover_with_token_set(
            p,
            &ParseRecoveryTokenSet::new(JS_BOGUS, token_set![T!['}'], T![,], T![;]])
                .enable_recovery_on_line_break(),
            expected_property_or_signature,
        )
    }
}

fn parse_ts_type_member(p: &mut JsParser, context: TypeContext) -> ParsedSyntax {
    if is_at_ts_index_signature_member(p) {
        let m = p.start();
        return Present(expect_ts_index_signature_member(
            p,
            m,
            MemberParent::TypeOrInterface,
            context,
        ));
    }

    match p.cur() {
        T!['('] | T![<] => parse_ts_call_signature_type_member(p, context),
        T![new] if is_at_ts_construct_signature_type_member(p) => {
            parse_ts_construct_signature_type_member(p, context)
        }
        T![get] if is_nth_at_type_member_name(p, 1) => {
            parse_ts_getter_signature_type_member(p, context)
        }
        T![set] if is_nth_at_type_member_name(p, 1) => {
            parse_ts_setter_signature_type_member(p, context)
        }
        _ => parse_ts_property_or_method_signature_type_member(p, context),
    }
}

fn parse_ts_property_or_method_signature_type_member(
    p: &mut JsParser,
    context: TypeContext,
) -> ParsedSyntax {
    if !is_at_object_member_name(p) {
        return Absent;
    }

    let m = p.start();
    let readonly_range = if p.at(T![readonly]) && is_nth_at_type_member_name(p, 1) {
        let range = p.cur_range();
        p.expect(T![readonly]);
        Some(range)
    } else {
        None
    };

    parse_object_member_name(p).unwrap();

    p.eat(T![?]);

    if p.at(T!['(']) || p.at(T![<]) {
        parse_ts_call_signature(p, context.and_allow_const_modifier(true));
        parse_ts_type_member_semi(p);
        let method = m.complete(p, TS_METHOD_SIGNATURE_TYPE_MEMBER);

        if let Some(readonly_range) = readonly_range {
            p.error(p.err_builder(
                "readonly modifier can only appear on a property or signature declaration",
                readonly_range,
            ));
        }

        Present(method)
    } else {
        parse_ts_type_annotation(p, context).ok();
        parse_ts_type_member_semi(p);
        Present(m.complete(p, TS_PROPERTY_SIGNATURE_TYPE_MEMBER))
    }
}

fn parse_ts_call_signature_type_member(p: &mut JsParser, context: TypeContext) -> ParsedSyntax {
    if !(p.at(T!['(']) || p.at(T![<])) {
        return Absent;
    }

    let m = p.start();
    parse_ts_call_signature(p, context.and_allow_const_modifier(true));
    parse_ts_type_member_semi(p);
    Present(m.complete(p, TS_CALL_SIGNATURE_TYPE_MEMBER))
}

fn parse_ts_construct_signature_type_member(
    p: &mut JsParser,
    context: TypeContext,
) -> ParsedSyntax {
    if !is_at_ts_construct_signature_type_member(p) {
        return Absent;
    }

    let m = p.start();
    p.expect(T![new]);
    parse_ts_type_parameters(
        p,
        context
            .and_allow_const_modifier(true)
            .and_allow_in_out_modifier(true),
    )
    .ok();
    parse_parameter_list(
        p,
        ParameterContext::Declaration,
        context,
        SignatureFlags::empty(),
    )
    .or_add_diagnostic(p, expected_parameters);
    parse_ts_type_annotation(p, context).ok();
    parse_ts_type_member_semi(p);

    Present(m.complete(p, TS_CONSTRUCT_SIGNATURE_TYPE_MEMBER))
}

fn parse_ts_getter_signature_type_member(p: &mut JsParser, context: TypeContext) -> ParsedSyntax {
    if !p.at(T![get]) {
        return Absent;
    }

    let m = p.start();
    p.expect(T![get]);
    parse_object_member_name(p).or_add_diagnostic(p, expected_object_member_name);
    p.expect(T!['(']);
    p.expect(T![')']);
    parse_ts_type_annotation(p, context).ok();
    parse_ts_type_member_semi(p);
    Present(m.complete(p, TS_GETTER_SIGNATURE_TYPE_MEMBER))
}

fn parse_ts_setter_signature_type_member(p: &mut JsParser, context: TypeContext) -> ParsedSyntax {
    if !p.at(T![set]) {
        return Absent;
    }

    let m = p.start();
    p.expect(T![set]);
    parse_object_member_name(p).or_add_diagnostic(p, expected_object_member_name);
    p.expect(T!['(']);

    let decorator_list = parse_decorators(p)
        .add_diagnostic_if_present(p, decorators_not_allowed)
        .map(|mut decorator_list| {
            decorator_list.change_to_bogus(p);
            decorator_list
        })
        .into();

    parse_formal_parameter(
        p,
        decorator_list,
        ParameterContext::Setter,
        ExpressionContext::default(),
        context,
    )
    .or_add_diagnostic(p, expected_parameter);

    if p.at(T![,]) {
        p.bump_any();
    }

    p.expect(T![')']);
    parse_ts_type_member_semi(p);
    Present(m.complete(p, TS_SETTER_SIGNATURE_TYPE_MEMBER))
}

fn parse_ts_tuple_type(p: &mut JsParser, context: TypeContext) -> ParsedSyntax {
    if !p.at(T!['[']) {
        return Absent;
    }

    let m = p.start();
    p.bump(T!['[']);
    TsTupleTypeElementList(context).parse_list(p);
    p.expect(T![']']);

    Present(m.complete(p, TS_TUPLE_TYPE))
}

struct TsTupleTypeElementList(TypeContext);

impl ParseSeparatedList for TsTupleTypeElementList {
    type Kind = JsSyntaxKind;
    type Parser<'source> = JsParser<'source>;

    const LIST_KIND: Self::Kind = TS_TUPLE_TYPE_ELEMENT_LIST;

    fn parse_element(&mut self, p: &mut JsParser) -> ParsedSyntax {
        if is_at_named_tuple_type_element(p) {
            let m = p.start();
            let has_ellipsis = p.eat(T![...]);
            parse_name(p).or_add_diagnostic(p, expected_identifier);
            let has_question_mark = p.eat(T![?]);
            p.bump(T![:]);
            parse_ts_type(p, self.0).or_add_diagnostic(p, expected_ts_type);

            let mut syntax = m.complete(p, TS_NAMED_TUPLE_TYPE_ELEMENT);

            if has_ellipsis && has_question_mark {
                let err = p.err_builder(
                    "A tuple member cannot be both optional and rest.",
                    syntax.range(p).as_range(),
                );
                p.error(err);
                syntax.change_to_bogus(p);
            }

            return Present(syntax);
        }

        if p.at(T![...]) {
            let m = p.start();
            p.bump(T![...]);
            parse_ts_type(p, self.0).or_add_diagnostic(p, expected_ts_type);
            return Present(m.complete(p, TS_REST_TUPLE_TYPE_ELEMENT));
        }

        let ty = parse_ts_type(p, self.0);

        if p.at(T![?]) {
            let m = ty.precede_or_add_diagnostic(p, expected_ts_type);
            p.bump(T![?]);
            return Present(m.complete(p, TS_OPTIONAL_TUPLE_TYPE_ELEMENT));
        }

        ty
    }

    fn is_at_list_end(&self, p: &mut JsParser) -> bool {
        p.at(T![']'])
    }

    fn recover(&mut self, p: &mut JsParser, parsed_element: ParsedSyntax) -> RecoveryResult {
        parsed_element.or_recover_with_token_set(
            p,
            &ParseRecoveryTokenSet::new(
                TS_BOGUS_TYPE,
                token_set![
                    T![']'],
                    T![...],
                    T![ident],
                    T!['['],
                    T!['{'],
                    T![void],
                    T![null]
                ],
            ),
            expected_ts_type,
        )
    }

    fn separating_element_kind(&mut self) -> JsSyntaxKind {
        T![,]
    }

    fn allow_trailing_separating_element(&self) -> bool {
        true
    }
}

fn is_at_named_tuple_type_element(p: &mut JsParser) -> bool {
    let offset = usize::from(p.at(T![...]));

    // a:
    let is_colon = p.nth_at(offset + 1, T![:]);
    // a?:
    let is_question_colon = p.nth_at(offset + 1, T![?]) && p.nth_at(offset + 2, T![:]);

    is_nth_at_identifier_or_keyword(p, offset) && (is_colon || is_question_colon)
}

fn parse_ts_literal_type(p: &mut JsParser) -> ParsedSyntax {
    if p.cur() == JS_REGEX_LITERAL {
        return Absent;
    }

    if p.at(T![-]) && p.nth_at(1, JS_NUMBER_LITERAL) {
        let m = p.start();
        p.bump(T![-]);

        let number_expr = parse_number_literal_expression(p)
            .or_else(|| parse_big_int_literal_expression(p))
            .unwrap();

        let type_kind = match number_expr.kind(p) {
            JS_NUMBER_LITERAL_EXPRESSION => TS_NUMBER_LITERAL_TYPE,
            JS_BIGINT_LITERAL_EXPRESSION => TS_BIGINT_LITERAL_TYPE,
            _ => unreachable!(),
        };

        // Inline the number or big int literal into the number/big int literal type
        number_expr.undo_completion(p).abandon(p);

        return Present(m.complete(p, type_kind));
    }

    parse_literal_expression(p).map(|mut expression| {
        let type_kind = match expression.kind(p) {
            JS_NUMBER_LITERAL_EXPRESSION => TS_NUMBER_LITERAL_TYPE,
            JS_BIGINT_LITERAL_EXPRESSION => TS_BIGINT_LITERAL_TYPE,
            JS_NULL_LITERAL_EXPRESSION => TS_NULL_LITERAL_TYPE,
            JS_BOOLEAN_LITERAL_EXPRESSION => TS_BOOLEAN_LITERAL_TYPE,
            JS_STRING_LITERAL_EXPRESSION => TS_STRING_LITERAL_TYPE,
            kind => unreachable!("Not a valid kind {:?}", kind),
        };

        expression.change_kind(p, type_kind);
        expression
    })
}

fn parse_ts_template_literal_type(p: &mut JsParser, context: TypeContext) -> ParsedSyntax {
    if !p.at(BACKTICK) {
        return Absent;
    }

    let m = p.start();
    p.bump_with_context(BACKTICK, JsLexContext::TemplateElement { tagged: false });

    let elements = p.start();
    parse_template_elements(
        p,
        TS_TEMPLATE_CHUNK_ELEMENT,
        TS_TEMPLATE_ELEMENT,
        false,
        |p| parse_ts_type(p, context).or_add_diagnostic(p, expected_ts_type),
    );
    elements.complete(p, TS_TEMPLATE_ELEMENT_LIST);
    p.expect(BACKTICK);
    Present(m.complete(p, TS_TEMPLATE_LITERAL_TYPE))
}

fn is_at_ts_construct_signature_type_member(p: &mut JsParser) -> bool {
    p.at(T![new]) && (p.nth_at(1, T!['(']) || is_nth_at_ts_type_parameters(p, 1))
}

fn parse_ts_constructor_type(p: &mut JsParser, context: TypeContext) -> ParsedSyntax {
    if !is_at_constructor_type(p) {
        return Absent;
    }

    let m = p.start();
    p.eat(T![abstract]);
    p.expect(T![new]);

    parse_ts_type_parameters(p, context).ok();
    parse_parameter_list(
        p,
        ParameterContext::Declaration,
        context,
        SignatureFlags::empty(),
    )
    .or_add_diagnostic(p, expected_parameters);
    p.expect(T![=>]);
    parse_ts_type(p, context).or_add_diagnostic(p, expected_ts_type);
    Present(m.complete(p, TS_CONSTRUCTOR_TYPE))
}

fn parse_ts_import_type_assertion(p: &mut JsParser) -> ParsedSyntax {
    if !p.at(T![assert]) && !p.at(T![with]) {
        return Absent;
    }

    let m = p.start();
    match p.cur() {
        T![assert] => {
            p.expect(T![assert]);
        }
        T![with] => {
            p.expect(T![with]);
        }
        _ => {
            m.abandon(p);
            return Absent;
        }
    };

    // bump assert or with
    p.expect(T![:]);
    p.expect(T!['{']);
    ImportAssertionList::default().parse_list(p);

    p.expect(T!['}']);

    Present(m.complete(p, TS_IMPORT_TYPE_ASSERTION))
}

fn parse_ts_import_type_assertion_block(p: &mut JsParser) -> ParsedSyntax {
    if !p.at(T!['{']) {
        return Absent;
    }

    let m = p.start();

    if p.at(T!['{']) {
        p.bump(T!['{']);
        if p.at(T!['}']) {
            p.error(
                p.err_builder(
                    "Missing import type assertion keyword 'with'",
                    p.cur_range(),
                )
                .with_detail(p.cur_range(), "'with' expected."),
            );
        }
    }

    parse_ts_import_type_assertion(p).ok();

    p.expect(T!['}']);

    Present(m.complete(p, TS_IMPORT_TYPE_ASSERTION_BLOCK))
}

fn parse_ts_import_type_arguments(p: &mut JsParser, context: TypeContext) -> ParsedSyntax {
    if !p.at(T!['(']) {
        return Absent;
    }
    let m = p.start();
    p.bump(T!('('));
    parse_ts_type(p, context).or_add_diagnostic(p, expected_ts_type);
    if p.at(T![,]) {
        if p.nth_at(1, T![')']) {
            p.error(
                p.err_builder(
                    "ts import type may not have a trailing comma",
                    p.cur_range(),
                )
                .with_detail(p.cur_range(), "Remove the trailing comma here"),
            );
        }
        p.bump(T![,]);
        parse_ts_import_type_assertion_block(p).ok();
    }

    p.expect(T![')']);

    Present(m.complete(p, TS_IMPORT_TYPE_ARGUMENTS))
}

fn is_at_constructor_type(p: &mut JsParser) -> bool {
    p.at(T![new]) || (p.at(T![abstract]) && p.nth_at(1, T![new]))
}

/// Determines if the parser's currently located at a function type. Looks ahead at most four tokens,
/// unless the first parameter is a binding pattern, which it parses speculatively.
fn is_at_function_type(p: &mut JsParser) -> bool {
    if p.at(T![<]) {
        // <
        return true;
    }

    if !p.at(T!['(']) {
        return false;
    }

    if matches!(p.nth(1), T![')'] | T![...]) {
        // () not a valid parenthesized type
        // (... rest parameters are only valid in function types
        return true;
    }

    if is_nth_at_identifier_binding(p, 1) || p.nth_at(1, T![this]) {
        // A name followed by any of these is a parameter rather than a parenthesized type.
        return matches!(p.nth(2), T![:] | T![=] | T![,] | T![?])
            || (p.nth_at(2, T![')']) && p.nth_at(3, T![=>]));
    }

    // Only a binding pattern needs parsing to tell whether it starts a parameter.
    p.lookahead(|p| {
        p.bump(T!['(']);

        if skip_parameter_start(p) {
            // We're passed the start of the parameter. Now we can verify if anything indicates that
            // this is a parameter

            if p.at_ts(token_set![T![:], T![=], T![,], T![?]]) {
                return true;
            }

            return p.at(T![')']) && p.nth_at(1, T![=>]);
        }

        false
    })
}

fn parse_ts_function_type(p: &mut JsParser, context: TypeContext) -> ParsedSyntax {
    if !p.at(T![<]) && !p.at(T!['(']) {
        return Absent;
    }

    let m = p.start();
    parse_ts_type_parameters(p, context.and_allow_const_modifier(true)).ok();
    parse_parameter_list(
        p,
        ParameterContext::Declaration,
        context.and_allow_conditional_types(true),
        SignatureFlags::empty(),
    )
    .or_add_diagnostic(p, expected_parameters);
    p.expect(T![=>]);
    parse_ts_return_type(p, context.and_allow_conditional_types(true))
        .or_add_diagnostic(p, expected_ts_type);

    Present(m.complete(p, TS_FUNCTION_TYPE))
}

fn parse_ts_return_type(p: &mut JsParser, context: TypeContext) -> ParsedSyntax {
    let is_asserts_predicate =
        p.at(T![asserts]) && (is_nth_at_identifier(p, 1) || p.nth_at(1, T![this]));
    let is_is_predicate = (is_at_identifier(p) || p.at(T![this])) && p.nth_at(1, T![is]);

    if !p.has_nth_preceding_line_break(1) && (is_asserts_predicate || is_is_predicate) {
        parse_ts_type_predicate(p, context)
    } else {
        parse_ts_type(p, context)
    }
}

fn parse_ts_type_predicate(p: &mut JsParser, context: TypeContext) -> ParsedSyntax {
    let m = p.start();
    let is_asserts = p.eat(T![asserts]);

    parse_ts_this_type(p)
        .or_else(|| parse_reference_identifier(p))
        .unwrap();

    if is_asserts && p.at(T![is]) {
        let condition = p.start();
        p.expect(T![is]);
        parse_ts_type(p, context).or_add_diagnostic(p, expected_ts_type);
        condition.complete(p, TS_ASSERTS_CONDITION);
    } else if !is_asserts {
        p.expect(T![is]);
        parse_ts_type(p, context).or_add_diagnostic(p, expected_ts_type);
    }

    let kind = if is_asserts {
        TS_ASSERTS_RETURN_TYPE
    } else {
        TS_PREDICATE_RETURN_TYPE
    };

    Present(m.complete(p, kind))
}

pub(crate) fn parse_ts_type_arguments_in_expression(
    p: &mut JsParser,
    context: ExpressionContext,
) -> ParsedSyntax {
    // Don't parse type arguments in JS because the syntax is ambiguous
    // https://github.com/microsoft/TypeScript/issues/36662

    if TypeScript.is_unsupported(p) || !matches!(p.cur(), T![<] | T![<<]) {
        return Absent;
    }

    // `a < b;` and the like: the type `b` can't continue with the token after it, nor can that
    // token start another type, so the list ends without a `>`.
    if p.at(T![<])
        && matches!(p.nth(1), T![ident] | JS_NUMBER_LITERAL)
        && matches!(
            p.nth(2),
            T![;]
                | T![')']
                | T![']']
                | T!['}']
                | T![:]
                | T![=]
                | T![==]
                | T![===]
                | T![!=]
                | T![!==]
                | T![&&]
                | T![||]
                | EOF
        )
    {
        return Absent;
    }

    try_parse(p, |p| {
        p.re_lex_type_argument_less_than();
        let m = p.start();
        p.bump(T![<]);

        if p.at(T![>]) {
            p.error(expected_ts_type_parameter(p, p.cur_range()));
        }
        TypeArgumentsList::new(TypeContext::default(), false).parse_list(p);
        p.re_lex_binary_operator();
        let closed = p.expect(T![>]);
        let arguments = m.complete(p, TS_TYPE_ARGUMENTS);

        if closed && can_follow_type_arguments_in_expr(p, context) {
            Ok(Present(arguments))
        } else {
            Err(())
        }
    })
    .unwrap_or(Absent)
}

fn can_follow_type_arguments_in_expr(p: &mut JsParser, context: ExpressionContext) -> bool {
    let cur_kind = p.cur();
    match cur_kind {
        // These tokens can follow a type argument list in a call expression.
        T!['('] | BACKTICK | EOF => true,
        // A type argument list followed by `<` never makes sense, and a type argument list followed
        // by `>` is ambiguous with a (re-scanned) `>>` operator, so we disqualify both. Also, in
        // this context, `+` and `-` are unary operators, not binary operators.
        T![<] | T![>] | T![+] | T![-] => false,
        // We favor the type argument list interpretation when it is immediately followed by
        // a line break, a binary operator, or something that can't start an expression.
        _ => {
            p.has_preceding_line_break()
                || is_at_binary_operator(p, context)
                || !is_at_expression(p)
        }
    }
}

pub(crate) fn parse_ts_type_arguments(p: &mut JsParser, context: TypeContext) -> ParsedSyntax {
    let current = p.re_lex_type_argument_less_than();
    if current != T![<] {
        return Absent;
    }

    Present(parse_ts_type_arguments_impl(p, context, true))
}

pub(crate) fn parse_ts_type_arguments_impl(
    p: &mut JsParser,
    context: TypeContext,
    recover_on_errors: bool,
) -> CompletedMarker {
    let m = p.start();
    p.bump(T![<]);

    if p.at(T![>]) {
        p.error(expected_ts_type_parameter(p, p.cur_range()));
    }
    TypeArgumentsList::new(context, recover_on_errors).parse_list(p);
    p.expect(T![>]);
    m.complete(p, TS_TYPE_ARGUMENTS)
}

struct TypeArgumentsList {
    context: TypeContext,
    recover_on_errors: bool,
}

impl TypeArgumentsList {
    pub(crate) fn new(context: TypeContext, recover_on_errors: bool) -> Self {
        Self {
            context,
            recover_on_errors,
        }
    }
}

impl ParseSeparatedList for TypeArgumentsList {
    type Kind = JsSyntaxKind;
    type Parser<'source> = JsParser<'source>;

    const LIST_KIND: Self::Kind = TS_TYPE_ARGUMENT_LIST;

    fn parse_element(&mut self, p: &mut JsParser) -> ParsedSyntax {
        parse_ts_type(p, self.context)
    }

    fn is_at_list_end(&self, p: &mut JsParser) -> bool {
        p.at(T![>])
    }

    fn recover(&mut self, p: &mut JsParser, parsed_element: ParsedSyntax) -> RecoveryResult {
        if parsed_element.is_absent() && !self.recover_on_errors {
            // Parse conditional expression speculatively tries to parse a list of type arguments
            // The parser shouldn't perform error recovery in that case and simply bail out of parsing
            RecoveryResult::Err(RecoveryError::AlreadyRecovered)
        } else {
            parsed_element.or_recover_with_token_set(
                p,
                &ParseRecoveryTokenSet::new(
                    TS_BOGUS_TYPE,
                    token_set![T![>], T![,], T![ident], T![yield], T![await]],
                )
                .enable_recovery_on_line_break(),
                expected_ts_type_parameter,
            )
        }
    }

    fn separating_element_kind(&mut self) -> JsSyntaxKind {
        T![,]
    }

    fn allow_trailing_separating_element(&self) -> bool {
        false
    }
}

fn parse_ts_type_member_semi(p: &mut JsParser) {
    // type members can either be separated by a comma
    if p.eat(T![,]) {
        return;
    }

    // or a semicolon (possibly ASI)
    if !optional_semi(p) {
        let err = p
            .err_builder("';' expected'", p.cur_range())
            .with_hint("An explicit or implicit semicolon is expected here...");

        p.error(err);
    }
}
