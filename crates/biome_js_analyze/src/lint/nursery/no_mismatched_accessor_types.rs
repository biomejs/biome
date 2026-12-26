use biome_analyze::{
    Ast, Rule, RuleDiagnostic, RuleSource, context::RuleContext, declare_lint_rule,
};
use biome_console::markup;
use biome_diagnostics::Severity;
use biome_js_syntax::numbers::{
    canonicalize_js_bigint_literal, parse_js_number_with_single_rounding,
};
use biome_js_syntax::{
    AnyJsClassMember, AnyJsClassMemberName, AnyJsFormalParameter, AnyJsObjectMemberName, AnyTsType,
    ClassMemberName, JsClassMemberList, JsComputedMemberName, JsGetterClassMember,
    JsLiteralMemberName, JsSyntaxKind, JsSyntaxToken, TsGetterSignatureClassMember,
    TsGetterSignatureTypeMember, TsTypeMemberList, inner_string_text,
};
use biome_parser::{TokenSet, token_set};
use biome_rowan::{AstNode, AstNodeList, AstSeparatedList, TokenText, declare_node_union};
use biome_rule_options::no_mismatched_accessor_types::NoMismatchedAccessorTypesOptions;

declare_lint_rule! {
    /// Require a getter's return type to be accepted by the setter of the same property.
    ///
    /// When a setter doesn't accept every value its getter returns, writing the
    /// property's own value back to it, as in `box.value = box.value`, is a type error.
    ///
    /// Types that refer to other declarations, such as type aliases, aren't checked.
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```ts,expect_diagnostic
    /// interface Box {
    ///     get value(): string;
    ///     set value(newValue: number);
    /// }
    /// ```
    ///
    /// ```ts,expect_diagnostic
    /// class Box {
    ///     get value(): string | undefined {
    ///         return this._value;
    ///     }
    ///     set value(newValue: string) {
    ///         this._value = newValue;
    ///     }
    /// }
    /// ```
    ///
    /// ### Valid
    ///
    /// ```ts
    /// interface Box {
    ///     get value(): string;
    ///     set value(newValue: string);
    /// }
    ///
    /// type Toggle = {
    ///     get state(): "on" | "off";
    ///     set state(newState: string);
    /// };
    ///
    /// class Counter {
    ///     get count(): number {
    ///         return this._count;
    ///     }
    ///     set count(newCount: number | undefined) {
    ///         this._count = newCount ?? 0;
    ///     }
    /// }
    /// ```
    ///
    pub NoMismatchedAccessorTypes {
        version: "2.6.12",
        name: "noMismatchedAccessorTypes",
        language: "ts",
        recommended: false,
        severity: Severity::Warning,
        sources: &[RuleSource::EslintTypeScript("related-getter-setter-pairs").inspired()],
    }
}

declare_node_union! {
    pub AnyGetterMember = JsGetterClassMember | TsGetterSignatureClassMember | TsGetterSignatureTypeMember
}

impl Rule for NoMismatchedAccessorTypes {
    type Query = Ast<AnyGetterMember>;
    /// The parameter type of the setter that pairs with the queried getter.
    type State = AnyTsType;
    type Signals = Option<Self::State>;
    type Options = NoMismatchedAccessorTypesOptions;

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        let getter = ctx.query();
        let getter_types = PlainType::collect(getter.return_type()?)?;
        let setter_type = match getter {
            AnyGetterMember::JsGetterClassMember(getter) => find_class_setter_type(
                &getter.parent::<JsClassMemberList>()?,
                &class_member_key(&getter.name().ok()?)?,
                getter
                    .modifiers()
                    .iter()
                    .any(|modifier| modifier.as_js_static_modifier().is_some()),
            ),
            AnyGetterMember::TsGetterSignatureClassMember(getter) => find_class_setter_type(
                &getter.parent::<JsClassMemberList>()?,
                &class_member_key(&getter.name().ok()?)?,
                getter
                    .modifiers()
                    .iter()
                    .any(|modifier| modifier.as_js_static_modifier().is_some()),
            ),
            AnyGetterMember::TsGetterSignatureTypeMember(getter) => find_type_member_setter_type(
                &getter.parent::<TsTypeMemberList>()?,
                &type_member_key(&getter.name().ok()?)?,
            ),
        }?;
        let setter_types = PlainType::collect(setter_type.clone())?;
        has_rejected_type(&getter_types, &setter_types).then_some(setter_type)
    }

    fn diagnostic(ctx: &RuleContext<Self>, setter_type: &Self::State) -> Option<RuleDiagnostic> {
        let getter_type = ctx.query().return_type()?;
        Some(
            RuleDiagnostic::new(
                rule_category!(),
                getter_type.range(),
                markup! {
                    "This getter can return a value that the setter of the same property doesn't accept."
                },
            )
            .detail(
                setter_type.range(),
                markup! { "The setter accepts this type." },
            )
            .note(markup! {
                "Reading the property and writing the same value back, as in "<Emphasis>"box.value = box.value"</Emphasis>", is a type error."
            })
            .note(markup! {
                "Make the setter accept every type that the getter returns, or narrow the getter's return type."
            }),
        )
    }
}

impl AnyGetterMember {
    fn return_type(&self) -> Option<AnyTsType> {
        let annotation = match self {
            Self::JsGetterClassMember(getter) => getter.return_type(),
            Self::TsGetterSignatureClassMember(getter) => getter.return_type(),
            Self::TsGetterSignatureTypeMember(getter) => getter.type_annotation(),
        }?;
        annotation.ty().ok()
    }
}

/// Returns the parameter type of the first setter in `members` whose name has
/// the key `key` and that has the same `static` modifier as `is_static`.
///
/// Returns `None` when there is no such setter or its parameter has no type.
fn find_class_setter_type(
    members: &JsClassMemberList,
    key: &(ClassMemberName, bool),
    is_static: bool,
) -> Option<AnyTsType> {
    let parameter = members.iter().find_map(|member| {
        let (setter_name, setter_is_static, parameter) = match member {
            AnyJsClassMember::JsSetterClassMember(setter) => (
                setter.name(),
                setter
                    .modifiers()
                    .iter()
                    .any(|modifier| modifier.as_js_static_modifier().is_some()),
                setter.parameter(),
            ),
            AnyJsClassMember::TsSetterSignatureClassMember(setter) => (
                setter.name(),
                setter
                    .modifiers()
                    .iter()
                    .any(|modifier| modifier.as_js_static_modifier().is_some()),
                setter.parameter(),
            ),
            _ => return None,
        };
        (setter_is_static == is_static && class_member_key(&setter_name.ok()?)? == *key)
            .then_some(parameter)
    })?;
    parameter_type(&parameter.ok()?)
}

/// Returns the parameter type of the first setter in `members` whose name has
/// the key `key`.
///
/// Returns `None` when there is no such setter or its parameter has no type.
fn find_type_member_setter_type(
    members: &TsTypeMemberList,
    key: &(TokenText, bool),
) -> Option<AnyTsType> {
    let parameter = members.iter().find_map(|member| {
        let setter = member.as_ts_setter_signature_type_member()?;
        (type_member_key(&setter.name().ok()?)? == *key).then(|| setter.parameter())
    })?;
    parameter_type(&parameter.ok()?)
}

/// Returns the name of a class member without quotes, and whether it's written
/// as a number or a bigint.
///
/// Two names with the same key refer to the same property. The reverse isn't
/// always true: `1` and `"1"` are the same property but have different keys.
/// A number and a string with the same text can be different properties, such
/// as `1.0`, which is the property `"1"`, and `"1.0"`.
fn class_member_key(name: &AnyJsClassMemberName) -> Option<(ClassMemberName, bool)> {
    let is_numeric = match name {
        AnyJsClassMemberName::JsLiteralMemberName(name) => is_numeric_literal_name(name),
        AnyJsClassMemberName::JsComputedMemberName(name) => is_numeric_computed_name(name),
        _ => false,
    };
    Some((name.name()?, is_numeric))
}

/// Returns the name of an interface or object type member without quotes, and
/// whether it's written as a number or a bigint.
///
/// Keys compare in the same way as the keys from [`class_member_key`].
fn type_member_key(name: &AnyJsObjectMemberName) -> Option<(TokenText, bool)> {
    let is_numeric = match name {
        AnyJsObjectMemberName::JsLiteralMemberName(name) => is_numeric_literal_name(name),
        AnyJsObjectMemberName::JsComputedMemberName(name) => is_numeric_computed_name(name),
        AnyJsObjectMemberName::JsMetavariable(_) => false,
    };
    Some((name.name()?, is_numeric))
}

fn is_numeric_literal_name(name: &JsLiteralMemberName) -> bool {
    name.value()
        .is_ok_and(|token| NUMERIC_LITERAL_KINDS.contains(token.kind()))
}

fn is_numeric_computed_name(name: &JsComputedMemberName) -> bool {
    name.expression()
        .ok()
        .and_then(|expression| {
            expression
                .omit_parentheses()
                .as_any_js_literal_expression()?
                .value_token()
                .ok()
        })
        .is_some_and(|token| NUMERIC_LITERAL_KINDS.contains(token.kind()))
}

fn parameter_type(parameter: &AnyJsFormalParameter) -> Option<AnyTsType> {
    parameter
        .as_js_formal_parameter()?
        .type_annotation()?
        .ty()
        .ok()
}

/// Returns `true` if some type in `source` is rejected by every type in `target`.
///
/// A union is assignable to another type only when each of its members is, so a
/// single rejected member proves that the source isn't assignable. A comparison
/// that can't be decided never counts as a rejection.
fn has_rejected_type(source: &[PlainType], target: &[PlainType]) -> bool {
    source.iter().any(|source| {
        target
            .iter()
            .all(|target| source.is_assignable_to(target) == Some(false))
    })
}

/// A type that can be compared with another without looking up any declaration.
enum PlainType {
    Any,
    Unknown,
    Never,
    /// The `object` type, which accepts any value that isn't a primitive.
    Object,
    Void,
    Undefined,
    Null,
    Symbol,
    String,
    Number,
    Bigint,
    /// The `true` or `false` type. The `boolean` type is read as `true | false`.
    Boolean(bool),
    /// A string literal type, with its quotes.
    StringLiteral(JsSyntaxToken),
    NumberLiteral(f64),
    /// A bigint literal type, with whether it's preceded by `-`.
    BigintLiteral(bool, JsSyntaxToken),
}

impl PlainType {
    /// Returns the members of `ty`, with nested unions and parentheses removed.
    ///
    /// Returns `None` when any member isn't a plain type, such as a type reference
    /// or an object type.
    fn collect(ty: AnyTsType) -> Option<Vec<Self>> {
        let mut types = Vec::new();
        let mut stack = vec![ty];
        while let Some(ty) = stack.pop() {
            let plain = match ty {
                AnyTsType::TsParenthesizedType(parenthesized) => {
                    stack.push(parenthesized.ty().ok()?);
                    continue;
                }
                AnyTsType::TsUnionType(union) => {
                    for variant in union.types().iter() {
                        stack.push(variant.ok()?);
                    }
                    continue;
                }
                AnyTsType::TsAnyType(_) => Self::Any,
                AnyTsType::TsUnknownType(_) => Self::Unknown,
                AnyTsType::TsNeverType(_) => Self::Never,
                AnyTsType::TsNonPrimitiveType(_) => Self::Object,
                AnyTsType::TsVoidType(_) => Self::Void,
                AnyTsType::TsUndefinedType(_) => Self::Undefined,
                AnyTsType::TsNullLiteralType(_) => Self::Null,
                AnyTsType::TsSymbolType(_) => Self::Symbol,
                AnyTsType::TsStringType(_) => Self::String,
                AnyTsType::TsNumberType(_) => Self::Number,
                AnyTsType::TsBigintType(_) => Self::Bigint,
                AnyTsType::TsBooleanType(_) => {
                    types.push(Self::Boolean(true));
                    Self::Boolean(false)
                }
                AnyTsType::TsBooleanLiteralType(literal) => {
                    Self::Boolean(literal.literal().ok()?.text_trimmed() == "true")
                }
                AnyTsType::TsStringLiteralType(literal) => {
                    Self::StringLiteral(literal.literal_token().ok()?)
                }
                AnyTsType::TsNumberLiteralType(literal) => {
                    let value = parse_js_number_with_single_rounding(
                        literal.literal_token().ok()?.text_trimmed(),
                    )?;
                    Self::NumberLiteral(if literal.minus_token().is_some() {
                        -value
                    } else {
                        value
                    })
                }
                AnyTsType::TsBigintLiteralType(literal) => Self::BigintLiteral(
                    literal.minus_token().is_some(),
                    literal.literal_token().ok()?,
                ),
                _ => return None,
            };
            types.push(plain);
        }
        Some(types)
    }

    /// Returns whether a value of type `self` can be used where `target` is expected.
    ///
    /// Returns `None` when the answer depends on reading escape sequences in string
    /// literals, or on a bigint literal that can't be read.
    fn is_assignable_to(&self, target: &Self) -> Option<bool> {
        Some(match (self, target) {
            (Self::Never, _) | (_, Self::Any | Self::Unknown) => true,
            (Self::Any, Self::Never) => false,
            (Self::Any, _) => true,
            (Self::String | Self::StringLiteral(_), Self::String)
            | (Self::Number | Self::NumberLiteral(_), Self::Number)
            | (Self::Bigint | Self::BigintLiteral(..), Self::Bigint)
            | (Self::Undefined, Self::Undefined | Self::Void)
            | (Self::Void, Self::Void)
            | (Self::Null, Self::Null)
            | (Self::Symbol, Self::Symbol)
            | (Self::Object, Self::Object) => true,
            (Self::Boolean(source), Self::Boolean(target)) => source == target,
            (Self::NumberLiteral(source), Self::NumberLiteral(target)) => source == target,
            (
                Self::BigintLiteral(source_is_negative, source),
                Self::BigintLiteral(target_is_negative, target),
            ) => {
                let source = canonicalize_js_bigint_literal(source.text_trimmed())?;
                let target = canonicalize_js_bigint_literal(target.text_trimmed())?;
                // `-0n` and `0n` are the same value.
                source == target && (source_is_negative == target_is_negative || source == "0n")
            }
            (Self::StringLiteral(source), Self::StringLiteral(target)) => {
                let source = inner_string_text(source);
                let target = inner_string_text(target);
                if source.text() == target.text() {
                    true
                } else if source.text().contains('\\') || target.text().contains('\\') {
                    // `"\x61"` and `"a"` are the same string written differently.
                    return None;
                } else {
                    false
                }
            }
            _ => false,
        })
    }
}

const NUMERIC_LITERAL_KINDS: TokenSet<JsSyntaxKind> = token_set![
    JsSyntaxKind::JS_NUMBER_LITERAL,
    JsSyntaxKind::JS_BIGINT_LITERAL
];
