use crate::prelude::*;
pub mod jsx_parse_errors;

use biome_js_syntax::JsSyntaxKind::*;
use biome_js_syntax::jsx_ext::is_void_element;
use biome_parser::diagnostic::expected_token;
use biome_parser::parse_lists::ParseNodeList;
use biome_rowan::TextRange;

use crate::JsSyntaxFeature::{Astro, TypeScript};
use crate::lexer::{JsLexContext, JsReLexContext, JsSyntaxKind, JsxRawTextElement, T};
use crate::syntax::expr::{
    ExpressionContext, is_nth_at_identifier_or_keyword, parse_expression, parse_name,
    parse_template_literal,
};
use crate::syntax::js_parse_error::{expected_expression, expected_identifier};
use crate::syntax::jsx::jsx_parse_errors::{
    jsx_expected_attribute, jsx_expected_attribute_value, jsx_expected_children,
    jsx_expected_closing_tag,
};
use crate::syntax::typescript::TypeContext;
use crate::{Absent, Present};
use crate::{JsParser, ParseRecoveryTokenSet, ParsedSyntax, parser::RecoveryResult};

use super::metavariable::{is_at_metavariable, is_nth_at_metavariable, parse_metavariable};
use super::typescript::parse_ts_type_arguments;

// test jsx jsx_element_on_return
// function f() {
//     return <div></div>
// }

// test jsx jsx_element_on_arrow_function
// const f = () => <div></div>;
// const f = () => (<div></div>);

// test jsx jsx_element_as_statements
// <div />

// test_err js jsx_or_type_assertion
// // SCRIPT
// function f() {
//     let a = <div>a</div>; // JSX
//     let b = <string>b; // type assertion
//     let c = <string>b<a>d; // type assertion
//     let d = <div>a</div>/; // ambiguous: JSX or "type assertion a less than regex /div>/". Probably JSX.
//     let d = <string>a</string>/;
// }

// test jsx jsx_equal_content
// <span></span>;
// <span>=</span>;
pub(crate) fn parse_jsx_tag_expression(p: &mut JsParser) -> ParsedSyntax {
    if !p.at(T![<]) {
        return Absent;
    }

    if !p.nth_at(1, T![>])
        && !is_nth_at_identifier_or_keyword(p, 1)
        && !is_nth_at_metavariable(p, 1)
    {
        return Absent;
    }

    let checkpoint = p.checkpoint();
    let m = p.start();

    // Safety: Safe because `parse_any_jsx_tag only returns Absent if the parser isn't positioned
    // at the `<` token which is tested for at the beginning of the function.
    parse_any_jsx_tag(p, true).unwrap();

    if is_at_astro_adjacent_sibling(p) {
        m.abandon(p);
        p.rewind(checkpoint);
        return parse_astro_implicit_fragment(p);
    }

    Present(m.complete(p, JSX_TAG_EXPRESSION))
}

/// Parses one JSX tag without its children: an opening tag, a closing tag, a
/// self-closing element, or one of the fragment tags.
///
/// MDX keeps the Markdown between an opening and a closing tag outside
/// JavaScript, so each of its tags is parsed on its own.
pub(crate) fn parse_jsx_single_tag(p: &mut JsParser) -> ParsedSyntax {
    if !p.at(T![<]) {
        return Absent;
    }

    if p.nth_at(1, T![/]) {
        let m = p.start();
        p.bump(T![<]);
        p.bump(T![/]);
        let name = parse_jsx_any_element_name(p);
        p.expect(T![>]);
        let kind = if name.is_present() {
            JSX_CLOSING_ELEMENT
        } else {
            JSX_CLOSING_FRAGMENT
        };
        return Present(m.complete(p, kind));
    }

    match parse_any_jsx_opening_tag(p, true) {
        Some(
            OpeningElement::SelfClosing(marker)
            | OpeningElement::Fragment(marker)
            | OpeningElement::Element {
                opening: marker, ..
            },
        ) => Present(marker),
        None => Absent,
    }
}

/// Returns whether an Astro template continues with another JSX tag after a
/// completed one, which Astro reads as an implicit fragment but JSX rejects.
/// Skips any `<!-- -->` comments at the current position first.
#[inline]
fn is_at_astro_adjacent_sibling(p: &mut JsParser) -> bool {
    if !Astro.is_supported(p) {
        return false;
    }
    skip_astro_html_comments(p);
    is_at_jsx_tag_start(p)
}

/// Consumes the `<!-- -->` comments at the current position, re-lexing them into
/// trivia. Astro reads them as trivia, so children may be separated by comments.
#[inline]
pub(crate) fn skip_astro_html_comments(p: &mut JsParser) {
    while p.at(T![<]) {
        let start = p.cur_range().start();
        p.re_lex(JsReLexContext::AstroHtmlComment);
        if p.cur_range().start() == start {
            break;
        }
    }
}

#[inline]
fn is_at_jsx_tag_start(p: &mut JsParser) -> bool {
    p.at(T![<])
        && (p.nth_at(1, T![>])
            || is_nth_at_identifier_or_keyword(p, 1)
            || is_nth_at_metavariable(p, 1))
}

struct AstroImplicitFragmentChildren;

impl ParseNodeList for AstroImplicitFragmentChildren {
    type Kind = JsSyntaxKind;
    type Parser<'source> = JsParser<'source>;
    const LIST_KIND: Self::Kind = JsSyntaxKind::JSX_CHILD_LIST;

    fn parse_element(&mut self, p: &mut JsParser) -> ParsedSyntax {
        parse_any_jsx_tag(p, true)
    }

    fn is_at_list_end(&self, p: &mut JsParser) -> bool {
        skip_astro_html_comments(p);
        !is_at_jsx_tag_start(p)
    }

    fn recover(&mut self, p: &mut JsParser, parsed_element: ParsedSyntax) -> RecoveryResult {
        parsed_element.or_recover_with_token_set(
            p,
            &ParseRecoveryTokenSet::new(JsSyntaxKind::JS_BOGUS, token_set![T![<], T![>]]),
            jsx_expected_children,
        )
    }
}

#[inline]
fn parse_astro_implicit_fragment(p: &mut JsParser) -> ParsedSyntax {
    let m = p.start();
    let fragment = p.start();

    AstroImplicitFragmentChildren.parse_list(p);

    fragment.complete(p, ASTRO_IMPLICIT_FRAGMENT);
    Present(m.complete(p, JSX_TAG_EXPRESSION))
}

// <a ...> or <a ... />
// ^          ^

// test jsx jsx_element_open_close
// function f() {
//     return <div></div>
// }

// test jsx jsx_element_self_close
// function f() {
//     return <div />
// }

// test jsx jsx_closing_token_trivia
// <closing / /* some comment */ >;
// <open><
// /* some comment */ / open>;

// test_err jsx jsx_invalid_text
// <a> test ></a>;
// <b> invalid }</b>;

/// Parses a JSX tag (fragment or element)
///
/// `in_expression` must be `true` if this element is a direct child of the `JsxElementExpression` (root of an expression).
/// It should be false when parsing any child node.
fn parse_any_jsx_tag(p: &mut JsParser, in_expression: bool) -> ParsedSyntax {
    match parse_any_jsx_opening_tag(p, in_expression) {
        Some(OpeningElement::SelfClosing(marker)) => Present(marker),
        Some(OpeningElement::Fragment(fragment_opening)) => {
            let opening_range = fragment_opening.range(p);
            let fragment = fragment_opening.precede(p);
            parse_jsx_children(p);
            expect_closing_fragment(p, in_expression, opening_range);
            Present(fragment.complete(p, JSX_FRAGMENT))
        }
        Some(OpeningElement::Element {
            name,
            opening,
            raw_text,
        }) => {
            let opening_range = opening.range(p);
            let element = opening.precede(p);

            match raw_text {
                Some(_) => parse_jsx_raw_text_child(p),
                None => parse_jsx_children(p),
            }

            expect_closing_element(p, in_expression, name, opening_range);
            Present(element.complete(p, JSX_ELEMENT))
        }
        None => Absent,
    }
}

enum OpeningElement {
    Fragment(CompletedMarker),
    Element {
        name: Option<CompletedMarker>,
        opening: CompletedMarker,
        raw_text: Option<JsxRawTextElement>,
    },
    SelfClosing(CompletedMarker),
}

fn parse_any_jsx_opening_tag(p: &mut JsParser, in_expression: bool) -> Option<OpeningElement> {
    if !p.at(T![<]) {
        return None;
    }

    let m = p.start();
    p.bump(T![<]);

    if p.at(T![>]) {
        // test jsx jsx_fragments
        // <></>;
        // <>abcd</>;
        // <>   whitespace
        // </>;
        // <
        //   /*comment */
        //   >
        //   <
        //   /
        // >;
        p.bump_with_context(
            T![>],
            JsLexContext::JsxChild {
                astro: Astro.is_supported(p),
            },
        );

        return Some(OpeningElement::Fragment(
            m.complete(p, JSX_OPENING_FRAGMENT),
        ));
    }

    let name = parse_jsx_any_element_name(p).or_add_diagnostic(p, expected_identifier);

    // Don't parse type arguments in JS because it prevents us from doing better error recovery in case the
    // `>` token of the opening element is missing:
    // `<test <inner></test>` The `inner` is it's own element and not the type arguments
    if TypeScript.is_supported(p) {
        // test tsx tsx_element_generics_type
        // <NonGeneric />;
        // <Generic<true> />;
        // <Generic<true>></Generic>;
        let _ = parse_ts_type_arguments(p, TypeContext::default());
    }

    let mut attributes = JsxAttributeList::default();
    attributes.parse_list(p);

    if p.eat(T![/]) {
        // test_err jsx jsx_self_closing_element_missing_r_angle
        // <><test / some test followed by<a /></>;
        expect_jsx_token(p, T![>], !in_expression);

        Some(OpeningElement::SelfClosing(
            m.complete(p, JSX_SELF_CLOSING_ELEMENT),
        ))
    } else if is_at_astro_void_element(p, name.as_ref()) {
        expect_jsx_token(p, T![>], !in_expression);

        Some(OpeningElement::SelfClosing(
            m.complete(p, JSX_SELF_CLOSING_ELEMENT),
        ))
    } else {
        let raw_text = astro_raw_text_element(p, name.as_ref(), attributes.saw_astro_is_raw);

        // test_err jsx jsx_opening_element_missing_r_angle
        // <><test <inner> some content</inner></test></>
        match raw_text {
            Some(element) => expect_jsx_raw_text_token(p, T![>], element),
            None => expect_jsx_token(p, T![>], true),
        }

        Some(OpeningElement::Element {
            opening: m.complete(p, JSX_OPENING_ELEMENT),
            name,
            raw_text,
        })
    }
}

/// Returns whether the parser is at the `>` of an Astro template element whose
/// name is an HTML void element. Unclosed `<br>` is valid in Astro templates but
/// not in JSX.
#[inline]
fn is_at_astro_void_element(p: &JsParser, name: Option<&CompletedMarker>) -> bool {
    if !Astro.is_supported(p) || !p.at(T![>]) {
        return false;
    }
    name.is_some_and(|name| is_void_element(p.text(name.range(p))))
}

/// Returns the raw-text element this opening tag introduces, or `None` when its
/// children parse as ordinary JSX. In an Astro template a `<script>` or `<style>`
/// holds text, not markup, as in HTML; in plain JSX it is an ordinary component.
fn astro_raw_text_element(
    p: &JsParser,
    name: Option<&CompletedMarker>,
    saw_is_raw: bool,
) -> Option<JsxRawTextElement> {
    if !Astro.is_supported(p) || !p.at(T![>]) {
        return None;
    }
    let name = name?;
    JsxRawTextElement::from_element_name(p.text(name.range(p)))
        .or_else(|| saw_is_raw.then(|| JsxRawTextElement::Other(name.range(p))))
}

fn expect_closing_fragment(
    p: &mut JsParser,
    in_expression: bool,
    opening_range: TextRange,
) -> CompletedMarker {
    let m = p.start();
    p.expect(T![<]);
    p.expect(T![/]);

    // test_err jsx jsx_missing_closing_fragment
    // <>test</test>;
    // <>test<inner> some text</inner>;
    if let Present(name) = parse_jsx_any_element_name(p) {
        p.error(
            p.err_builder(
                "JSX fragment has no corresponding closing tag.",
                opening_range,
            )
            .with_detail(opening_range, "Opening fragment")
            .with_detail(name.range(p), "Closing tag"),
        );
    }

    // test_err jsx jsx_fragment_closing_missing_r_angle
    // <div><>test</ 5 more content</div>
    expect_jsx_token(p, T![>], !in_expression);

    m.complete(p, JSX_CLOSING_FRAGMENT)
}

fn expect_closing_element(
    p: &mut JsParser,
    in_expression: bool,
    opening_name_marker: Option<CompletedMarker>,
    opening_range: TextRange,
) -> CompletedMarker {
    let m = p.start();

    let has_l_angle = p.expect(T![<]);
    // Start at `/` because a missing opening `>` is reported at `<`.
    let slash_start = p.cur_range().start();
    let has_slash = p.expect(T![/]);
    let has_closing_prefix = has_l_angle && has_slash;
    let closing_start = if has_closing_prefix {
        slash_start
    } else {
        m.start()
    };

    let name_marker = parse_jsx_any_element_name(p);

    // test_err jsx jsx_closing_element_mismatch
    // <test></>;
    // <test></text>;
    // <some><nested></some></nested>;
    // <><5></test></>;
    // <a</b>;
    if let Some(opening_name_marker) = opening_name_marker {
        let opening_name = opening_name_marker.text(p);

        let error = match name_marker {
            Present(name) if name.text(p) != opening_name => {
                let closing_end = if p.at(T![>]) {
                    p.cur_range().end()
                } else {
                    name.range(p).end()
                };

                let closing_range = TextRange::new(closing_start, closing_end);

                Some(jsx_expected_closing_tag(
                    p,
                    opening_name,
                    opening_range,
                    closing_range,
                    has_closing_prefix,
                ))
            }
            Present(_) => None,
            Absent => {
                if p.at(T![>]) {
                    let closing_range = TextRange::new(closing_start, p.cur_range().end());

                    Some(jsx_expected_closing_tag(
                        p,
                        opening_name,
                        opening_range,
                        closing_range,
                        has_closing_prefix,
                    ))
                } else {
                    Some(expected_identifier(p, p.cur_range()))
                }
            }
        };

        if let Some(error) = error {
            p.error(error);
        }
    }

    // test_err jsx jsx_closing_missing_r_angle
    // <><test>abcd</test more content follows here</>
    expect_jsx_token(p, T![>], !in_expression);

    m.complete(p, JSX_CLOSING_ELEMENT)
}

/// Like [`expect_jsx_token`], but lexes what follows as the raw text of `element`.
fn expect_jsx_raw_text_token(p: &mut JsParser, token: JsSyntaxKind, element: JsxRawTextElement) {
    if p.at(token) {
        p.bump_with_context(token, JsLexContext::JsxRawText(element));
    } else {
        p.error(expected_token(token));
    }
}

/// Expects a JSX token that may be followed by JSX child content.
/// Ensures that the child content is lexed with the [JsLexContext::JsxChild] context.
fn expect_jsx_token(p: &mut JsParser, token: JsSyntaxKind, before_child_content: bool) {
    let astro = Astro.is_supported(p);
    if !before_child_content {
        p.expect(token);
    } else if p.at(token) {
        p.bump_with_context(token, JsLexContext::JsxChild { astro });
    } else {
        p.error(expected_token(token));
        // Re-lex the current token as a JSX child.
        p.re_lex(JsReLexContext::JsxChild { astro });
    }
}

struct JsxChildrenList;

impl ParseNodeList for JsxChildrenList {
    type Kind = JsSyntaxKind;
    type Parser<'source> = JsParser<'source>;
    const LIST_KIND: Self::Kind = JsSyntaxKind::JSX_CHILD_LIST;

    fn parse_element(&mut self, p: &mut JsParser) -> ParsedSyntax {
        match p.cur() {
            // test jsx jsx_element_children
            // <a>
            //     <b>
            //        <d></d>
            //        <e></e>
            //     </b>
            //     <c></c>
            // </a>
            T![<] => parse_any_jsx_tag(p, false),
            T!['{'] => parse_jsx_expression_child(p),
            JsSyntaxKind::GRIT_METAVARIABLE => parse_metavariable(p),
            // test jsx jsx_text
            // <a>test</a>;
            // <a>   whitespace handling </a>;
            // <a> multi
            //    line
            //          node
            // </a>;
            // <test>\u3333</test> // no error for invalid unicode escape
            JsSyntaxKind::JSX_TEXT_LITERAL => {
                let m = p.start();
                if Astro.is_supported(p) {
                    // Keep the child context so a following `<!-- -->` lexes as trivia.
                    p.bump_with_context(JSX_TEXT_LITERAL, JsLexContext::JsxChild { astro: true });
                } else {
                    p.bump(JSX_TEXT_LITERAL);
                }
                ParsedSyntax::Present(m.complete(p, JSX_TEXT))
            }
            _ => ParsedSyntax::Absent,
        }
    }

    fn is_at_list_end(&self, p: &mut JsParser) -> bool {
        let at_l_angle0 = p.at(T![<]);
        let at_slash1 = p.nth_at(1, T![/]);
        at_l_angle0 && at_slash1
    }

    fn recover(&mut self, p: &mut JsParser, parsed_element: ParsedSyntax) -> RecoveryResult {
        parsed_element.or_recover_with_token_set(
            p,
            &ParseRecoveryTokenSet::new(
                JsSyntaxKind::JS_BOGUS,
                token_set![T![<], T![>], T!['{'], T!['}']],
            ),
            jsx_expected_children,
        )
    }
}

#[inline]
fn parse_jsx_children(p: &mut JsParser) {
    JsxChildrenList.parse_list(p);
}

/// Parses the child list of a raw-text element. Raw text is one token, so the
/// list holds at most the single [`JSX_TEXT`] the lexer produced for everything
/// up to the closing tag.
fn parse_jsx_raw_text_child(p: &mut JsParser) {
    let list = p.start();
    if p.at(JSX_TEXT_LITERAL) {
        let m = p.start();
        p.bump(JSX_TEXT_LITERAL);
        m.complete(p, JSX_TEXT);
    }
    list.complete(p, JsSyntaxKind::JSX_CHILD_LIST);
}

fn parse_jsx_expression_child(p: &mut JsParser) -> ParsedSyntax {
    if !p.at(T!['{']) {
        return ParsedSyntax::Absent;
    }

    let m = p.start();
    p.bump(T!['{']);
    if Astro.is_supported(p) {
        skip_astro_html_comments(p);
    }

    // test jsx jsx_children_spread
    // <div>{...a}</div>;
    // <div>{...a}After</div>;
    let is_spread = p.eat(T![...]);

    let expr = parse_jsx_assignment_expression(p, is_spread);

    if is_spread {
        // test_err jsx jsx_spread_no_expression
        // <test>{...}</test>
        expr.or_add_diagnostic(p, expected_expression);
    }

    // test jsx jsx_children_expression_then_text
    // <test>
    //     {/* comment */}
    //      some
    //      text
    // </test>

    // test_err jsx jsx_children_expression_missing_r_curly
    // <test>
    //   { 5 + 3
    //   some text
    // </test>
    expect_jsx_token(p, T!['}'], true);

    let kind = if is_spread {
        JsSyntaxKind::JSX_SPREAD_CHILD
    } else {
        JsSyntaxKind::JSX_EXPRESSION_CHILD
    };

    ParsedSyntax::Present(m.complete(p, kind))
}

// test jsx jsx_member_element_name
// <a.b.c.d></a.b.c.d>;
// <a-b.c></a-b.c>;
// <Abcd></Abcd>;
//
// test_err jsx jsx_namespace_member_element_name
// <namespace:a></namespace:a>;
// <namespace:a.b></namespace:a.b>;
fn parse_jsx_any_element_name(p: &mut JsParser) -> ParsedSyntax {
    let name = parse_jsx_name_or_namespace(p);
    name.map(|mut name| {
        if name.kind(p) == JSX_NAME && (p.at(T![.]) || !is_intrinsic_element(name.text(p))) {
            name.change_kind(p, JSX_REFERENCE_IDENTIFIER)
        } else if name.kind(p) == JSX_NAMESPACE_NAME && p.at(T![.]) {
            let error = p.err_builder(
                "JSX property access expressions cannot include JSX namespace names.",
                name.range(p),
            );
            p.error(error);
            name.change_to_bogus(p);
        }

        while p.at(T![.]) {
            let m = name.precede(p);
            p.bump(T![.]);
            parse_name(p).or_add_diagnostic(p, expected_identifier);
            name = m.complete(p, JSX_MEMBER_NAME)
        }

        name
    })
}

/// Tests if this is an intrinsic element name. Intrinsic elements are such elements
/// that are built in, for example HTML elements. This implementation uses React's semantic
/// and assumes that anything starting with a lower case character is an intrinsic element, and
/// that custom components start with an upper case character.
///
/// Resources: [TypeScript's documentation on intrinsic elements](https://www.typescriptlang.org/docs/handbook/jsx.html#intrinsic-elements)
fn is_intrinsic_element(element_name: &str) -> bool {
    if let Some(first) = element_name.chars().next() {
        first.is_lowercase()
    } else {
        false
    }
}

// test jsx jsx_any_name
// <a-b-c-d-e></a-b-c-d-e>;
// <a-b-c-d-e />;
// <if />;
// <namespace:name></namespace:name>;
// <dashed-namespaced:dashed-name />;
fn parse_jsx_name_or_namespace(p: &mut JsParser) -> ParsedSyntax {
    parse_jsx_name(p).map(|identifier| {
        if p.at(T![:]) {
            let m = identifier.precede(p);
            p.bump(T![:]);
            parse_jsx_name(p).or_add_diagnostic(p, expected_identifier);
            m.complete(p, JSX_NAMESPACE_NAME)
        } else {
            identifier
        }
    })
}

fn parse_jsx_name(p: &mut JsParser) -> ParsedSyntax {
    p.re_lex(JsReLexContext::JsxIdentifier);

    if p.at(JSX_IDENT) {
        let name = p.start();
        p.bump(JSX_IDENT);
        Present(name.complete(p, JSX_NAME))
    } else if is_at_metavariable(p) {
        parse_metavariable(p)
    } else {
        Absent
    }
}

#[derive(Default)]
struct JsxAttributeList {
    saw_astro_is_raw: bool,
}
// test jsx jsx_element_attributes
// function f() {
//     return <div string_literal="a" expression={1} novalue el=<a/>></div>;
// }
// <div dashed-name='test' use:validate="abcd" />;
// <div use-dashed_underscore:validate="ahaha" />;
// <div multiline-string='test
//   continues here' />;
// <div invalid-unicode-escape="\u10000\u20000" />;
impl ParseNodeList for JsxAttributeList {
    type Kind = JsSyntaxKind;
    type Parser<'source> = JsParser<'source>;
    const LIST_KIND: Self::Kind = JsSyntaxKind::JSX_ATTRIBUTE_LIST;

    fn parse_element(&mut self, p: &mut JsParser) -> ParsedSyntax {
        let parsed = if is_at_jsx_shorthand_attribute(p) {
            parse_jsx_shorthand_attribute(p)
        } else if matches!(p.cur(), T!['{'] | T![...]) {
            parse_jsx_spread_attribute(p)
        } else if is_at_metavariable(p) {
            parse_metavariable(p)
        } else {
            parse_jsx_attribute(p)
        };
        if !self.saw_astro_is_raw
            && Astro.is_supported(p)
            && let Present(attribute) = &parsed
        {
            let text = p.text(attribute.range(p));
            self.saw_astro_is_raw = text == "is:raw"
                || text
                    .strip_prefix("is:raw")
                    .is_some_and(|rest| rest.starts_with(['=', ' ', '\t', '\r', '\n']));
        }
        parsed
    }

    fn is_at_list_end(&self, p: &mut JsParser) -> bool {
        matches!(p.cur(), T![>] | T![/] | T![<])
    }

    fn recover(&mut self, p: &mut JsParser, parsed_element: ParsedSyntax) -> RecoveryResult {
        parsed_element.or_recover_with_token_set(
            p,
            &ParseRecoveryTokenSet::new(
                JsSyntaxKind::JS_BOGUS,
                token_set![T![/], T![>], T![<], T!['{'], T!['}'], T![...], T![ident]],
            ),
            jsx_expected_attribute,
        )
    }
}

fn parse_jsx_attribute(p: &mut JsParser) -> ParsedSyntax {
    if Astro.is_supported(p) {
        return parse_astro_jsx_attribute(p);
    }

    if !is_nth_at_identifier_or_keyword(p, 0) {
        return Absent;
    }

    let m = p.start();

    // SAFETY: Guaranteed to succeed because the parser is at an identifier or keyword
    parse_jsx_name_or_namespace(p).unwrap();
    let _ = parse_jsx_attribute_initializer_clause(p);

    Present(m.complete(p, JsSyntaxKind::JSX_ATTRIBUTE))
}

/// Parses a single JSX attribute in an Astro template, returning `Absent` when
/// the parser is not at an attribute name. An Astro attribute name like
/// `x-on:keyup.enter` is one flat name, never a namespace.
fn parse_astro_jsx_attribute(p: &mut JsParser) -> ParsedSyntax {
    p.re_lex(JsReLexContext::AstroJsxAttributeName);

    if !p.at(JSX_IDENT) {
        return Absent;
    }

    let m = p.start();
    let name = p.start();
    p.bump(JSX_IDENT);
    name.complete(p, JSX_NAME);
    let _ = parse_jsx_attribute_initializer_clause(p);

    Present(m.complete(p, JsSyntaxKind::JSX_ATTRIBUTE))
}

// test jsx jsx_spread_attribute
// let obj = {};
// <a {...obj} />;
//
// test_err jsx jsx_spread_attribute_error
// let obj = {};
// <a {...obj, other} />;
// <a ...obj} />;
// <a {obj} />;
// <div
//       {...{} /*
//       // @ts-ignore */ /* prettier-ignore */
//       invalidProp="HelloWorld"
//     />;
fn parse_jsx_spread_attribute(p: &mut JsParser) -> ParsedSyntax {
    if !matches!(p.cur(), T![...] | T!['{']) {
        return Absent;
    }

    let m = p.start();

    p.expect(T!['{']);
    p.expect(T![...]);

    let argument = parse_expression(p, ExpressionContext::default()).map(|mut expr| {
        if expr.kind(p) == JS_SEQUENCE_EXPRESSION {
            p.error(p.err_builder(
                "Comma operator isn't a valid value for a JSX spread argument.",
                expr.range(p),
            ));
            expr.change_to_bogus(p);
        }

        expr
    });

    argument.or_add_diagnostic(p, expected_expression);

    p.expect(T!['}']);

    Present(m.complete(p, JSX_SPREAD_ATTRIBUTE))
}

/// Returns `true` when the parser is positioned at a JSX shorthand attribute
/// of the form `{ expr }`. Shorthand attributes only exist inside Astro
/// templates (the JSX-like body of an `.astro` file), so the check is gated
/// on the JS source's embedding kind.
fn is_at_jsx_shorthand_attribute(p: &mut JsParser) -> bool {
    if !p.source_type.as_embedding_kind().is_astro_template() {
        return false;
    }
    // `{` that does not open a spread attribute. The value is an arbitrary
    // expression, so the plugin accepts `{object?.something}` as well as `{name}`.
    p.at(T!['{']) && !p.nth_at(1, T![...])
}

fn parse_jsx_shorthand_attribute(p: &mut JsParser) -> ParsedSyntax {
    if !p.at(T!['{']) {
        return Absent;
    }

    let m = p.start();
    p.expect(T!['{']);
    parse_expression(p, ExpressionContext::default()).or_add_diagnostic(p, expected_expression);
    p.expect(T!['}']);

    Present(m.complete(p, JSX_SHORTHAND_ATTRIBUTE))
}

fn parse_jsx_attribute_initializer_clause(p: &mut JsParser) -> ParsedSyntax {
    if !p.at(T![=]) {
        return Absent;
    }

    let m = p.start();

    p.bump_with_context(
        T![=],
        JsLexContext::JsxAttributeValue {
            astro: Astro.is_supported(p),
        },
    );

    // test_err jsx jsx_element_attribute_missing_value
    // function f() {
    //     return <div string_literal= ></div>;
    // }
    parse_jsx_attribute_value(p).or_add_diagnostic(p, jsx_expected_attribute_value);

    ParsedSyntax::Present(m.complete(p, JsSyntaxKind::JSX_ATTRIBUTE_INITIALIZER_CLAUSE))
}

fn parse_jsx_attribute_value(p: &mut JsParser) -> ParsedSyntax {
    match p.cur() {
        // test jsx jsx_element_attribute_expression
        // <div id={1} />;
        // <div className={prefix`none`} />;
        T!['{'] => parse_jsx_expression_attribute_value(p),
        // test jsx jsx_element_attribute_element
        // <div id=<a/> />;
        T![<] => parse_any_jsx_tag(p, true),
        // test jsx jsx_element_attribute_string_literal
        // <div id="a" />;
        JsSyntaxKind::JSX_STRING_LITERAL => {
            let m = p.start();
            p.bump(JSX_STRING_LITERAL);
            ParsedSyntax::Present(m.complete(p, JSX_STRING))
        }
        BACKTICK if Astro.is_supported(p) => {
            let m = p.start();
            ParsedSyntax::Present(parse_template_literal(p, m, false, false))
        }
        _ => ParsedSyntax::Absent,
    }
}
// test_err jsx jsx_element_attribute_expression_error
// <div className={asdf asdf} />;
fn parse_jsx_expression_attribute_value(p: &mut JsParser) -> ParsedSyntax {
    if !p.at(T!['{']) {
        return ParsedSyntax::Absent;
    }

    let m = p.start();
    p.bump(T!['{']);
    parse_jsx_assignment_expression(p, false).or_add_diagnostic(p, expected_expression);
    if !p.expect(T!['}']) && p.nth_at(1, T!['}']) {
        p.parse_as_skipped_trivia_tokens(|p| {
            p.bump_any();
        });
        p.expect(T!['}']);
    }

    ParsedSyntax::Present(m.complete(p, JSX_EXPRESSION_ATTRIBUTE_VALUE))
}

// test jsx jsx_children_expression
// let x;
// let a;
// let b;
// let key;
// let f = () => {};
// <div>
//   {1}
//   {9007199254740991n}
//   {""}
//   {true}
//   {null}
//   {undefined}
//   {/a/}
//   {[]}
//   {x => console.log(x)}
//   {x = 1}
//   {await x}
//   {1 + 1}
//   {f()}
//   {a[b]}
//   {a?1:2}
//   {function f() {}}
//   {function () {}}
//   {a}
//   {import("a.js")}
//   {key in a}
//   {a instanceof Object}
//   {a && b}
//   {new f()}
//   {{}}
//   {(a)}
//   {a++}
//   {++a}
//   {a,b}
//   {a.b}
//   {super.a()}
//   {this}
//   {delete a.a}
//   {void a}
//   {typeof a}
//   {+a}
//   {-a}
//   {!a}
//   {~a}
//   {``}
//   {/* A JSX comment */}
//   {/* Multi
//       line
//   */}
//   {}
// </div>
// function *f() {
//     return <div>
//         {yield a}
//     </div>;
// }

// test_err jsx jsx_children_expressions_not_accepted
// <div>
//   {import.meta}
//   {class A{}}
//   {super()}
//   {new.target}
// </div>
fn parse_jsx_assignment_expression(p: &mut JsParser, is_spread: bool) -> ParsedSyntax {
    let expr = parse_expression(p, ExpressionContext::default());

    expr.map(|mut expr| {
        let msg = if is_spread {
            "This expression is not valid as a JSX spread expression"
        } else {
            "This expression is not valid as a JSX expression."
        };

        let err = match expr.kind(p) {
            JsSyntaxKind::JS_IMPORT_META_EXPRESSION
            | JsSyntaxKind::JS_NEW_TARGET_EXPRESSION
            | JsSyntaxKind::JS_CLASS_EXPRESSION => Some(p.err_builder(msg, expr.range(p))),
            JsSyntaxKind::JS_SEQUENCE_EXPRESSION if is_spread => {
                Some(p.err_builder(msg, expr.range(p)))
            }
            _ => None,
        };

        if let Some(err) = err {
            p.error(err);
            expr.change_to_bogus(p);
        }

        expr
    })
}
