use crate::parser::CssParser;
use crate::syntax::block::parse_declaration_or_rule_list_block;
use crate::syntax::declaration::{
    complete_declaration_with_semicolon, parse_declaration_important,
};
use crate::syntax::parse_error::scss_only_syntax_error;
use crate::syntax::property::{
    END_OF_PROPERTY_VALUE_COMPONENT_LIST_TOKEN_SET, END_OF_PROPERTY_VALUE_TOKEN_SET,
    parse_generic_property_head, parse_property_value_with_end_set,
};
use crate::syntax::scss::{
    SCSS_NESTING_VALUE_END_SET, complete_empty_scss_expression,
    is_at_scss_interpolated_dashed_identifier, is_at_scss_interpolated_identifier,
    is_at_scss_interpolated_property_name,
};
use crate::syntax::{CssSyntaxFeatures, is_at_dashed_identifier, is_at_identifier, try_parse};
use biome_css_syntax::CssSyntaxKind::{
    CSS_DECLARATION, CSS_DECLARATION_WITH_SEMICOLON, CSS_GENERIC_PROPERTY, SCSS_NESTING_DECLARATION,
};
use biome_css_syntax::{CssSyntaxKind, T};
use biome_parser::prelude::ParsedSyntax;
use biome_parser::prelude::ParsedSyntax::{Absent, Present};
use biome_parser::{Parser, SyntaxFeature};

/// Parses a SCSS nested property declaration block, or falls back to a regular
/// declaration when no block follows.
///
/// Example:
/// ```scss
/// .button {
///   font: {
///     family: sans-serif;
///     size: 12px;
///   }
/// }
/// ```
///
/// Docs: https://sass-lang.com/documentation/style-rules/declarations#nested-properties
#[inline]
pub(crate) fn parse_scss_nesting_declaration(p: &mut CssParser) -> ParsedSyntax {
    if !is_at_scss_nesting_declaration(p) {
        return Absent;
    }

    let Some((syntax, _)) =
        parse_scss_nesting_declaration_candidate(p, SelectorLikeBlockPolicy::Allow)
    else {
        return Absent;
    };

    syntax
}

#[inline]
pub(crate) fn is_at_scss_nesting_declaration(p: &mut CssParser) -> bool {
    if p.at(T![composes]) {
        return false;
    }

    // The colon after an interpolated dashed name is not available through
    // fixed lookahead, so parse its declaration prefix speculatively.
    if is_at_scss_interpolated_dashed_identifier(p) {
        return true;
    }

    if is_at_dashed_identifier(p) {
        return false;
    }

    is_at_scss_interpolated_property_name(p) || (is_at_identifier(p) && p.nth_at(1, T![:]))
}

/// Controls whether a source-tight selector-like candidate may parse its
/// following block before the caller decides its final classification.
#[derive(Clone, Copy)]
enum SelectorLikeBlockPolicy {
    /// Allow the candidate to complete as nested-property syntax when a block follows.
    Allow,
    /// Reject the candidate before its block so an enclosing speculative parse
    /// can rewind and retry the construct as a nested qualified rule.
    Reject,
}

/// Parses a SCSS nested-property/declaration candidate.
///
/// A nested property may have a value before its block, so the block is only
/// known after the shared property parser has read `name: value`.
///
/// With [`SelectorLikeBlockPolicy::Reject`], this returns `None` after
/// abandoning a parsed source-tight selector-like prefix and value immediately
/// before `{`. That policy must only be used inside `try_parse`, which rewinds
/// the consumed parser context and token-source state.
#[inline]
fn parse_scss_nesting_declaration_candidate(
    p: &mut CssParser,
    selector_like_block_policy: SelectorLikeBlockPolicy,
) -> Option<(ParsedSyntax, bool)> {
    if !is_at_scss_nesting_declaration(p) {
        return None;
    }

    let m = p.start();
    let Some(head) = parse_generic_property_head(p) else {
        m.abandon(p);
        return None;
    };

    let could_be_selector = !p.has_preceding_whitespace()
        && (is_at_identifier(p) || is_at_scss_interpolated_identifier(p) || p.at(T![:]));

    if head.has_raw_value() {
        parse_property_value_with_end_set(
            p,
            head,
            END_OF_PROPERTY_VALUE_COMPONENT_LIST_TOKEN_SET,
            END_OF_PROPERTY_VALUE_TOKEN_SET,
        );
    } else if p.at(T!['{']) {
        complete_empty_scss_expression(p);
    } else {
        parse_property_value_with_end_set(
            p,
            head,
            SCSS_NESTING_VALUE_END_SET,
            END_OF_PROPERTY_VALUE_TOKEN_SET,
        );
    }

    if head.has_raw_value() || !p.at(T!['{']) {
        let property = m.complete(p, CSS_GENERIC_PROPERTY);
        let declaration = property.precede(p);
        parse_declaration_important(p).ok();
        let declaration = declaration.complete(p, CSS_DECLARATION);
        let declaration = complete_declaration_with_semicolon(p, declaration);
        return Some((Present(declaration), could_be_selector));
    }

    if could_be_selector && matches!(selector_like_block_policy, SelectorLikeBlockPolicy::Reject) {
        m.abandon(p);
        return None;
    }

    parse_declaration_or_rule_list_block(p);
    Some((
        Present(m.complete(p, SCSS_NESTING_DECLARATION)),
        could_be_selector,
    ))
}

/// Speculatively parses a SCSS nested-property/declaration candidate and keeps
/// it only if the result is unambiguously declaration-like for the caller's
/// statement boundary.
///
/// Callers use this to prefer declaration parsing for Sass-compatible forms
/// such as `font: bold;` or `font: { ... }`, while still rewinding for selector
/// syntax like `font:bold { ... }`.
///
/// Example:
/// ```scss
/// .button {
///   font:bold { color: red; }
///   font: bold;
/// }
/// ```
///
/// Docs: https://sass-lang.com/documentation/style-rules/declarations#nested-properties
#[inline]
pub(crate) fn try_parse_scss_nesting_declaration(
    p: &mut CssParser,
    end_kind: CssSyntaxKind,
) -> Result<ParsedSyntax, ()> {
    try_parse(p, |p| {
        if !is_at_scss_nesting_declaration(p) {
            return Err(());
        }

        let Some((syntax, could_be_selector)) =
            parse_scss_nesting_declaration_candidate(p, SelectorLikeBlockPolicy::Reject)
        else {
            return Err(());
        };

        match syntax.kind(p) {
            Some(SCSS_NESTING_DECLARATION) if !could_be_selector => Ok(syntax),
            Some(CSS_DECLARATION_WITH_SEMICOLON)
                if matches!(p.last(), Some(T![;])) || p.at(end_kind) =>
            {
                Ok(syntax)
            }
            _ => Err(()),
        }
    })
}

/// Parses only the SCSS nested-property block form, rewinding for regular
/// declarations that share the same `name:` prefix.
#[inline]
fn try_parse_scss_nested_property_declaration(p: &mut CssParser) -> Result<ParsedSyntax, ()> {
    try_parse(p, |p| {
        let Some((syntax, could_be_selector)) =
            parse_scss_nesting_declaration_candidate(p, SelectorLikeBlockPolicy::Reject)
        else {
            return Err(());
        };

        match syntax.kind(p) {
            Some(SCSS_NESTING_DECLARATION) if !could_be_selector => Ok(syntax),
            _ => Err(()),
        }
    })
}

#[inline]
pub(crate) fn parse_exclusive_scss_nested_property_declaration(
    p: &mut CssParser,
    bogus_kind: CssSyntaxKind,
) -> ParsedSyntax {
    CssSyntaxFeatures::Scss.parse_exclusive_syntax_with_kind(
        p,
        |p| try_parse_scss_nested_property_declaration(p).unwrap_or(Absent),
        |p, marker| scss_only_syntax_error(p, "SCSS nested property declarations", marker.range(p)),
        Some(bogus_kind),
    )
}
