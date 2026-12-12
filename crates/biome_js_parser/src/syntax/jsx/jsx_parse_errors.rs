use crate::JsParser;
use crate::prelude::*;
use biome_js_syntax::TextRange;
use biome_parser::diagnostic::{expected_any, expected_node};

pub(crate) fn jsx_expected_attribute(p: &JsParser, range: TextRange) -> ParseDiagnostic {
    expected_node("JSX attribute", range, p)
}

pub(crate) fn jsx_expected_attribute_value(p: &JsParser, range: TextRange) -> ParseDiagnostic {
    expected_node("JSX attribute value", range, p)
}

pub(crate) fn jsx_expected_children(p: &JsParser, range: TextRange) -> ParseDiagnostic {
    expected_any(&["JSX Expression", "Element", "text"], range, p)
}

/// Reports a closing tag that doesn't match its opening tag at `reported_range`.
///
/// The parser detects the mismatch at the closing tag, so `reported_range` must be
/// inside it: the diagnostic then comes after any diagnostic of the element's children.
/// It must also start after the closing tag's `<`, because [`Parser::error`] drops a
/// diagnostic that starts where the previous one starts, and a child's diagnostic can
/// be reported at that `<`.
///
/// [`Parser::error`]: biome_parser::Parser::error
pub(crate) fn jsx_expected_closing_tag(
    p: &JsParser,
    opening_name: &str,
    opening_range: TextRange,
    closing_range: TextRange,
    reported_range: TextRange,
) -> ParseDiagnostic {
    p.err_builder(
        format!("Expected corresponding JSX closing tag for '{opening_name}'."),
        reported_range,
    )
    .with_detail(opening_range, "Opening tag")
    .with_detail(closing_range, "closing tag")
}
