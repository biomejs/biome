use super::type_resolution::{AccessStep, PathResolver, strip_parens_and_non_null};
use super::{Expr, unwrap_expression};
use crate::utils::property_key::property_key;
use biome_js_semantic::SemanticModel;
use biome_js_syntax::{
    AnyJsArrayElement, AnyJsLiteralExpression, AnyJsMemberExpression, AnyJsObjectMember,
    AnyJsObjectMemberName, AnyJsTemplateElement, JsArrayExpression, JsObjectExpression,
    JsPropertyObjectMember, JsReferenceIdentifier, JsShorthandPropertyObjectMember, JsSyntaxKind,
    JsSyntaxToken, JsTemplateExpression, JsUnaryOperator, inner_string_text,
};
use biome_rowan::{AstNode, AstNodeList, AstSeparatedList, SyntaxResult};
use std::fmt::Write as _;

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
    Unsupported,
    Chain(Expr, Vec<AccessStep>),
}

enum MemberStep {
    Step(AccessStep),
    Unsupported,
    Dynamic,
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

struct Utf16Decoder<'a> {
    chars: std::str::Chars<'a>,
    allow_octal: bool,
    units: &'a mut Vec<u16>,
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
            return Some(MemberBase::Unsupported);
        }
        match extract_member_step(&m) {
            MemberStep::Step(step) => steps.push(step),
            MemberStep::Unsupported => return Some(MemberBase::Unsupported),
            MemberStep::Dynamic => return None,
        }
        cur = strip_parens_and_non_null(m.object().ok()?);
    }
    steps.reverse();
    Some(MemberBase::Chain(cur, steps))
}

fn prop_member_step(key: String) -> MemberStep {
    MemberStep::Step(AccessStep::Prop(key, false))
}

fn extract_member_step(member: &AnyJsMemberExpression) -> MemberStep {
    if let Some(static_mem) = member.as_js_static_member_expression() {
        let Ok(mem) = static_mem.member() else {
            return MemberStep::Unsupported;
        };
        let Some(js_name) = mem.as_js_name() else {
            return MemberStep::Dynamic;
        };
        return js_name
            .value_token()
            .ok()
            .and_then(|tok| decode_ident_key(tok.text_trimmed()))
            .map_or(MemberStep::Unsupported, prop_member_step);
    }
    let Some(comp) = member.as_js_computed_member_expression() else {
        return MemberStep::Dynamic;
    };
    comp.member()
        .map_or(MemberStep::Unsupported, |e| extract_computed_expr_step(&e))
}

fn extract_computed_expr_step(expr: &Expr) -> MemberStep {
    let clean = expr.clone().omit_parentheses();
    match &clean {
        Expr::AnyJsLiteralExpression(lit) => extract_literal_computed_step(lit),
        Expr::JsTemplateExpression(tpl) => extract_template_computed_step(tpl),
        Expr::JsUnaryExpression(_) => extract_signed_number_step(&clean),
        _ => MemberStep::Dynamic,
    }
}

fn extract_literal_computed_step(lit: &AnyJsLiteralExpression) -> MemberStep {
    use AnyJsLiteralExpression as L;
    match lit {
        L::JsStringLiteralExpression(s) => s
            .value_token()
            .ok()
            .and_then(|t| decode_string_like_token(&t))
            .map_or(MemberStep::Unsupported, prop_member_step),
        L::JsNumberLiteralExpression(n) => n
            .value_token()
            .ok()
            .and_then(|t| canonical_numeric_token(&t))
            .map_or(MemberStep::Unsupported, prop_member_step),
        L::JsBigintLiteralExpression(b) => b
            .value_token()
            .ok()
            .and_then(|t| canonical_numeric_token(&t))
            .map_or(MemberStep::Unsupported, prop_member_step),
        L::JsBooleanLiteralExpression(b) => {
            b.value_token().ok().map_or(MemberStep::Unsupported, |t| {
                prop_member_step(t.text_trimmed().to_string())
            })
        }
        L::JsNullLiteralExpression(_) => prop_member_step("null".to_string()),
        L::JsRegexLiteralExpression(_) => MemberStep::Dynamic,
    }
}

fn extract_template_computed_step(tpl: &JsTemplateExpression) -> MemberStep {
    if tpl.tag().is_some() {
        return MemberStep::Dynamic;
    }
    let mut units = Vec::new();
    for elem in tpl.elements() {
        let AnyJsTemplateElement::JsTemplateChunkElement(chunk) = elem else {
            return MemberStep::Dynamic;
        };
        let Ok(tok) = chunk.template_chunk_token() else {
            return MemberStep::Unsupported;
        };
        let inner = inner_string_text(&tok);
        if decode_raw_units(&mut units, (inner.text(), false)).is_none() {
            return MemberStep::Unsupported;
        }
    }
    prop_member_step(encode_utf16_units(&units))
}

fn canonical_numeric_token(token: &JsSyntaxToken) -> Option<String> {
    let key = property_key(token);
    let text = key.text();
    let unparsed_fallback = text.is_empty()
        || text.ends_with('n')
        || text.contains('_')
        || text
            .as_bytes()
            .get(0..2)
            .is_some_and(|b| b[0] == b'0' && b[1] != b'.');
    (!unparsed_fallback).then(|| text.to_string())
}

fn extract_signed_number_step(expr: &Expr) -> MemberStep {
    let Some(unary) = expr.as_js_unary_expression() else {
        return MemberStep::Dynamic;
    };
    let Ok(op) = unary.operator() else {
        return MemberStep::Unsupported;
    };
    if !matches!(op, JsUnaryOperator::Plus | JsUnaryOperator::Minus) {
        return MemberStep::Dynamic;
    }
    let Ok(arg) = unary.argument() else {
        return MemberStep::Unsupported;
    };
    let Some(lit) = arg
        .omit_parentheses()
        .as_any_js_literal_expression()
        .cloned()
    else {
        return MemberStep::Dynamic;
    };
    if !is_signed_numeric_literal(&lit, op) {
        return MemberStep::Dynamic;
    }
    lit.value_token()
        .ok()
        .and_then(|tok| format_signed_magnitude(&tok, op))
        .map_or(MemberStep::Unsupported, prop_member_step)
}

fn is_signed_numeric_literal(lit: &AnyJsLiteralExpression, op: JsUnaryOperator) -> bool {
    match lit {
        AnyJsLiteralExpression::JsNumberLiteralExpression(_) => true,
        AnyJsLiteralExpression::JsBigintLiteralExpression(_) => op == JsUnaryOperator::Minus,
        _ => false,
    }
}

fn format_signed_magnitude(token: &JsSyntaxToken, op: JsUnaryOperator) -> Option<String> {
    let mag = canonical_numeric_token(token)?;
    let keep_unsigned = op == JsUnaryOperator::Plus || matches!(mag.as_str(), "0" | "NaN");
    if keep_unsigned {
        return Some(mag);
    }
    Some(format!("-{mag}"))
}

/// Normalizes static, string, numeric, and constant-computed property names into canonical
/// UTF-16-preserving property keys without panicking on legacy octal or lone surrogate escapes.
pub(super) fn canonical_member_key(name: &AnyJsObjectMemberName) -> Option<String> {
    match name {
        AnyJsObjectMemberName::JsLiteralMemberName(lit) => {
            decode_literal_member_token(&lit.value().ok()?)
        }
        AnyJsObjectMemberName::JsComputedMemberName(comp) => {
            match extract_computed_expr_step(&comp.expression().ok()?) {
                MemberStep::Step(AccessStep::Prop(k, _)) => Some(k),
                _ => None,
            }
        }
        AnyJsObjectMemberName::JsMetavariable(_) => None,
    }
}

fn decode_literal_member_token(token: &JsSyntaxToken) -> Option<String> {
    use JsSyntaxKind as K;
    match token.kind() {
        K::JS_NUMBER_LITERAL | K::JS_BIGINT_LITERAL => canonical_numeric_token(token),
        K::JS_STRING_LITERAL | K::JSX_STRING_LITERAL => decode_string_like_token(token),
        _ => decode_ident_key(token.text_trimmed()),
    }
}

/// Decodes identifier `\uXXXX` and `\u{...}` escapes into Unicode scalar values without panicking.
pub(super) fn decode_ident_key(raw: &str) -> Option<String> {
    if !raw.contains(['\\', '\u{FFFD}']) {
        return Some(raw.to_string());
    }
    let mut chars = raw.chars();
    let mut units = Vec::with_capacity(raw.len());
    let mut buf = [0u16; 2];
    while let Some(ch) = chars.next() {
        let decoded = if ch == '\\' {
            if chars.next() != Some('u') {
                return None;
            }
            read_ident_unicode_scalar(&mut chars)?
        } else {
            ch
        };
        units.extend_from_slice(decoded.encode_utf16(&mut buf));
    }
    Some(encode_utf16_units(&units))
}

fn read_ident_unicode_scalar(chars: &mut std::str::Chars<'_>) -> Option<char> {
    let code = if chars.as_str().starts_with('{') {
        chars.next();
        read_braced_hex(chars)?
    } else {
        u32::from(read_fixed_hex(chars, 4)?)
    };
    char::from_u32(code)
}

fn decode_string_like_token(token: &JsSyntaxToken) -> Option<String> {
    let allow_octal = matches!(
        token.kind(),
        JsSyntaxKind::JS_STRING_LITERAL | JsSyntaxKind::JSX_STRING_LITERAL
    );
    let inner = inner_string_text(token);
    let raw = inner.text();
    if !raw.contains(['\\', '\r', '\u{FFFD}']) {
        return Some(raw.to_string());
    }
    let mut units = Vec::with_capacity(raw.len());
    decode_raw_units(&mut units, (raw, allow_octal))?;
    Some(encode_utf16_units(&units))
}

fn decode_raw_units(units: &mut Vec<u16>, input: (&str, bool)) -> Option<()> {
    let (raw, allow_octal) = input;
    let mut dec = Utf16Decoder {
        chars: raw.chars(),
        allow_octal,
        units,
    };
    dec.decode_all()
}

impl Utf16Decoder<'_> {
    fn decode_all(&mut self) -> Option<()> {
        let mut buf = [0u16; 2];
        while let Some(ch) = self.chars.next() {
            match ch {
                '\\' => self.decode_escape()?,
                '\r' if !self.allow_octal => {
                    self.consume_if_char('\n');
                    self.units.push(0x000A);
                }
                other => self.units.extend_from_slice(other.encode_utf16(&mut buf)),
            }
        }
        Some(())
    }

    fn decode_escape(&mut self) -> Option<()> {
        let esc = self.chars.next()?;
        match esc {
            '\r' => {
                self.consume_if_char('\n');
            }
            '\n' | '\u{2028}' | '\u{2029}' => {}
            'b' => self.units.push(0x0008),
            't' => self.units.push(0x0009),
            'n' => self.units.push(0x000A),
            'v' => self.units.push(0x000B),
            'f' => self.units.push(0x000C),
            'r' => self.units.push(0x000D),
            'x' => self.units.push(read_fixed_hex(&mut self.chars, 2)?),
            'u' => self.decode_unicode_escape()?,
            '0'..='7' => self.decode_octal_escape(esc)?,
            '8' | '9' if !self.allow_octal => return None,
            other => {
                let mut buf = [0u16; 2];
                self.units.extend_from_slice(other.encode_utf16(&mut buf));
            }
        }
        Some(())
    }

    fn decode_unicode_escape(&mut self) -> Option<()> {
        if self.consume_if_char('{') {
            let cp = read_braced_hex(&mut self.chars)?;
            push_code_point_utf16(&mut self.units, cp)?;
            return Some(());
        }
        self.units.push(read_fixed_hex(&mut self.chars, 4)?);
        Some(())
    }

    fn decode_octal_escape(&mut self, first: char) -> Option<()> {
        if !self.allow_octal {
            let followed_by_digit = self
                .chars
                .as_str()
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_digit());
            if first == '0' && !followed_by_digit {
                self.units.push(0);
                return Some(());
            }
            return None;
        }
        let max_extra = if first <= '3' { 2 } else { 1 };
        let mut val = (first as u16) - u16::from(b'0');
        for _ in 0..max_extra {
            let Some(d) = self
                .chars
                .as_str()
                .chars()
                .next()
                .filter(|c| ('0'..='7').contains(c))
            else {
                break;
            };
            self.chars.next();
            val = val * 8 + ((d as u16) - u16::from(b'0'));
        }
        self.units.push(val);
        Some(())
    }

    fn consume_if_char(&mut self, expected: char) -> bool {
        if self.chars.as_str().starts_with(expected) {
            self.chars.next();
            return true;
        }
        false
    }
}

fn read_fixed_hex(chars: &mut std::str::Chars<'_>, count: usize) -> Option<u16> {
    let mut val = 0u16;
    for _ in 0..count {
        let digit = u16::try_from(chars.next()?.to_digit(16)?).ok()?;
        val = val.checked_mul(16)?.checked_add(digit)?;
    }
    Some(val)
}

fn read_braced_hex(chars: &mut std::str::Chars<'_>) -> Option<u32> {
    let mut val = 0u32;
    let mut saw_digit = false;
    for ch in chars.by_ref() {
        if ch == '}' {
            return saw_digit.then_some(val);
        }
        saw_digit = true;
        val = val.checked_mul(16)?.checked_add(ch.to_digit(16)?)?;
        if val > 0x10_FFFF {
            return None;
        }
    }
    None
}

fn push_code_point_utf16(units: &mut Vec<u16>, cp: u32) -> Option<()> {
    if cp > 0x10_FFFF {
        return None;
    }
    if let Ok(unit) = u16::try_from(cp) {
        units.push(unit);
        return Some(());
    }
    let adjusted = cp - 0x1_0000;
    units.push(0xD800 + u16::try_from(adjusted >> 10).ok()?);
    units.push(0xDC00 + u16::try_from(adjusted & 0x3FF).ok()?);
    Some(())
}

/// Encodes an ECMAScript UTF-16 property key into a unique `String`, keeping ordinary keys
/// human-readable while tagging literal `U+FFFD` and unpaired surrogates without collision.
fn encode_utf16_units(units: &[u16]) -> String {
    let mut out = String::with_capacity(units.len());
    for item in char::decode_utf16(units.iter().copied()) {
        match item {
            Ok('\u{FFFD}') => out.push_str("\u{FFFD}U"),
            Ok(ch) => out.push(ch),
            Err(err) => {
                let _ = write!(out, "\u{FFFD}{:04X}", err.unpaired_surrogate());
            }
        }
    }
    out
}

fn inspect_data_property(prop: &JsPropertyObjectMember, key: &str) -> ObjectPropLookup {
    let Ok(name) = prop.name() else {
        return ObjectPropLookup::Opaque;
    };
    let Some(k) = canonical_member_key(&name) else {
        return ObjectPropLookup::Opaque;
    };
    if matches!(name, AnyJsObjectMemberName::JsLiteralMemberName(_)) && k == "__proto__" {
        return ObjectPropLookup::Opaque;
    }
    if k != key {
        return ObjectPropLookup::Absent;
    }
    prop.value().ok().map_or(ObjectPropLookup::Opaque, |v| {
        ObjectPropLookup::Found(LiteralLeaf::Expr(v))
    })
}

fn map_member_lookup(lookup: ObjectPropLookup, step: &AccessStep) -> StepLiteral {
    let key = step.as_property_name();
    let is_proto = OBJECT_PROTOTYPE_KEYS.contains(&key.as_ref());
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
    let Some(decoded) = id
        .value_token()
        .ok()
        .and_then(|t| decode_ident_key(t.text_trimmed()))
    else {
        return ObjectPropLookup::Opaque;
    };
    if decoded == key {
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
