use super::metavariable::{is_at_metavariable, is_nth_at_metavariable, parse_metavariable};
use crate::JsSyntaxFeature::StrictMode;
use crate::ParsedSyntax::{Absent, Present};
use crate::prelude::*;
use crate::span::Span;
use crate::syntax::class::parse_initializer_clause;
use crate::syntax::expr::{ExpressionContext, is_nth_at_identifier, parse_identifier};
use crate::syntax::js_parse_error::{
    expected_binding, expected_identifier, expected_object_member_name,
};
use crate::syntax::object::{is_at_object_member_name, parse_object_member_name};
use crate::syntax::pattern::{ParseArrayPattern, ParseObjectPattern, ParseWithDefaultPattern};
use crate::{JsParser, ParsedSyntax};
use biome_js_syntax::{JsSyntaxKind::*, *};
use biome_parser::diagnostic::expected_any;
use biome_rowan::SyntaxKind as SyntaxKindTrait;

pub(crate) fn parse_binding_pattern(p: &mut JsParser, context: ExpressionContext) -> ParsedSyntax {
    match p.cur() {
        T!['['] => ArrayBindingPattern.parse_array_pattern(p),
        T!['{'] if context.is_object_expression_allowed() => {
            ObjectBindingPattern.parse_object_pattern(p)
        }
        _ => parse_identifier_binding(p),
    }
}

#[inline]
pub(crate) fn is_at_identifier_binding(p: &mut JsParser) -> bool {
    is_nth_at_identifier_binding(p, 0)
}

#[inline]
pub(crate) fn is_nth_at_identifier_binding(p: &mut JsParser, n: usize) -> bool {
    is_nth_at_identifier(p, n) || is_nth_at_metavariable(p, n)
}

#[inline]
pub(crate) fn parse_binding(p: &mut JsParser) -> ParsedSyntax {
    parse_identifier_binding(p)
}

/// Parses an identifier binding or returns an invalid syntax if the identifier isn't valid in this context.
/// An identifier may not be valid if:
/// * it is named "eval" or "arguments" inside of strict mode
/// * it is named "let" inside of a "let" or "const" declaration
/// * the same identifier is bound multiple times inside of a `let` or const` declaration
/// * it is named "yield" inside of a generator function or in strict mode
/// * it is named "await" inside of an async function
pub(crate) fn parse_identifier_binding(p: &mut JsParser) -> ParsedSyntax {
    if is_at_metavariable(p) {
        return parse_metavariable(p);
    }

    let parsed = parse_identifier(p, JS_IDENTIFIER_BINDING);

    parsed.map(|mut identifier| {
        if identifier.kind(p).is_bogus() {
            return identifier;
        }

        // Early errors compare names without their escapes: `l\u0065t` is the name `let`.
        let identifier_name = unescape_js_identifier(identifier.text(p));

        if StrictMode.is_supported(p) && matches!(identifier_name.as_ref(), "eval" | "arguments") {
            let err = p.err_builder(
                format!(
                    "Illegal use of `{identifier_name}` as an identifier in strict mode"
                ),
                identifier.range(p),
            );
            p.error(err);

            identifier.change_to_bogus(p);
            return identifier;
        }

        if let Some(parent) = p.state().duplicate_binding_parent {
            if identifier_name == "let" {
                let err = p
                    .err_builder(
                        format!(
                        "`let` cannot be declared as a variable name inside of a `{parent}` declaration",

                    ),
                        identifier.range(p),
                    )
                    .with_hint("Rename the let identifier here");

                p.error(err);
                identifier.change_to_bogus(p);
                return identifier;
            }

            if let Some(existing) = p.state().name_map.get(identifier_name.as_ref()) {
                let err = p
                    .err_builder(
                        format!(
                            "Declarations inside of a `{parent}` declaration may not have duplicates"
                        ),
                        identifier.range(p),
                    )
                    .with_detail(
                        identifier.range(p),
                        format!(
                            "a second declaration of `{identifier_name}` is not allowed"
                        ),
                    )
                    .with_detail(
                        *existing,
                        format!("`{identifier_name}` is first declared here"),
                    );
                p.error(err);
                identifier.change_to_bogus(p);
                return identifier;
            }

            let identifier_name = identifier_name.into_owned();
            let identifier_range = identifier.range(p);
            p.state_mut()
                .name_map
                .insert(identifier_name, identifier_range.as_range());
        }

        identifier
    })
}

/// Parses an expression nested in a binding pattern, such as a default value or a computed key.
///
/// The bindings that the expression declares, such as function parameters or declarations in a
/// function body, belong to their own scope. They are excluded from the duplicate-binding check
/// of the enclosing `let`, `const` or `using` declaration, and the names that declaration has
/// recorded so far are restored afterwards.
pub(crate) fn parse_in_binding_pattern_expression<T>(
    p: &mut JsParser,
    parse: impl FnOnce(&mut JsParser) -> T,
) -> T {
    let name_map = std::mem::take(&mut p.state_mut().name_map);
    let duplicate_binding_parent = p.state_mut().duplicate_binding_parent.take();
    let result = parse(p);
    p.state_mut().name_map = name_map;
    p.state_mut().duplicate_binding_parent = duplicate_binding_parent;
    result
}

struct ArrayBindingPatternWithDefault;

impl ParseWithDefaultPattern for ArrayBindingPatternWithDefault {
    #[inline]
    fn pattern_with_default_kind() -> JsSyntaxKind {
        JS_ARRAY_BINDING_PATTERN_ELEMENT
    }

    #[inline]
    fn expected_pattern_error(p: &JsParser, range: TextRange) -> ParseDiagnostic {
        expected_binding(p, range)
    }

    #[inline]
    fn parse_pattern(&self, p: &mut JsParser) -> ParsedSyntax {
        parse_binding_pattern(p, ExpressionContext::default())
    }
}

struct ArrayBindingPattern;

impl ParseArrayPattern<ArrayBindingPatternWithDefault> for ArrayBindingPattern {
    #[inline]
    fn bogus_pattern_kind() -> JsSyntaxKind {
        JS_BOGUS_BINDING
    }

    #[inline]
    fn array_pattern_kind() -> JsSyntaxKind {
        JS_ARRAY_BINDING_PATTERN
    }

    #[inline]
    fn rest_pattern_kind() -> JsSyntaxKind {
        JS_ARRAY_BINDING_PATTERN_REST_ELEMENT
    }

    fn list_kind() -> JsSyntaxKind {
        JS_ARRAY_BINDING_PATTERN_ELEMENT_LIST
    }

    #[inline]
    fn expected_element_error(p: &JsParser, range: TextRange) -> ParseDiagnostic {
        expected_any(
            &[
                "identifier",
                "object pattern",
                "array pattern",
                "rest pattern",
            ],
            range,
            p,
        )
    }

    #[inline]
    fn pattern_with_default(&self) -> ArrayBindingPatternWithDefault {
        ArrayBindingPatternWithDefault
    }
}

struct ObjectBindingPattern;

impl ParseObjectPattern for ObjectBindingPattern {
    #[inline]
    fn bogus_pattern_kind() -> JsSyntaxKind {
        JS_BOGUS_BINDING
    }

    #[inline]
    fn object_pattern_kind() -> JsSyntaxKind {
        JS_OBJECT_BINDING_PATTERN
    }

    fn list_kind() -> JsSyntaxKind {
        JS_OBJECT_BINDING_PATTERN_PROPERTY_LIST
    }

    #[inline]
    fn expected_property_pattern_error(p: &JsParser, range: TextRange) -> ParseDiagnostic {
        expected_any(&["identifier", "member name", "rest pattern"], range, p)
    }

    fn parse_property_pattern(&self, p: &mut JsParser) -> ParsedSyntax {
        if !is_at_object_member_name(p)
            && !is_at_metavariable(p)
            && !p.at_ts(token_set![T![:], T![=]])
        {
            return Absent;
        }

        let m = p.start();

        let kind = if p.at(T![=])
            || ((is_at_identifier_binding(p) || is_at_metavariable(p)) && !p.nth_at(1, T![:]))
        {
            parse_binding(p).or_add_diagnostic(p, expected_identifier);
            JS_OBJECT_BINDING_PATTERN_SHORTHAND_PROPERTY
        } else {
            parse_in_binding_pattern_expression(p, |p| {
                parse_object_member_name(p).or_add_diagnostic(p, expected_object_member_name)
            });
            if p.expect(T![:]) {
                parse_binding_pattern(p, ExpressionContext::default())
                    .or_add_diagnostic(p, expected_binding);
            }
            JS_OBJECT_BINDING_PATTERN_PROPERTY
        };

        parse_in_binding_pattern_expression(p, |p| {
            parse_initializer_clause(p, ExpressionContext::default()).ok()
        });

        Present(m.complete(p, kind))
    }

    fn parse_rest_property_pattern(&self, p: &mut JsParser) -> ParsedSyntax {
        if p.at(T![...]) {
            let m = p.start();
            p.bump(T![...]);

            let inner = parse_binding_pattern(p, ExpressionContext::default())
                .or_add_diagnostic(p, expected_identifier);

            if let Some(mut inner) = inner
                && inner.kind(p) != JS_IDENTIFIER_BINDING
            {
                let inner_range = inner.range(p);
                // Don't add multiple errors
                if inner.kind(p) != JS_BOGUS_BINDING {
                    p.error(p.err_builder("Expected identifier binding", inner_range,).with_hint( "Object rest patterns must bind to an identifier, other patterns are not allowed."));
                }

                inner.change_kind(p, JS_BOGUS_BINDING);
            }

            Present(m.complete(p, JS_OBJECT_BINDING_PATTERN_REST))
        } else {
            Absent
        }
    }
}
