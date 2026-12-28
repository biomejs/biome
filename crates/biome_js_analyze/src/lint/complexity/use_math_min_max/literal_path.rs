use super::type_resolution::{AccessStep, PathResolver, strip_parens_and_non_null};
use super::{Expr, unwrap_expression};
use crate::utils::property_key::property_key;
use biome_js_semantic::SemanticModel;
use biome_js_syntax::{
    AnyJsArrayElement, AnyJsLiteralExpression, AnyJsMemberExpression, AnyJsObjectMember,
    AnyJsObjectMemberName, JsArrayExpression, JsObjectExpression, JsPropertyObjectMember,
    JsReferenceIdentifier, JsShorthandPropertyObjectMember, JsSyntaxKind, JsSyntaxToken,
    JsUnaryOperator, inner_string_text, static_value::StaticValue, unescape_js_identifier,
    unescape_js_string,
};
use biome_rowan::{AstNode, AstSeparatedList, SyntaxResult};

const OBJECT_PROTOTYPE_KEYS: &[&str] = &[
    "__proto__",
    "__defineGetter__",
    "__defineSetter__",
    "__lookupGetter__",
    "__lookupSetter__",
    "constructor",
    "hasOwnProperty",
    "isPrototypeOf",
    "propertyIsEnumerable",
    "toLocaleString",
    "toString",
    "valueOf",
];

pub(super) enum MemberBase {
    OptionalChain,
    Chain(Expr, Vec<AccessStep>),
}

pub(super) enum LiteralLeaf {
    Expr(Expr),
    Shorthand(JsReferenceIdentifier),
}

pub(super) enum LiteralLookup {
    Found(LiteralLeaf, usize),
    DefaultProtected,
    NotContainer,
    Unsafe,
}

enum StepLiteral {
    Next(LiteralLeaf),
    Terminal(LiteralLookup),
}

enum ObjectPropLookup {
    Found(LiteralLeaf),
    Absent,
    Opaque,
}

impl PathResolver<'_> {
    /// Walks nested object and array literal initializers under the per-query member-scan budget.
    pub(super) fn resolve_literal_path(&self, expr: &Expr, path: &[AccessStep]) -> LiteralLookup {
        if path.is_empty() {
            return LiteralLookup::Found(LiteralLeaf::Expr(expr.clone()), 0);
        }
        let mut cur = LiteralLeaf::Expr(expr.clone());
        for (idx, step) in path.iter().enumerate() {
            let LiteralLeaf::Expr(e) = cur else {
                return LiteralLookup::Found(cur, idx);
            };
            match self.step_into_literal((e, idx), step) {
                StepLiteral::Next(next) => cur = next,
                StepLiteral::Terminal(done) => return done,
            }
        }
        LiteralLookup::Found(cur, path.len())
    }

    fn step_into_literal(&self, state: (Expr, usize), step: &AccessStep) -> StepLiteral {
        let (expr, idx) = state;
        match expr.clone().omit_parentheses() {
            Expr::JsObjectExpression(o) => {
                map_member_lookup(self.find_object_prop(&o, &step.as_property_name()), step)
            }
            Expr::JsArrayExpression(a) => map_member_lookup(self.find_array_elem(&a, step), step),
            _ if idx == 0 => StepLiteral::Terminal(LiteralLookup::NotContainer),
            _ => StepLiteral::Terminal(LiteralLookup::Found(LiteralLeaf::Expr(expr), idx)),
        }
    }

    fn find_object_prop(&self, object: &JsObjectExpression, key: &str) -> ObjectPropLookup {
        let mut members = Vec::new();
        for item in object.members().iter() {
            if !self.consume_member_step() {
                return ObjectPropLookup::Opaque;
            }
            members.push(item);
        }
        for item in members.into_iter().rev() {
            let Ok(m) = item else {
                return ObjectPropLookup::Opaque;
            };
            match self.inspect_object_member(m, key) {
                ObjectPropLookup::Absent => {}
                hit => return hit,
            }
        }
        ObjectPropLookup::Absent
    }

    fn inspect_object_member(&self, member: AnyJsObjectMember, key: &str) -> ObjectPropLookup {
        use AnyJsObjectMember as M;
        match member {
            M::JsPropertyObjectMember(p) => inspect_data_property(&p, key),
            M::JsShorthandPropertyObjectMember(s) => inspect_shorthand_member(&s, key),
            M::JsSpread(sp) => sp
                .argument()
                .ok()
                .and_then(|a| a.omit_parentheses().as_js_object_expression().cloned())
                .map_or(ObjectPropLookup::Opaque, |inner| {
                    self.find_object_prop(&inner, key)
                }),
            other => inspect_callable_object_member(other, key),
        }
    }

    fn find_array_elem(&self, array: &JsArrayExpression, step: &AccessStep) -> ObjectPropLookup {
        use ObjectPropLookup as L;
        let Some(index) = step.as_index() else {
            return L::Opaque;
        };
        for (idx, item) in array.elements().iter().enumerate() {
            if !self.consume_member_step() {
                return L::Opaque;
            }
            let Ok(el) = item else {
                return L::Opaque;
            };
            if matches!(el, AnyJsArrayElement::JsSpread(_)) {
                return L::Opaque;
            }
            if idx == index {
                return el
                    .as_any_js_expression()
                    .cloned()
                    .map_or(L::Absent, |e| L::Found(LiteralLeaf::Expr(e)));
            }
        }
        L::Absent
    }
}

pub(super) fn peel_member_chain(expr: &Expr, model: &SemanticModel) -> Option<MemberBase> {
    let mut cur = unwrap_expression(expr.clone(), Some(model))?;
    let mut steps = Vec::new();
    while let Some(m) =
        AnyJsMemberExpression::cast(strip_parens_and_non_null(cur.clone()).into_syntax())
    {
        if m.is_optional_chain() {
            return Some(MemberBase::OptionalChain);
        }
        steps.push(extract_member_step(&m)?);
        cur = strip_parens_and_non_null(m.object().ok()?);
    }
    steps.reverse();
    Some(MemberBase::Chain(cur, steps))
}

fn extract_member_step(member: &AnyJsMemberExpression) -> Option<AccessStep> {
    if let Some(static_mem) = member.as_js_static_member_expression() {
        let tok = static_mem.member().ok()?.as_js_name()?.value_token().ok()?;
        let key = unescape_js_identifier(tok.text_trimmed()).into_owned();
        return Some(AccessStep::Prop(key, false));
    }
    if let Some(val) = member.member_name() {
        let key = match val {
            StaticValue::String(tok) => unescape_js_string(inner_string_text(&tok)).to_string(),
            other => other.text().to_string(),
        };
        return Some(AccessStep::Prop(key, false));
    }
    extract_computed_numeric_key(member).map(|k| AccessStep::Prop(k, false))
}

fn extract_computed_numeric_key(member: &AnyJsMemberExpression) -> Option<String> {
    let c = member.as_js_computed_member_expression()?;
    let mem = c.member().ok()?.omit_parentheses();
    if let Some(lit) = mem.as_any_js_literal_expression() {
        if matches!(
            lit,
            AnyJsLiteralExpression::JsNumberLiteralExpression(_)
                | AnyJsLiteralExpression::JsBigintLiteralExpression(_)
        ) {
            return Some(property_key(&lit.value_token().ok()?).to_string());
        }
    }
    extract_signed_number_key(&mem)
}

fn extract_signed_number_key(expr: &Expr) -> Option<String> {
    let unary = expr.as_js_unary_expression()?;
    let op = unary.operator().ok()?;
    if !matches!(op, JsUnaryOperator::Plus | JsUnaryOperator::Minus) {
        return None;
    }
    let arg = unary.argument().ok()?.omit_parentheses();
    let lit = arg.as_any_js_literal_expression()?;
    let is_num = match lit {
        AnyJsLiteralExpression::JsNumberLiteralExpression(_) => true,
        AnyJsLiteralExpression::JsBigintLiteralExpression(_) => op == JsUnaryOperator::Minus,
        _ => false,
    };
    if !is_num {
        return None;
    }
    let mag = property_key(&lit.value_token().ok()?);
    let keep_unsigned = op == JsUnaryOperator::Plus || matches!(mag.text(), "0" | "NaN");
    if keep_unsigned {
        return Some(mag.to_string());
    }
    Some(format!("-{mag}"))
}

/// Normalizes static, string, numeric, and constant-computed property names into canonical
/// ECMAScript property keys, decoding Unicode/hex escapes and formatting numbers via `ryu_js`.
pub(super) fn canonical_member_key(name: &AnyJsObjectMemberName) -> Option<String> {
    if let Some(tok) = name.name_token() {
        let is_computed = matches!(name, AnyJsObjectMemberName::JsComputedMemberName(_));
        return Some(decode_member_name_token(&tok, is_computed));
    }
    let AnyJsObjectMemberName::JsComputedMemberName(c) = name else {
        return None;
    };
    extract_signed_number_key(&c.expression().ok()?.omit_parentheses())
}

fn decode_member_name_token(token: &JsSyntaxToken, is_computed: bool) -> String {
    use JsSyntaxKind as K;
    match token.kind() {
        K::JS_NUMBER_LITERAL | K::JS_BIGINT_LITERAL => property_key(token).to_string(),
        K::JS_STRING_LITERAL | K::JSX_STRING_LITERAL => {
            unescape_js_string(inner_string_text(token)).to_string()
        }
        _ if is_computed => unescape_js_string(inner_string_text(token)).to_string(),
        _ => unescape_js_identifier(token.text_trimmed()).into_owned(),
    }
}

fn inspect_data_property(prop: &JsPropertyObjectMember, key: &str) -> ObjectPropLookup {
    let Ok(name) = prop.name() else {
        return ObjectPropLookup::Opaque;
    };
    let Some(k) = canonical_member_key(&name) else {
        return ObjectPropLookup::Opaque;
    };
    if is_prototype_setter(&name, &k) {
        return ObjectPropLookup::Opaque;
    }
    if k != key {
        return ObjectPropLookup::Absent;
    }
    prop.value().ok().map_or(ObjectPropLookup::Opaque, |v| {
        ObjectPropLookup::Found(LiteralLeaf::Expr(v))
    })
}

fn is_prototype_setter(name: &AnyJsObjectMemberName, canonical_key: &str) -> bool {
    if !matches!(name, AnyJsObjectMemberName::JsLiteralMemberName(_)) {
        return false;
    }
    canonical_key == "__proto__" || canonical_key.contains('\\')
}

fn map_member_lookup(lookup: ObjectPropLookup, step: &AccessStep) -> StepLiteral {
    let key = step.as_property_name();
    let is_proto = key.contains('\\') || OBJECT_PROTOTYPE_KEYS.contains(&key.as_ref());
    match lookup {
        ObjectPropLookup::Found(leaf) => StepLiteral::Next(leaf),
        ObjectPropLookup::Absent if step.has_default() && !is_proto => {
            StepLiteral::Terminal(LiteralLookup::DefaultProtected)
        }
        ObjectPropLookup::Absent | ObjectPropLookup::Opaque => {
            StepLiteral::Terminal(LiteralLookup::Unsafe)
        }
    }
}

fn inspect_shorthand_member(
    shorthand: &JsShorthandPropertyObjectMember,
    key: &str,
) -> ObjectPropLookup {
    let Ok(id) = shorthand.name() else {
        return ObjectPropLookup::Opaque;
    };
    let hit = id
        .value_token()
        .ok()
        .is_some_and(|t| unescape_js_identifier(t.text_trimmed()) == key);
    if hit {
        ObjectPropLookup::Found(LiteralLeaf::Shorthand(id))
    } else {
        ObjectPropLookup::Absent
    }
}

fn inspect_callable_object_member(member: AnyJsObjectMember, key: &str) -> ObjectPropLookup {
    use AnyJsObjectMember as M;
    let check = |name: SyntaxResult<AnyJsObjectMemberName>| {
        name.ok()
            .and_then(|n| canonical_member_key(&n))
            .is_none_or(|k| k == key)
    };
    let hits = match member {
        M::JsGetterObjectMember(m) => check(m.name()),
        M::JsSetterObjectMember(m) => check(m.name()),
        M::JsMethodObjectMember(m) => check(m.name()),
        _ => true,
    };
    if hits {
        ObjectPropLookup::Opaque
    } else {
        ObjectPropLookup::Absent
    }
}
