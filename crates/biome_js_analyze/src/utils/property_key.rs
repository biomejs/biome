use biome_js_syntax::numbers::{
    canonicalize_js_bigint_literal, parse_js_number_with_single_rounding,
};
use biome_js_syntax::{JsSyntaxKind, JsSyntaxToken, inner_string_text};
use biome_parser::{TokenSet, token_set};
use biome_rowan::Text;

/// Returns the property key that the member name in `token` produces at runtime.
///
/// JavaScript converts numeric member names to strings, so `1`, `0x1`, `1.0`, `1n`, and
/// `"1"` all name the property `"1"`. In contrast, `"0x1"` names the property `"0x1"`.
///
/// Escape sequences in strings and identifiers aren't decoded.
pub(crate) fn property_key(token: &JsSyntaxToken) -> Text {
    numeric_property_key(token).unwrap_or_else(|| inner_string_text(token).into())
}

/// Returns the property key of a numeric member name,
/// or `None` if `token` isn't a valid number or bigint. Legacy octal literals that don't
/// fit in 128 bits also return `None`.
fn numeric_property_key(token: &JsSyntaxToken) -> Option<Text> {
    let text = token.text_trimmed();
    if !NUMERIC_LITERALS.contains(token.kind()) {
        return None;
    }
    // The kind can't tell numbers and bigints apart, because a bigint that is a literal
    // member name, such as `1n` in `{ 1n: 0 }`, is a `JS_NUMBER_LITERAL`.
    if text.ends_with('n') {
        let bigint = canonicalize_js_bigint_literal(text)?;
        return Some(bigint.strip_suffix('n')?.to_string().into());
    }
    let value = parse_js_number_with_single_rounding(text).or_else(|| {
        // Literals that aren't decimal and don't fit in 128 bits must be converted to exact
        // decimal digits first. Rounding more than once can produce the key of another number.
        let bigint = format!("{text}n");
        let bigint = canonicalize_js_bigint_literal(&bigint)?;
        bigint.strip_suffix('n')?.parse().ok()
    })?;
    let mut buffer = ryu_js::Buffer::new();
    let key = buffer.format(value);
    Some(if key == text {
        token.token_text_trimmed().into()
    } else {
        key.to_string().into()
    })
}

const NUMERIC_LITERALS: TokenSet<JsSyntaxKind> = token_set![
    JsSyntaxKind::JS_NUMBER_LITERAL,
    JsSyntaxKind::JS_BIGINT_LITERAL
];
