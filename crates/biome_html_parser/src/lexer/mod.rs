mod tests;

use crate::token_source::{
    HtmlEmbeddedLanguage, HtmlFramework, HtmlLexContext, HtmlReLexContext,
    RestrictedExpressionStopAt, TextExpressionKind,
};
use biome_html_syntax::HtmlSyntaxKind::*;
use biome_html_syntax::{HTML_TAG_NAMES, HtmlSyntaxKind, T, TextLen, TextSize, VOID_ELEMENTS};
use biome_js_extent::{JsExpressionPosition, JsExtent, Jsx};
use biome_parser::diagnostic::ParseDiagnostic;
use biome_parser::lexer::{Lexer, LexerCheckpoint, LexerWithCheckpoint, ReLexer, TokenFlags};
use biome_rowan::SyntaxKind;
use biome_unicode_table::{Dispatch::*, lookup_byte};

pub(crate) struct HtmlLexer<'src> {
    /// Source text
    source: &'src str,
    /// The start byte position in the source text of the next token.
    position: usize,
    current_kind: HtmlSyntaxKind,
    current_start: TextSize,
    diagnostics: Vec<ParseDiagnostic>,
    current_flags: TokenFlags,
    preceding_line_break: bool,
    after_newline: bool,
    unicode_bom_length: usize,
    /// Set to `true` after the Astro frontmatter closing fence (`---`) has been
    /// consumed. Once set, the `Regular` context will no longer treat `---` as a
    /// `FENCE` token, allowing `---` to appear as plain text in HTML content.
    after_frontmatter: bool,
    /// Parse options, not state. The lexer cannot read them from the lex
    /// context, because `bump()` passes [HtmlLexContext::default].
    options: HtmlLexerOptions,
}

/// The parse options the lexer needs. Fixed for the whole file, unlike the
/// lexer's position and flags.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct HtmlLexerOptions {
    pub(crate) framework: HtmlFramework,
    pub(crate) text_expression: Option<TextExpressionKind>,
}

enum IdentifierContext {
    None,
    Doctype,
    Vue,
    VueDirectiveArgument,
    Astro,
    VueVForValue,
    Angular,
}

/// Controls how [`HtmlLexer::consume_tag_name`] classifies a tag-name token.
#[derive(Clone, Copy, PartialEq, Eq)]
enum TagNameMode {
    /// Plain HTML: tag-name keyword lookup, no component names.
    Html,
    /// Framework file (Vue/Svelte/Astro): tag-name keyword lookup, but a PascalCase
    /// name (or a name followed by `.`) is a component.
    HtmlOrComponent,
    /// Component/member-name context: always emit `HTML_COMPONENT_LITERAL`.
    ComponentOnly,
}

impl TagNameMode {
    fn for_inside_tag(framework: HtmlFramework) -> Self {
        if framework.supports_components() {
            Self::HtmlOrComponent
        } else {
            Self::Html
        }
    }

    const fn allows_components(self) -> bool {
        matches!(self, Self::HtmlOrComponent | Self::ComponentOnly)
    }
}

impl IdentifierContext {
    const fn is_doctype(&self) -> bool {
        matches!(self, Self::Doctype)
    }

    const fn is_astro(&self) -> bool {
        matches!(self, Self::Astro)
    }
}

impl<'src> HtmlLexer<'src> {
    pub fn from_str(string: &'src str) -> Self {
        Self {
            source: string,
            position: 0,
            diagnostics: vec![],
            current_start: TextSize::from(0),
            current_kind: TOMBSTONE,
            preceding_line_break: false,
            after_newline: false,
            current_flags: TokenFlags::empty(),
            unicode_bom_length: 0,
            after_frontmatter: false,
            options: HtmlLexerOptions::default(),
        }
    }

    pub(crate) fn with_options(self, options: HtmlLexerOptions) -> Self {
        Self { options, ..self }
    }

    /// Sets the `after_frontmatter` flag. When `true`, `---` in the `Regular`
    /// context is treated as plain HTML text rather than a `FENCE` token.
    pub fn set_after_frontmatter(&mut self, value: bool) {
        self.after_frontmatter = value;
    }

    /// Consume a token in the [HtmlLexContext::InsideTag] context.
    fn consume_token_inside_tag(
        &mut self,
        current: u8,
        mode: TagNameMode,
        double_text_expressions: bool,
    ) -> HtmlSyntaxKind {
        let dispatched = lookup_byte(current);

        match dispatched {
            WHS => self.consume_newline_or_whitespaces(),
            LSS => self.consume_l_angle(),
            MOR => self.consume_byte(T![>]),
            SLH => self.consume_byte(T![/]),
            EQL => self.consume_byte(T![=]),
            EXL => self.consume_byte(T![!]),
            BEO if self.at_svelte_opening_block() => self.consume_svelte_opening_block(),
            BEO => {
                if double_text_expressions && self.at_opening_double_text_expression() {
                    self.consume_l_double_text_expression()
                } else {
                    self.consume_byte(T!['{'])
                }
            }
            BEC => {
                if self.at_closing_double_text_expression() {
                    self.consume_r_double_text_expression()
                } else {
                    self.consume_byte(T!['}'])
                }
            }
            QOT => self.consume_string_literal(current),
            // A tag name immediately follows the `<` of an opening tag or the `/`
            // of a closing tag (`</div>`), so classify it in both cases.
            _ if matches!(self.current_kind, T![<] | T![/]) && is_tag_name_byte(current) => {
                // tag names must immediately follow a `<`
                // https://html.spec.whatwg.org/multipage/syntax.html#start-tags
                self.consume_tag_name(current, mode)
            }
            _ if self.current_kind != T![<] && is_attribute_name_byte(current) => {
                self.consume_identifier(current, IdentifierContext::None)
            }
            IDT => self
                .consume_language_identifier(current)
                .unwrap_or_else(|| self.consume_unexpected_character()),
            _ => {
                if self.position == 0
                    && let Some((bom, bom_size)) = self.consume_potential_bom(UNICODE_BOM)
                {
                    self.unicode_bom_length = bom_size;
                    return bom;
                }
                self.consume_unexpected_character()
            }
        }
    }

    /// Consume a token in the [HtmlLexContext::InsideTagAstro] context.
    /// This context is used for Astro files with Astro-specific directives (client:, set:, etc.)
    /// It handles colons as separate tokens to enable directive parsing.
    fn consume_token_inside_tag_astro(&mut self, current: u8, mode: TagNameMode) -> HtmlSyntaxKind {
        let dispatched = lookup_byte(current);

        match dispatched {
            WHS => self.consume_newline_or_whitespaces(),
            LSS => self.consume_l_angle(),
            MOR => self.consume_byte(T![>]),
            SLH => match self.consume_js_comment_in_tag() {
                Some(comment) => comment,
                None => self.consume_byte(T![/]),
            },
            EQL => self.consume_byte(T![=]),
            EXL => self.consume_byte(T![!]),
            // Handle colons as separate tokens for Astro directives
            COL => self.consume_byte(T![:]),
            PRD => self.consume_byte(T![.]),
            BEO if self.at_svelte_opening_block() => self.consume_svelte_opening_block(),
            BEO => {
                if self.at_opening_double_text_expression() {
                    self.consume_l_double_text_expression()
                } else {
                    self.consume_byte(T!['{'])
                }
            }
            BEC => {
                if self.at_closing_double_text_expression() {
                    self.consume_r_double_text_expression()
                } else {
                    self.consume_byte(T!['}'])
                }
            }
            QOT => self.consume_string_literal(current),
            // A tag name immediately follows the `<` of an opening tag or the `/`
            // of a closing tag (`</div>`), so classify it in both cases.
            _ if matches!(self.current_kind, T![<] | T![/]) && is_tag_name_byte(current) => {
                // tag names must immediately follow a `<`
                self.consume_tag_name(current, mode)
            }
            _ if self.current_kind != T![<] && is_attribute_name_byte(current) => {
                self.consume_identifier(current, IdentifierContext::Astro)
            }
            IDT => self
                .consume_language_identifier(current)
                .unwrap_or_else(|| self.consume_unexpected_character()),
            _ => {
                if self.position == 0
                    && let Some((bom, bom_size)) = self.consume_potential_bom(UNICODE_BOM)
                {
                    self.unicode_bom_length = bom_size;
                    return bom;
                }
                self.consume_unexpected_character()
            }
        }
    }

    /// Consume a token in the [HtmlLexContext::InsideTagAngular] context.
    /// This context is used for Angular templates with Angular-specific attribute syntax.
    fn consume_token_inside_tag_angular(
        &mut self,
        current: u8,
        mode: TagNameMode,
    ) -> HtmlSyntaxKind {
        let dispatched = lookup_byte(current);

        match dispatched {
            WHS => self.consume_newline_or_whitespaces(),
            LSS => self.consume_l_angle(),
            MOR => self.consume_byte(T![>]),
            SLH => self.consume_byte(T![/]),
            EQL => self.consume_byte(T![=]),
            EXL => self.consume_byte(T![!]),
            BTO if self.at_angular_two_way_binding_start() => {
                self.advance(2);
                T!["[("]
            }
            PNC if self.at_angular_two_way_binding_end() => {
                self.advance(2);
                T![")]"]
            }
            BTO => self.consume_byte(T!['[']),
            BTC => self.consume_byte(T![']']),
            PNO => self.consume_byte(T!['(']),
            PNC => self.consume_byte(T![')']),
            HAS => self.consume_byte(T![#]),
            MUL => self.consume_byte(T![*]),
            BEO if self.at_svelte_opening_block() => self.consume_svelte_opening_block(),
            BEO => {
                if self.at_opening_double_text_expression() {
                    self.consume_l_double_text_expression()
                } else {
                    self.consume_byte(T!['{'])
                }
            }
            BEC => {
                if self.at_closing_double_text_expression() {
                    self.consume_r_double_text_expression()
                } else {
                    self.consume_byte(T!['}'])
                }
            }
            QOT => self.consume_string_literal(current),
            _ if self.current_kind == T![<] && is_tag_name_byte(current) => {
                self.consume_tag_name(current, mode)
            }
            _ if self.current_kind != T![<] && is_attribute_name_byte(current) => {
                self.consume_identifier(current, IdentifierContext::Angular)
            }
            IDT => self
                .consume_language_identifier(current)
                .unwrap_or_else(|| self.consume_unexpected_character()),
            _ => {
                if self.position == 0
                    && let Some((bom, bom_size)) = self.consume_potential_bom(UNICODE_BOM)
                {
                    self.unicode_bom_length = bom_size;
                    return bom;
                }
                self.consume_unexpected_character()
            }
        }
    }

    /// Consume a token in the [HtmlLexContext::InsideTagWithDirectives] context.
    /// This context is used for Vue files with Vue-specific directives.
    ///
    /// `svelte` controls brace handling only. `//` and `/* */` comments follow
    /// [`HtmlLexerOptions::framework`], since Astro accepts them too.
    fn consume_token_inside_tag_directives(
        &mut self,
        current: u8,
        svelte: bool,
        mode: TagNameMode,
    ) -> HtmlSyntaxKind {
        let dispatched = lookup_byte(current);

        match dispatched {
            WHS => self.consume_newline_or_whitespaces(),
            LSS => self.consume_l_angle(),
            MOR => self.consume_byte(T![>]),
            SLH => match self.consume_js_comment_in_tag() {
                Some(comment) => comment,
                None => self.consume_byte(T![/]),
            },
            EQL => self.consume_byte(T![=]),
            EXL => self.consume_byte(T![!]),
            BEO => {
                if !svelte && self.at_opening_double_text_expression() {
                    self.consume_l_double_text_expression()
                } else {
                    self.consume_byte(T!['{'])
                }
            }
            BEC => {
                if self.at_closing_double_text_expression() {
                    self.consume_r_double_text_expression()
                } else {
                    self.consume_byte(T!['}'])
                }
            }
            // Vue and Svelte directives
            COL => self.consume_byte(T![:]),

            // these are used in Vue directives
            AT_ => self.consume_byte(T![@]),
            PRD => self.consume_byte(T![.]),
            BTO => self.consume_byte(T!['[']),
            BTC => self.consume_byte(T![']']),
            HAS => self.consume_byte(T![#]),

            QOT => self.consume_string_literal(current),
            // A tag name immediately follows the `<` of an opening tag or the `/`
            // of a closing tag (`</div>`), so classify it in both cases.
            _ if matches!(self.current_kind, T![<] | T![/]) && is_tag_name_byte(current) => {
                // tag names must immediately follow a `<`
                // https://html.spec.whatwg.org/multipage/syntax.html#start-tags
                self.consume_tag_name(current, mode)
            }
            _ if (self.current_kind == T![@] && is_attribute_name_byte_vue(current)) => {
                self.consume_identifier(current, IdentifierContext::VueDirectiveArgument)
            }
            _ if (self.current_kind != T![<] && is_attribute_name_byte_vue(current)) => {
                self.consume_identifier(current, IdentifierContext::Vue)
            }
            _ => self.consume_unexpected_character(),
        }
    }

    /// Consume a token in the [HtmlLexContext::VueDirectiveArgument] context.
    fn consume_token_vue_directive_argument(&mut self) -> HtmlSyntaxKind {
        let length = JsExtent::argument_length(&self.source.as_bytes()[self.position..]);
        self.advance(length);

        if length > 0 {
            HTML_LITERAL
        } else {
            ERROR_TOKEN
        }
    }

    /// Consume a token in the [HtmlLexContext::InsideTagSvelte] context.
    /// This context is used for Svelte files with JS-style comment support.
    fn consume_token_inside_tag_svelte(
        &mut self,
        current: u8,
        mode: TagNameMode,
    ) -> HtmlSyntaxKind {
        let dispatched = lookup_byte(current);

        match dispatched {
            LSS if self.at_start_comment() => {
                let start = self.text_position();
                let comment = self.consume_comment();
                self.push_diagnostic(
                    ParseDiagnostic::new(
                        "HTML comments are not allowed here.",
                        start..self.text_position(),
                    )
                    .with_hint(
                        "Use a JavaScript `//` or `/* ... */` comment when inside a tag's attributes.",
                    ),
                );
                return comment;
            }
            SLH if let Some(comment) = self.consume_js_comment_in_tag() => {
                return comment;
            }
            PRD => return self.consume_byte(T![.]),
            _ => {}
        }
        self.consume_token_inside_tag(current, mode, false)
    }

    fn consume_token_vue_v_for_value(&mut self, current: u8) -> HtmlSyntaxKind {
        match lookup_byte(current) {
            WHS => self.consume_newline_or_whitespaces(),
            QOT if current == b'\'' => self.consume_byte(T!["'"]),
            QOT => self.consume_byte(T!['"']),
            PNO => self.consume_byte(T!['(']),
            PNC => self.consume_byte(T![')']),
            COM => self.consume_byte(T![,]),
            COL => self.consume_byte(T![:]),
            EQL => self.consume_byte(T![=]),
            BEO => self.consume_byte(T!['{']),
            BEC => self.consume_byte(T!['}']),
            BTO => self.consume_byte(T!['[']),
            BTC => self.consume_byte(T![']']),
            PRD if self.is_at_three_dots() => self.consume_dot3(),
            IDT if self.at_vue_v_for_in_keyword() => self.consume_vue_v_for_in_keyword(),
            IDT if self.at_vue_v_for_of_keyword() => self.consume_vue_v_for_of_keyword(),
            _ if is_at_start_identifier(current) => {
                self.consume_identifier(current, IdentifierContext::VueVForValue)
            }
            // Handle numbers in v-for expressions (like "n in 10")
            ZER | DIG => self.consume_vue_v_for_number(),
            _ => self.consume_vue_v_for_literal(),
        }
    }

    /// Consumes the default value of a Vue `v-for` binding, such as `fallback`
    /// in `{ item = fallback } in items`, as a single literal. When no value
    /// follows the `=`, the token is lexed as in [HtmlLexContext::VueVForValue].
    fn consume_token_vue_v_for_default(
        &mut self,
        current: u8,
        quote: HtmlSyntaxKind,
    ) -> HtmlSyntaxKind {
        if lookup_byte(current) == WHS {
            return self.consume_newline_or_whitespaces();
        }
        let quote = if quote == T!["'"] { b'\'' } else { b'"' };
        let source = self.source.as_bytes();
        // The value is missing when the operator follows, as in `item = in items`.
        // The whitespace before the operator is the trivia just consumed.
        let length = if at_vue_v_for_operator(&source[self.position.saturating_sub(1)..]) {
            0
        } else {
            vue_v_for_default_length(&source[self.position..], quote)
        };
        if length == 0 {
            return self.consume_token_vue_v_for_value(current);
        }
        self.advance(length);
        HTML_LITERAL
    }

    fn consume_token_vue_v_for_expression(
        &mut self,
        current: u8,
        quote: HtmlSyntaxKind,
    ) -> HtmlSyntaxKind {
        if (quote == T!['"'] && current == b'"') || (quote == T!["'"] && current == b'\'') {
            return self.consume_byte(quote);
        }

        while let Some(byte) = self.current_byte() {
            if (quote == T!['"'] && byte == b'"') || (quote == T!["'"] && byte == b'\'') {
                break;
            }

            self.advance_byte_or_char(byte);
        }

        HTML_LITERAL
    }

    /// Consume a token in the [HtmlLexContext::Regular] context.
    fn consume_token(&mut self, current: u8) -> HtmlSyntaxKind {
        let dispatched = lookup_byte(current);

        match dispatched {
            WHS => self.consume_newline_or_whitespaces(),
            EXL if self.current() == T![<] => self.consume_byte(T![!]),
            SLH if self.current() == T![<] => self.consume_byte(T![/]),
            COM if self.current() == T![<] => self.consume_byte(T![,]),
            MIN if !self.after_frontmatter && self.at_frontmatter_edge() => {
                self.consume_frontmatter_edge()
            }
            BEO if self.at_svelte_opening_block() => self.consume_svelte_opening_block(),
            BEO | BEC => self.consume_html_text(current),
            LSS => {
                // if this truly is the start of a tag, it *must* be immediately followed by a tag name. Whitespace is not allowed.
                // https://html.spec.whatwg.org/multipage/syntax.html#start-tags
                if self.peek_byte().is_some_and(|b| {
                    is_tag_start_byte(b) || b == b'!' || b == b'/' || b == b'>' || b == b'?'
                }) {
                    self.consume_l_angle()
                } else {
                    // Astro keeps the HTML5 reading, where a `<` that cannot open
                    // a tag is text and so needs no escaping.
                    if self.options.framework != HtmlFramework::Astro {
                        self.push_diagnostic(
                            ParseDiagnostic::new(
                                "Unescaped `<` bracket character. Expected a tag or escaped character.",
                                self.text_position()..self.text_position() + TextSize::from(1),
                            )
                            .with_hint("Replace this character with `&lt;` to escape it."),
                        );
                    }
                    self.consume_byte(HTML_LITERAL)
                }
            }
            IDT => self
                .consume_language_identifier(current)
                .unwrap_or_else(|| self.consume_html_text(current)),
            _ => {
                if self.position == 0
                    && let Some((bom, bom_size)) = self.consume_potential_bom(UNICODE_BOM)
                {
                    self.unicode_bom_length = bom_size;
                    return bom;
                }
                self.consume_html_text(current)
            }
        }
    }

    /// Consume a token in the [HtmlLexContext::AttributeValue] context.
    fn consume_token_attribute_value(&mut self, current: u8) -> HtmlSyntaxKind {
        let dispatched = lookup_byte(current);

        match dispatched {
            WHS => self.consume_newline_or_whitespaces(),
            LSS => self.consume_byte(T![<]),
            MOR => self.consume_byte(T![>]),
            BEO => self.consume_byte(T!['{']),
            BEC => self.consume_byte(T!['}']),
            QOT => self.consume_string_literal(current),
            TPL if self.options.framework == HtmlFramework::Astro => {
                self.consume_template_literal_attribute_value()
            }
            _ => self.consume_unquoted_string_literal(),
        }
    }

    fn consume_token_svelte_attribute_value(&mut self, current: u8) -> HtmlSyntaxKind {
        match current {
            b'"' => self.consume_byte(T!['"']),
            b'\'' => self.consume_byte(T!["'"]),
            _ => self.consume_token_attribute_value(current),
        }
    }

    /// Consume a token in the [HtmlLexContext::SvelteTemplateChunk] context.
    fn consume_token_svelte_template_chunk(&mut self, current: u8, quote: u8) -> HtmlSyntaxKind {
        if current == b'{' {
            self.consume_byte(T!['{'])
        } else if current == quote {
            self.advance(1);
            if quote == b'"' { T!['"'] } else { T!["'"] }
        } else {
            self.consume_svelte_template_chunk(quote)
        }
    }

    fn consume_svelte_template_chunk(&mut self, quote: u8) -> HtmlSyntaxKind {
        while let Some(current) = self.current_byte() {
            if current == b'{' || current == quote {
                break;
            }
            match lookup_byte(current) {
                UNI => self.advance_char_unchecked(),
                _ => self.advance(1),
            }
        }

        HTML_TEMPLATE_CHUNK
    }

    /// Consume a `` ` ``-delimited attribute value, which only Astro allows.
    ///
    /// The token kind matches a quoted string so the existing initializer path
    /// is reused; consumers that must tell the two apart check the leading byte.
    fn consume_template_literal_attribute_value(&mut self) -> HtmlSyntaxKind {
        let start = self.text_position();
        self.advance(1);
        while let Some(byte) = self.current_byte() {
            match byte {
                b'`' => {
                    self.advance(1);
                    return HTML_STRING_LITERAL;
                }
                b'\\' => {
                    self.advance(1);
                    if let Some(next) = self.current_byte() {
                        self.advance_byte_or_char(next);
                    }
                }
                _ => self.advance_byte_or_char(byte),
            }
        }
        self.diagnostics.push(
            ParseDiagnostic::new("Missing closing backtick", start..self.text_position())
                .with_detail(
                    self.source.text_len()..self.source.text_len(),
                    "file ends here",
                ),
        );
        HTML_STRING_LITERAL
    }

    /// Consume a token in the [HtmlLexContext::Doctype] context.
    fn consume_token_doctype(&mut self, current: u8) -> HtmlSyntaxKind {
        let dispatched = lookup_byte(current);

        match dispatched {
            WHS => self.consume_newline_or_whitespaces(),
            LSS => self.consume_byte(T![<]),
            MOR => self.consume_byte(T![>]),
            EXL => self.consume_byte(T![!]),
            QOT => self.consume_string_literal(current),
            _ if is_tag_name_byte(current) || is_attribute_name_byte(current) => {
                self.consume_identifier(current, IdentifierContext::Doctype)
            }
            _ => self.consume_unexpected_character(),
        }
    }

    /// Consume a token in the [HtmlLexContext::ProcessingInstruction] context.
    fn consume_token_processing_instruction(&mut self, current: u8) -> HtmlSyntaxKind {
        let dispatched = lookup_byte(current);

        match dispatched {
            WHS => self.consume_newline_or_whitespaces(),
            QST if self.at_pi_end() => self.consume_pi_end(),
            // A `<` or `>` ends an instruction whose `?>` is missing.
            LSS => self.consume_l_angle(),
            MOR => self.consume_byte(T![>]),
            EQL => self.consume_byte(T![=]),
            QOT => self.consume_string_literal(current),
            _ if is_attribute_name_byte(current) => self.consume_processing_instruction_name(),
            _ => self.consume_unexpected_character(),
        }
    }

    /// Consumes a name inside a processing instruction as `HTML_LITERAL`. The
    /// parser reads it as the target, an attribute name, or an unquoted value.
    ///
    /// The name accepts the same bytes as an attribute name, `?` included, but
    /// ends before `?>`: `<?foo a?b?>` has the name `a?b`.
    fn consume_processing_instruction_name(&mut self) -> HtmlSyntaxKind {
        while let Some(byte) = self.current_byte() {
            if !is_attribute_name_byte(byte) || self.at_pi_end() {
                break;
            }
            self.advance(1);
        }

        HTML_LITERAL
    }

    /// Whether the lexer sits at the closing tag `</name>`, ignoring case the
    /// way tag names are matched everywhere else.
    ///
    /// Whitespace is allowed before the `>`, as browsers accept it. The name
    /// has to end where the tag does, so that `</pre>` does not stop a
    /// `</prefetch>` from being ordinary text.
    fn is_at_closing_tag(&self, name: &str) -> bool {
        let Some(after_name) = self
            .source
            .get(self.position..)
            .and_then(|rest| rest.strip_prefix("</"))
            .and_then(|rest| {
                let candidate = rest.get(..name.len())?;
                candidate
                    .eq_ignore_ascii_case(name)
                    .then(|| &rest[name.len()..])
            })
        else {
            return false;
        };

        after_name
            .trim_start_matches([' ', '\t', '\n', '\r', '\x0C'])
            .starts_with('>')
    }

    /// Consume an embedded language in its entirety. Stops immediately before
    /// the closing tag.
    fn consume_token_embedded_language(
        &mut self,
        _current: u8,
        lang: HtmlEmbeddedLanguage,
    ) -> HtmlSyntaxKind {
        let start = self.text_position();
        let closing_tag_name = lang.closing_tag_name(self.source);
        self.assert_current_char_boundary();
        while let Some(byte) = self.current_byte() {
            if self.is_at_closing_tag(closing_tag_name) {
                break;
            }
            self.advance_byte_or_char(byte);
        }

        if self.text_position() != start {
            HTML_LITERAL
        } else {
            // if the element is empty, we will immediately hit the closing tag.
            // we HAVE to consume something, so we start consuming the closing tag.
            self.consume_byte(T![<])
        }
    }

    /// Consume the Astro frontmatter body up to its closing `---` fence. A
    /// closing tag does not end it: `</script>` inside frontmatter is ordinary
    /// JavaScript, as it is in Astro.
    fn consume_astro_frontmatter_body(&mut self) -> HtmlSyntaxKind {
        self.assert_current_char_boundary();
        let length = JsExtent::frontmatter_length(&self.source.as_bytes()[self.position..]);
        // The lexer must make progress even if a fence sits at offset zero.
        self.advance(length.max(1));

        HTML_LITERAL
    }

    /// Consumes tokens within a double text expression ('{{...}}') until the closing
    /// delimiter is reached. Returns HTML_LITERAL for the expression content.
    fn consume_double_text_expression(&mut self, current: u8) -> HtmlSyntaxKind {
        let dispatched = lookup_byte(current);

        match dispatched {
            BEC if self.at_closing_double_text_expression() => {
                self.consume_r_double_text_expression()
            }
            LSS => self.consume_byte(T![<]),
            _ => {
                while let Some(current) = self.current_byte() {
                    if current == b'}' && self.at_closing_double_text_expression() {
                        break;
                    }
                    self.advance(1);
                }
                HTML_LITERAL
            }
        }
    }

    /// Consumes tokens within a single text expression ('{...}') while tracking nested
    /// brackets until the matching closing bracket is found.
    fn consume_single_text_expression(&mut self) -> HtmlSyntaxKind {
        // emit leading whitespace as trivia so it's not part of the expression literal
        if let Some(current) = self.current_byte()
            && lookup_byte(current) == WHS
        {
            return self.consume_newline_or_whitespaces();
        }

        let jsx = if self.options.framework == HtmlFramework::Astro {
            Jsx::Enabled { is_void_element }
        } else {
            Jsx::Disabled
        };
        let length = JsExtent::expression_length(&self.source.as_bytes()[self.position..], jsx);
        self.advance(length);

        HTML_LITERAL
    }

    /// Consumes a Svelte block expression that ends where `kind` says, before a closing `}`, or
    /// at the end of the source. Returns `ERROR_TOKEN`, without consuming anything, when the
    /// expression is empty.
    ///
    /// Only top-level code can end the expression: strings, template literals, regular
    /// expressions, comments, and nested brackets are always part of it. At the top level:
    ///
    /// - The punctuation of `kind` ends the expression.
    /// - A keyword of `kind` ends the expression when whitespace precedes it and the code
    ///   before it is a complete operand, as `items` is in `{#each items as item}`. The `as` of
    ///   a TypeScript `as const` assertion never ends it, because `const` cannot be a binding.
    /// - Markup ends the expression: a `<` with no code before it, an HTML comment, or a
    ///   line break followed by a tag. A `<` that follows code on the same line is a
    ///   comparison or a type argument.
    ///
    /// When the expression would otherwise run to its end without a delimiter, it ends at the
    /// first keyword that appears where an operand was expected, if a binding follows. This
    /// recovers `{#each items. as item}` as the expression `items.` and its binding.
    fn consume_restricted_single_text_expression(
        &mut self,
        kind: RestrictedExpressionStopAt,
    ) -> HtmlSyntaxKind {
        let source = &self.source.as_bytes()[self.position..];
        let byte_before_source = self.prev_byte();
        let mut delimited = false;
        let mut fallback = None;
        let scanned_length =
            JsExtent::expression_length_until(source, |position| match restricted_expression_stop(
                kind,
                source,
                byte_before_source,
                &position,
            ) {
                RestrictedExpressionStop::Delimiter => {
                    delimited = true;
                    true
                }
                RestrictedExpressionStop::Markup => true,
                RestrictedExpressionStop::Fallback => {
                    fallback.get_or_insert(position.offset());
                    false
                }
                RestrictedExpressionStop::Continue => false,
            });
        let length = if delimited {
            scanned_length
        } else {
            fallback.unwrap_or(scanned_length)
        };
        self.advance(length);

        if length > 0 {
            HTML_LITERAL
        } else {
            ERROR_TOKEN
        }
    }

    /// Consumes an HTML comment starting with '<!--' until the closing '-->' is found.
    /// Returns COMMENT token type.
    fn consume_comment(&mut self) -> HtmlSyntaxKind {
        // eat <!--
        self.advance(4);

        while let Some(char) = self.current_byte() {
            if self.at_end_comment() {
                // eat -->
                self.advance(3);
                return COMMENT;
            }
            self.advance_byte_or_char(char);
        }

        COMMENT
    }

    /// Consumes a comment between attributes, which only Svelte and Astro
    /// accept; elsewhere a `/` inside a tag can only open a self-closing tag.
    fn consume_js_comment_in_tag(&mut self) -> Option<HtmlSyntaxKind> {
        if !matches!(
            self.options.framework,
            HtmlFramework::Svelte | HtmlFramework::Astro
        ) {
            return None;
        }

        match self.byte_at(1).map(lookup_byte) {
            Some(SLH) => Some(self.consume_js_line_comment()),
            Some(MUL) => Some(self.consume_js_block_comment()),
            _ => None,
        }
    }

    /// Consumes a `//` single-line comment, returning COMMENT.
    /// Does NOT consume the terminating newline — it must be emitted as a
    /// separate NEWLINE trivia token to preserve leading/trailing trivia boundaries.
    fn consume_js_line_comment(&mut self) -> HtmlSyntaxKind {
        self.advance(2);
        while let Some(chr) = self.current_byte() {
            match chr {
                b'\n' | b'\r' => break,
                _ if chr.is_ascii() => self.advance(1),
                _ => {
                    let c = self.current_char_unchecked();
                    if is_linebreak(c) {
                        break;
                    }
                    self.advance(c.len_utf8());
                }
            }
        }
        COMMENT
    }

    /// Consumes a `/* */` block comment, returning COMMENT.
    fn consume_js_block_comment(&mut self) -> HtmlSyntaxKind {
        self.advance(2);
        while let Some(chr) = self.current_byte() {
            let dispatched = lookup_byte(chr);
            match dispatched {
                MUL if self.byte_at(1).map(lookup_byte) == Some(SLH) => {
                    self.advance(2);
                    return COMMENT;
                }
                IDT | ZER | DIG | WHS | COL | SLH | MIN | MUL => self.advance(1),
                _ if chr.is_ascii() => self.advance(1),
                _ => self.advance(self.current_char_unchecked().len_utf8()),
            }
        }
        self.push_diagnostic(ParseDiagnostic::new(
            "Unterminated block comment, expected `*/`",
            self.current_start..self.text_position(),
        ));
        COMMENT
    }

    /// Consume a token in the [HtmlLexContext::CdataSection] context.
    fn consume_inside_cdata(&mut self, current: u8) -> HtmlSyntaxKind {
        let dispatched = lookup_byte(current);

        match dispatched {
            BTC if self.at_end_cdata() => self.consume_cdata_end(),
            _ => {
                while let Some(char) = self.current_byte() {
                    if self.at_end_cdata() {
                        // eat ]]>
                        break;
                    }
                    self.advance_byte_or_char(char);
                }
                HTML_LITERAL
            }
        }
    }
    /// Consume a token in the [HtmlLexContext::AstroFencedCodeBlock] context until
    /// the closing `---` fence is reached.
    fn consume_astro_frontmatter(&mut self, current: u8) -> HtmlSyntaxKind {
        let dispatched = lookup_byte(current);

        match dispatched {
            WHS => self.consume_newline_or_whitespaces(),
            LSS if self.at_start_cdata() => self.consume_cdata_start(),
            // Frontmatter never starts with markup, so this is a missing fence.
            LSS => self.consume_byte(T![<]),
            MIN if self.at_frontmatter_edge() => {
                self.advance(3);
                self.after_frontmatter = true;
                T![---]
            }
            _ => self.consume_astro_frontmatter_body(),
        }
    }

    fn consume_svelte(&mut self, current: u8) -> HtmlSyntaxKind {
        let dispatched = lookup_byte(current);

        match dispatched {
            WHS => self.consume_newline_or_whitespaces(),
            BEC => self.consume_byte(T!['}']),
            PRD if self.is_at_three_dots() => self.consume_dot3(),
            PRD => self.consume_byte(T![.]),
            COM => self.consume_byte(T![,]),
            PNO => self.consume_byte(T!['(']),
            PNC => self.consume_byte(T![')']),
            BEO if self.at_svelte_block_start() => self.consume_svelte_opening_block(),
            BEO => self.consume_byte(T!['{']),
            BTO => self.consume_byte(T!['[']),
            BTC => self.consume_byte(T![']']),
            COL => self.consume_byte(T![:]),
            EQL => self.consume_byte(T![=]),
            PIP => self.consume_byte(T![|]),
            IDT => self
                .consume_language_identifier(current)
                .unwrap_or_else(|| self.consume_svelte_identifier(current)),
            _ if current == b'$' => self.consume_svelte_identifier(current),
            _ => self.consume_single_text_expression(),
        }
    }

    fn consume_svelte_literal(&mut self, current: u8) -> HtmlSyntaxKind {
        match lookup_byte(current) {
            WHS => return self.consume_newline_or_whitespaces(),
            EQL => return self.consume_byte(T![=]),
            MOR => return self.consume_byte(T![>]),
            SLH => return self.consume_byte(T![/]),
            PIP => return self.consume_byte(T![|]),
            _ => {}
        }

        while let Some(current) = self.current_byte() {
            if matches!(lookup_byte(current), WHS | EQL | MOR | SLH | PIP) {
                break;
            }
            self.advance(1);
        }

        HTML_LITERAL
    }

    /// Consumes a Svelte identifier: letters, digits, `_`, and `$`, which
    /// prefixes store subscriptions such as `$store` in `use:$store.action`.
    fn consume_svelte_identifier(&mut self, first: u8) -> HtmlSyntaxKind {
        self.assert_current_char_boundary();
        self.advance_byte_or_char(first);

        while let Some(byte) = self.current_byte() {
            if is_at_continue_identifier(byte) || byte == b'$' {
                self.advance(1);
            } else {
                break;
            }
        }

        IDENT
    }
    /// Bumps the current byte and creates a lexed token of the passed in kind.
    #[inline]
    fn consume_byte(&mut self, tok: HtmlSyntaxKind) -> HtmlSyntaxKind {
        self.advance(1);
        tok
    }

    fn consume_unexpected_character(&mut self) -> HtmlSyntaxKind {
        self.assert_at_char_boundary();

        let char = self.current_char_unchecked();
        let err = ParseDiagnostic::new(
            format!("Unexpected character `{char}`"),
            self.text_position()..self.text_position() + char.text_len(),
        );
        self.diagnostics.push(err);
        self.advance(char.len_utf8());

        ERROR_TOKEN
    }

    /// Asserts that the lexer is at a UTF8 char boundary
    #[inline]
    fn assert_at_char_boundary(&self) {
        debug_assert!(self.source.is_char_boundary(self.position));
    }

    /// Attempts to consume HTML-ish languages identifiers. If none is found, the function
    /// restores the position of the lexer and returns [None].
    fn consume_language_identifier(&mut self, first: u8) -> Option<HtmlSyntaxKind> {
        self.assert_current_char_boundary();
        let starting_position = self.position;
        const BUFFER_SIZE: usize = 14;
        let mut buffer = [0u8; BUFFER_SIZE];
        buffer[0] = first;
        let mut len = 1;

        self.advance_byte_or_char(first);

        while let Some(byte) = self.current_byte() {
            if is_at_continue_identifier(byte) {
                if len < BUFFER_SIZE {
                    buffer[len] = byte;
                    len += 1;
                }
                self.advance(1)
            } else {
                break;
            }
        }

        Some(match &buffer[..len] {
            b"debug" => DEBUG_KW,
            b"attach" => ATTACH_KW,
            b"const" => CONST_KW,
            b"render" => RENDER_KW,
            b"html" => HTML_KW,
            b"key" => KEY_KW,
            b"if" => IF_KW,
            b"else" => ELSE_KW,
            b"each" => EACH_KW,
            b"as" => AS_KW,
            b"in" => IN_KW,
            b"of" => OF_KW,
            b"await" => AWAIT_KW,
            b"then" => THEN_KW,
            b"catch" => CATCH_KW,
            b"snippet" => SNIPPET_KW,
            b"bind" => BIND_KW,
            b"transition" => TRANSITION_KW,
            b"animate" => ANIMATE_KW,
            b"out" => OUT_KW,
            b"use" => USE_KW,
            b"style" => STYLE_KW,
            b"class" => CLASS_KW,

            _ => {
                self.position = starting_position;
                return None;
            }
        })
    }

    fn consume_identifier(&mut self, first: u8, context: IdentifierContext) -> HtmlSyntaxKind {
        self.assert_current_char_boundary();

        const BUFFER_SIZE: usize = 14;
        let lowercase_buffer = matches!(
            &context,
            IdentifierContext::Doctype | IdentifierContext::None
        );
        let mut buffer = [0u8; BUFFER_SIZE];
        buffer[0] = if lowercase_buffer {
            first.to_ascii_lowercase()
        } else {
            first
        };
        let mut len = 1;

        self.advance_byte_or_char(first);

        while let Some(byte) = self.current_byte() {
            match context {
                IdentifierContext::Doctype | IdentifierContext::None => {
                    if is_attribute_name_byte(byte) {
                        if len < BUFFER_SIZE {
                            buffer[len] = byte.to_ascii_lowercase();
                            len += 1;
                        }

                        self.advance(1)
                    } else {
                        break;
                    }
                }
                IdentifierContext::Astro => {
                    if byte == b':' && is_astro_directive_keyword_bytes(&buffer[..len]) {
                        break;
                    }

                    if is_attribute_name_byte_astro(byte) {
                        if len < BUFFER_SIZE {
                            buffer[len] = byte;
                            len += 1;
                        }

                        self.advance(1)
                    } else {
                        break;
                    }
                }
                IdentifierContext::Vue => {
                    if byte == b':' && is_vue_directive_prefix_bytes(&buffer[..len]) {
                        break;
                    }

                    if is_attribute_name_byte_vue(byte) || byte == b':' {
                        if len < BUFFER_SIZE {
                            buffer[len] = byte;
                            len += 1;
                        }

                        self.advance(1)
                    } else {
                        break;
                    }
                }
                IdentifierContext::VueDirectiveArgument => {
                    if is_attribute_name_byte_vue(byte) || byte == b':' {
                        if len < BUFFER_SIZE {
                            buffer[len] = byte;
                            len += 1;
                        }

                        self.advance(1)
                    } else {
                        break;
                    }
                }
                IdentifierContext::VueVForValue => {
                    // Stop at comma, parens, space for v-for bindings
                    if is_vue_v_for_identifier_byte(byte) {
                        if len < BUFFER_SIZE {
                            buffer[len] = byte;
                            len += 1;
                        }

                        self.advance(1)
                    } else {
                        break;
                    }
                }
                IdentifierContext::Angular => {
                    if byte == b')' || byte == b']' {
                        break;
                    }

                    if is_attribute_name_byte(byte) {
                        if len < BUFFER_SIZE {
                            buffer[len] = byte;
                            len += 1;
                        }

                        self.advance(1)
                    } else {
                        break;
                    }
                }
            }
        }

        match &buffer[..len] {
            b"doctype" => DOCTYPE_KW,
            b"html" if context.is_doctype() => HTML_KW,
            b"client" if context.is_astro() && self.current_byte() == Some(b':') => CLIENT_KW,
            b"set" if context.is_astro() && self.current_byte() == Some(b':') => SET_KW,
            b"class" if context.is_astro() && self.current_byte() == Some(b':') => CLASS_KW,
            b"is" if context.is_astro() && self.current_byte() == Some(b':') => IS_KW,
            b"server" if context.is_astro() && self.current_byte() == Some(b':') => SERVER_KW,
            b"define" if context.is_astro() && self.current_byte() == Some(b':') => DEFINE_KW,
            _ => HTML_LITERAL,
        }
    }

    /// Consumes a tag-name token starting with the given byte, classifying it
    /// into a specific token kind according to `mode`:
    ///
    /// - In a framework file a PascalCase name, or any name immediately followed by
    ///   `.` (a member expression base), becomes `HTML_COMPONENT_LITERAL`.
    /// - A known HTML/SVG/MathML tag name becomes its keyword kind (e.g. `div` ->
    ///   `DIV_KW`, `circle` -> `CIRCLE_KW`, `annotation-xml` -> `ANNOTATION_XML_KW`).
    ///   HTML and MathML names are matched case-insensitively; SVG camelCase names
    ///   (e.g. `feGaussianBlur`) match by their exact spelling.
    /// - In a framework file any other name containing `-` becomes
    ///   `HTML_COMPONENT_LITERAL`.
    /// - In the component-name context (`ComponentOnly`) every name becomes
    ///   `HTML_COMPONENT_LITERAL`.
    /// - Anything else (custom elements, namespaced names, unknown tags) becomes
    ///   `HTML_UNKNOWN_TAG`.
    ///
    /// Tag names can contain alphanumeric characters, hyphens, underscores, and colons. In
    /// component contexts dots are excluded and lexed separately for member access.
    fn consume_tag_name(&mut self, first: u8, mode: TagNameMode) -> HtmlSyntaxKind {
        self.assert_current_char_boundary();

        // The longest known tag name is `feComponentTransfer` (19 bytes); anything
        // longer cannot be a known tag, so we only need to buffer up to this many
        // bytes to perform the lookup.
        const BUFFER_SIZE: usize = 24;
        let mut buffer = [0u8; BUFFER_SIZE];
        let mut len = 0;
        let mut overflow = false;
        let mut has_component_separator = false;

        // `consume_tag_name` is only entered when the current byte is a tag-name
        // byte, which is always ASCII, so buffering bytes verbatim is sound.
        buffer[0] = first;
        len += 1;
        self.advance_byte_or_char(first);

        while let Some(byte) = self.current_byte() {
            // In component-capable contexts a `.` separates member-expression parts
            // (`Foo.Bar`), so it ends the name. Otherwise (plain HTML / SVG) `.` is
            // a non-spec-compliant tag-name character we keep, matching Prettier.
            let is_name_byte =
                is_tag_name_byte(byte) || (!mode.allows_components() && byte == b'.');
            if is_name_byte {
                has_component_separator |= byte == b'-';
                if len < BUFFER_SIZE {
                    buffer[len] = byte;
                    len += 1;
                } else {
                    overflow = true;
                }
                self.advance(1)
            } else {
                break;
            }
        }

        // Component / member-expression detection.
        if mode == TagNameMode::ComponentOnly
            || (mode.allows_components()
                && (first.is_ascii_uppercase() || self.current_byte() == Some(b'.')))
        {
            return HTML_COMPONENT_LITERAL;
        }

        // Tag names are keywords. Try the exact spelling first (so case-sensitive
        // SVG names like `feGaussianBlur` match), then a lower-cased fallback (so
        // HTML names like `<DIV>` match case-insensitively). Keywords that aren't
        // tag names (e.g. the Svelte `bind` keyword) are rejected. A name too long
        // to be a known tag skips the lookup.
        let lookup = |name: &str| {
            HtmlSyntaxKind::from_keyword(name).filter(|kind| HTML_TAG_NAMES.contains(*kind))
        };
        let name = &buffer[..len];
        let kind = if overflow {
            None
        } else {
            std::str::from_utf8(name).ok().and_then(lookup).or_else(|| {
                let mut lower = [0u8; BUFFER_SIZE];
                lower[..len].copy_from_slice(name);
                lower[..len].make_ascii_lowercase();
                std::str::from_utf8(&lower[..len]).ok().and_then(lookup)
            })
        };

        // Hyphenated names are components in framework files, unless they are known
        // tags such as `annotation-xml` or `font-face`.
        match kind {
            Some(kind) => kind,
            None if mode.allows_components() && has_component_separator => HTML_COMPONENT_LITERAL,
            None => HTML_UNKNOWN_TAG,
        }
    }

    /// Consumes a quoted string literal token.
    /// Returns ERROR_TOKEN if the string is not properly terminated.
    fn consume_string_literal(&mut self, quote: u8) -> HtmlSyntaxKind {
        self.assert_current_char_boundary();
        let start = self.text_position();

        self.advance(1); // Skip over the quote
        let mut state = LexStringState::InString;

        while let Some(chr) = self.current_byte() {
            let dispatch = lookup_byte(chr);

            match dispatch {
                QOT if quote == chr => {
                    self.advance(1);
                    state = match state {
                        LexStringState::InString => LexStringState::Terminated,
                        state => state,
                    };
                    break;
                }
                // we don't need to handle IDT because it's always len 1.
                UNI => self.advance_char_unchecked(),

                _ => self.advance(1),
            }
        }

        match state {
            LexStringState::Terminated => HTML_STRING_LITERAL,
            LexStringState::InString => {
                let unterminated =
                    ParseDiagnostic::new("Missing closing quote", start..self.text_position())
                        .with_detail(
                            self.source.text_len()..self.source.text_len(),
                            "file ends here",
                        );
                self.diagnostics.push(unterminated);

                ERROR_TOKEN
            }
        }
    }

    /// Consume an attribute value that is not quoted.
    ///
    /// See: https://html.spec.whatwg.org/#attributes-2 under "Unquoted attribute value syntax"
    fn consume_unquoted_string_literal(&mut self) -> HtmlSyntaxKind {
        let mut content_started = false;
        let mut encountered_invalid = false;
        while let Some(current) = self.current_byte() {
            match current {
                // these characters safely terminate an unquoted attribute value
                b'\n' | b'\r' | b'\t' | b' ' | b'>' => break,
                // HTML5 makes these a parse error but not a terminator, which is
                // the reading Astro takes.
                b'?' | b'\'' | b'"' | b'=' | b'`'
                    if self.options.framework == HtmlFramework::Astro =>
                {
                    self.advance(1);
                    content_started = true;
                }
                // these characters are absolutely invalid in an unquoted attribute value
                b'?' | b'\'' | b'"' | b'=' | b'<' | b'`' => {
                    encountered_invalid = true;
                    break;
                }
                _ if current.is_ascii() => {
                    self.advance(1);
                    content_started = true;
                }
                _ => break,
            }
        }

        if content_started && !encountered_invalid {
            HTML_STRING_LITERAL
        } else {
            let char = self.current_char_unchecked();
            self.push_diagnostic(ParseDiagnostic::new(
                "Unexpected character in unquoted attribute value",
                self.text_position()..self.text_position() + char.text_len(),
            ));
            self.consume_unexpected_character()
        }
    }

    /// Consumes a left angle bracket '<' token, which may start a comment, CDATA section,
    /// or regular tag opening.
    fn consume_l_angle(&mut self) -> HtmlSyntaxKind {
        self.assert_byte(b'<');

        if self.at_start_comment() {
            self.consume_comment()
        } else if self.at_start_cdata() {
            self.consume_cdata_start()
        } else if self.at_pi_start() {
            self.consume_pi_start()
        } else {
            self.consume_byte(T![<])
        }
    }

    /// Consumes `<?`
    fn consume_pi_start(&mut self) -> HtmlSyntaxKind {
        self.assert_byte(b'<');

        self.advance(2);

        T![<?]
    }

    /// Consumes `?>`
    fn consume_pi_end(&mut self) -> HtmlSyntaxKind {
        self.assert_byte(b'?');

        self.advance(2);

        T![?>]
    }

    /// Consumes an opening double text expression '{{' token used for interpolation.
    fn consume_l_double_text_expression(&mut self) -> HtmlSyntaxKind {
        debug_assert!(self.at_opening_double_text_expression());
        self.advance(2);
        T!["{{"]
    }

    /// Consumes a Svelte opening block token starting with '{' followed by @, #, : or /.
    fn consume_svelte_opening_block(&mut self) -> HtmlSyntaxKind {
        debug_assert!(self.at_svelte_block_start());
        let next_byte = self.byte_at(1);
        let token = match next_byte {
            Some(b'@') => T!["{@"],
            Some(b'#') => T!["{#"],
            Some(b':') => T!["{:"],
            Some(b'/') if self.at_svelte_closing_block() => T!["{/"],
            Some(b'/') => return self.consume_byte(T!['{']),
            _ => unimplemented!(
                "Svelte block not correctly lexed. Char not expected {:?}",
                next_byte
            ),
        };
        self.advance(2);
        token
    }

    #[inline(always)]
    fn consume_dot3(&mut self) -> HtmlSyntaxKind {
        self.assert_byte(b'.');
        self.advance(3);
        T![...]
    }

    /// Consumes a closing double text expression '}}' token used for interpolation.
    fn consume_r_double_text_expression(&mut self) -> HtmlSyntaxKind {
        debug_assert!(self.at_closing_double_text_expression());
        self.advance(2);
        T!["}}"]
    }

    /// Consumes a frontmatter fence '---' token that delimits Astro frontmatter blocks.
    fn consume_frontmatter_edge(&mut self) -> HtmlSyntaxKind {
        debug_assert!(self.at_frontmatter_edge());
        self.advance(3);
        T![---]
    }

    #[inline(always)]
    fn at_start_comment(&self) -> bool {
        self.current_byte() == Some(b'<')
            && self.byte_at(1) == Some(b'!')
            && self.byte_at(2) == Some(b'-')
            && self.byte_at(3) == Some(b'-')
    }

    #[inline(always)]
    fn at_end_comment(&self) -> bool {
        self.current_byte() == Some(b'-')
            && self.byte_at(1) == Some(b'-')
            && self.byte_at(2) == Some(b'>')
    }

    #[inline(always)]
    fn at_start_cdata(&self) -> bool {
        self.current_byte() == Some(b'<')
            && self.byte_at(1) == Some(b'!')
            && self.byte_at(2) == Some(b'[')
            && self.byte_at(3) == Some(b'C')
            && self.byte_at(4) == Some(b'D')
            && self.byte_at(5) == Some(b'A')
            && self.byte_at(6) == Some(b'T')
            && self.byte_at(7) == Some(b'A')
            && self.byte_at(8) == Some(b'[')
    }
    #[inline(always)]
    fn at_end_cdata(&self) -> bool {
        self.current_byte() == Some(b']')
            && self.byte_at(1) == Some(b']')
            && self.byte_at(2) == Some(b'>')
    }
    #[inline(always)]
    fn at_frontmatter_edge(&self) -> bool {
        self.current_byte() == Some(b'-')
            && self.byte_at(1) == Some(b'-')
            && self.byte_at(2) == Some(b'-')
    }

    #[inline(always)]
    fn at_opening_double_text_expression(&self) -> bool {
        self.current_byte() == Some(b'{') && self.byte_at(1) == Some(b'{')
    }

    #[inline(always)]
    fn at_svelte_block_start(&self) -> bool {
        self.current_byte() == Some(b'{')
            && (self.byte_at(1) == Some(b'@')
                || self.byte_at(1) == Some(b'#')
                || self.byte_at(1) == Some(b':')
                || self.byte_at(1) == Some(b'/'))
    }

    /// Returns whether the `{/` at the current position starts a closing block such as `{/if}`.
    /// Otherwise the `{` opens a text expression that starts with `/`, such as a regular
    /// expression or a comment.
    ///
    /// A name followed by `}`, a line break, the end of the source, or another block opener
    /// closes a block, so a closing block with a missing `}` still parses as one.
    fn at_svelte_closing_block(&self) -> bool {
        let Some(rest) = self.source.as_bytes().get(self.position + 2..) else {
            return false;
        };
        let rest = rest.trim_ascii_start();
        if !rest.first().copied().is_some_and(is_at_start_identifier) {
            return false;
        }
        let name_length = rest
            .iter()
            .take_while(|byte| is_at_continue_identifier(**byte))
            .count();
        let after_name = &rest[name_length..];
        let next = after_name.trim_ascii_start();
        after_name[..after_name.len() - next.len()]
            .iter()
            .any(|byte| matches!(byte, b'\n' | b'\r'))
            || matches!(
                next,
                [] | [b'}', ..] | [b'{', b'@' | b'#' | b':' | b'/', ..]
            )
    }

    fn at_svelte_opening_block(&self) -> bool {
        self.options.framework == HtmlFramework::Svelte && self.at_svelte_block_start()
    }

    #[inline(always)]
    fn at_pi_start(&self) -> bool {
        self.current_byte() == Some(b'<') && self.byte_at(1) == Some(b'?')
    }

    #[inline(always)]
    fn at_pi_end(&self) -> bool {
        self.current_byte() == Some(b'?') && self.byte_at(1) == Some(b'>')
    }

    #[inline(always)]
    fn is_at_three_dots(&self) -> bool {
        self.current_byte() == Some(b'.')
            && self.byte_at(1) == Some(b'.')
            && self.byte_at(2) == Some(b'.')
    }

    #[inline(always)]
    fn at_closing_double_text_expression(&self) -> bool {
        self.current_byte() == Some(b'}') && self.byte_at(1) == Some(b'}')
    }

    #[inline(always)]
    fn at_vue_v_for_in_keyword(&self) -> bool {
        self.current_byte() == Some(b'i')
            && self.byte_at(1) == Some(b'n')
            && !self.byte_at(2).is_some_and(is_at_continue_identifier)
    }

    fn consume_vue_v_for_in_keyword(&mut self) -> HtmlSyntaxKind {
        debug_assert!(self.at_vue_v_for_in_keyword());
        self.advance(2);
        T![in]
    }

    #[inline(always)]
    fn at_vue_v_for_of_keyword(&self) -> bool {
        self.current_byte() == Some(b'o')
            && self.byte_at(1) == Some(b'f')
            && !self.byte_at(2).is_some_and(is_at_continue_identifier)
    }

    fn consume_vue_v_for_of_keyword(&mut self) -> HtmlSyntaxKind {
        debug_assert!(self.at_vue_v_for_of_keyword());
        self.advance(2);
        T![of]
    }

    /// Consumes a number in v-for expressions (like "n in 10")
    fn consume_vue_v_for_number(&mut self) -> HtmlSyntaxKind {
        while let Some(byte) = self.current_byte() {
            match lookup_byte(byte) {
                ZER | DIG => self.advance(1),
                _ => break,
            }
        }
        HTML_LITERAL
    }

    fn consume_vue_v_for_literal(&mut self) -> HtmlSyntaxKind {
        while let Some(byte) = self.current_byte() {
            let dispatched = lookup_byte(byte);
            if matches!(
                dispatched,
                WHS | QOT | PNO | PNC | COM | BTO | BTC | BEO | BEC | IDT | ZER | DIG
            ) {
                break;
            }

            self.advance_byte_or_char(byte);
        }

        HTML_LITERAL
    }

    fn at_angular_two_way_binding_start(&self) -> bool {
        self.current_byte() == Some(b'[') && self.byte_at(1) == Some(b'(')
    }

    #[inline(always)]
    fn at_angular_two_way_binding_end(&self) -> bool {
        self.current_byte() == Some(b')') && self.byte_at(1) == Some(b']')
    }

    /// Consumes the opening CDATA section marker '<![CDATA[' token.
    fn consume_cdata_start(&mut self) -> HtmlSyntaxKind {
        debug_assert!(self.at_start_cdata());

        self.advance(9);
        T!["<![CDATA["]
    }

    /// Consumes the closing CDATA section marker ']]>' token.
    fn consume_cdata_end(&mut self) -> HtmlSyntaxKind {
        debug_assert!(self.at_end_cdata());

        self.advance(3);
        T!["]]>"]
    }

    /// Consume a single block of HTML text outside of tags.
    ///
    /// We consider a "block" of text to be a sequence of words, with whitespace
    /// separating them. A block ends when there is 2 newlines, or when a special
    /// character (eg. `<`) is found.
    /// When text expressions are disabled, a curly brace extends the current block
    /// to the next `<`, even across blank lines.
    ///
    /// Spaces between words are treated the same as newlines between words in HTML,
    /// and we don't end a block when we encounter a newline. However, we do not
    /// include leading or trailing whitespace in the block, letting the lexer
    /// consume that whitespace as trivia.
    ///
    /// This makes it easier for users to suppress formatting for specific blocks
    /// of text instead of needing to suppress the entire parent element, which may
    /// not even be present if the text is at the root level.
    ///
    /// - See: <https://html.spec.whatwg.org/#space-separated-tokens>
    /// - See: <https://infra.spec.whatwg.org/#strip-leading-and-trailing-ascii-whitespace>
    fn consume_html_text(&mut self, current: u8) -> HtmlSyntaxKind {
        let mut whitespace_started = None;
        let mut seen_newlines = 0;
        let mut contains_curly = false;

        let mut closing_expression = None;
        let mut was_escaped = false;

        let dispatched = lookup_byte(current);

        match dispatched {
            BEO if self.options.text_expression.is_some() => {
                if self.options.text_expression == Some(TextExpressionKind::Double)
                    && self.at_opening_double_text_expression()
                {
                    self.consume_l_double_text_expression()
                } else {
                    self.consume_byte(T!['{'])
                }
            }
            BEC if self.options.text_expression.is_some() => {
                if self.at_closing_double_text_expression() {
                    self.consume_r_double_text_expression()
                } else {
                    self.consume_byte(T!['}'])
                }
            }
            _ => {
                while let Some(current) = self.current_byte() {
                    let dispatched = lookup_byte(current);

                    match dispatched {
                        BEO | BEC if self.options.text_expression.is_none() => {
                            contains_curly = true;
                            whitespace_started = None;
                            seen_newlines = 0;
                            self.advance(1);
                        }
                        BEO => {
                            if was_escaped {
                                self.advance(1);
                            } else {
                                break;
                            }
                        }
                        BSL => {
                            was_escaped = true;
                            whitespace_started = None;
                            self.advance(1);
                        }
                        BEC => {
                            if was_escaped {
                                self.advance(1);
                            } else {
                                if let Some(checkpoint) = closing_expression {
                                    self.rewind(checkpoint);
                                    break;
                                }
                                closing_expression = Some(self.checkpoint());
                                whitespace_started = None;
                                self.advance(1);
                            }
                        }

                        LSS => {
                            break;
                        }
                        WHS if current == b'\n' || current == b'\r' => {
                            if whitespace_started.is_none() {
                                whitespace_started = Some(self.checkpoint());
                            }
                            self.after_newline = true;
                            seen_newlines += 1;
                            if seen_newlines > 1 && !contains_curly {
                                break;
                            }
                            self.advance(1);
                        }
                        WHS => {
                            if was_escaped {
                                was_escaped = false;
                            }
                            if whitespace_started.is_none() {
                                whitespace_started = Some(self.checkpoint());
                            }
                            closing_expression = None;
                            self.advance(1);
                        }
                        _ => {
                            self.advance(1);
                            whitespace_started = None;
                            seen_newlines = 0;
                        }
                    }
                }

                if let Some(checkpoint) = whitespace_started {
                    // avoid treating the trailing whitespace as part of the token if there is any
                    self.rewind(checkpoint);
                }

                HTML_LITERAL
            }
        }
    }
}

impl<'src> Lexer<'src> for HtmlLexer<'src> {
    const NEWLINE: Self::Kind = NEWLINE;
    const WHITESPACE: Self::Kind = WHITESPACE;
    type Kind = HtmlSyntaxKind;
    type LexContext = HtmlLexContext;
    type ReLexContext = HtmlReLexContext;

    fn source(&self) -> &'src str {
        self.source
    }

    fn current(&self) -> Self::Kind {
        self.current_kind
    }

    #[inline]
    fn current_start(&self) -> TextSize {
        self.current_start
    }

    fn next_token(&mut self, context: Self::LexContext) -> Self::Kind {
        self.current_start = TextSize::from(self.position as u32);
        self.current_flags = TokenFlags::empty();

        let kind = if self.is_eof() {
            EOF
        } else {
            match self.current_byte() {
                Some(current) => match context {
                    HtmlLexContext::Regular { .. } => self.consume_token(current),
                    HtmlLexContext::InsideTag { framework } => {
                        let mode = TagNameMode::for_inside_tag(framework);
                        match framework {
                            HtmlFramework::Plain => {
                                self.consume_token_inside_tag(current, mode, true)
                            }
                            HtmlFramework::Vue => {
                                self.consume_token_inside_tag_directives(current, false, mode)
                            }
                            HtmlFramework::Svelte => {
                                self.consume_token_inside_tag_svelte(current, mode)
                            }
                            HtmlFramework::Astro => {
                                self.consume_token_inside_tag_astro(current, mode)
                            }
                            HtmlFramework::Angular => {
                                self.consume_token_inside_tag_angular(current, mode)
                            }
                        }
                    }
                    HtmlLexContext::InsideTagWithDirectives { svelte } => self
                        .consume_token_inside_tag_directives(
                            current,
                            svelte,
                            TagNameMode::ComponentOnly,
                        ),
                    HtmlLexContext::VueDirectiveArgument => {
                        self.consume_token_vue_directive_argument()
                    }
                    HtmlLexContext::VueVForValue => self.consume_token_vue_v_for_value(current),
                    HtmlLexContext::VueVForExpression(quote) => {
                        self.consume_token_vue_v_for_expression(current, quote)
                    }
                    HtmlLexContext::VueVForDefault(quote) => {
                        self.consume_token_vue_v_for_default(current, quote)
                    }
                    HtmlLexContext::AttributeValue => self.consume_token_attribute_value(current),
                    HtmlLexContext::SvelteAttributeValue => {
                        self.consume_token_svelte_attribute_value(current)
                    }
                    HtmlLexContext::SvelteTemplateChunk { quote } => {
                        self.consume_token_svelte_template_chunk(current, quote)
                    }
                    HtmlLexContext::Doctype => self.consume_token_doctype(current),
                    HtmlLexContext::ProcessingInstruction => {
                        self.consume_token_processing_instruction(current)
                    }
                    HtmlLexContext::EmbeddedLanguage(lang) => {
                        self.consume_token_embedded_language(current, lang)
                    }
                    HtmlLexContext::TextExpression(kind) => match kind {
                        TextExpressionKind::Double => self.consume_double_text_expression(current),
                        TextExpressionKind::Single => self.consume_single_text_expression(),
                    },
                    HtmlLexContext::RestrictedSingleExpression(kind) => {
                        self.consume_restricted_single_text_expression(kind)
                    }
                    HtmlLexContext::CdataSection => self.consume_inside_cdata(current),
                    HtmlLexContext::AstroFencedCodeBlock => self.consume_astro_frontmatter(current),
                    HtmlLexContext::Svelte => self.consume_svelte(current),
                    HtmlLexContext::SvelteBindingLiteral => self.consume_svelte_literal(current),
                },
                None => EOF,
            }
        };

        self.current_flags
            .set(TokenFlags::PRECEDING_LINE_BREAK, self.after_newline);
        self.current_kind = kind;

        if !kind.is_trivia() {
            self.after_newline = false;
        }

        kind
    }
    fn has_preceding_line_break(&self) -> bool {
        self.preceding_line_break
    }

    fn has_unicode_escape(&self) -> bool {
        self.current_flags.has_unicode_escape()
    }

    fn rewind(&mut self, checkpoint: LexerCheckpoint<Self::Kind>) {
        let LexerCheckpoint {
            position,
            current_start,
            current_flags,
            current_kind,
            after_line_break,
            after_whitespace: _,
            unicode_bom_length,
            diagnostics_pos,
        } = checkpoint;

        let new_pos = u32::from(position) as usize;

        self.position = new_pos;
        self.current_kind = current_kind;
        self.current_start = current_start;
        self.current_flags = current_flags;
        self.after_newline = after_line_break;
        self.unicode_bom_length = unicode_bom_length;
        self.diagnostics.truncate(diagnostics_pos as usize);
    }

    fn finish(self) -> Vec<ParseDiagnostic> {
        self.diagnostics
    }

    fn position(&self) -> usize {
        self.position
    }

    fn push_diagnostic(&mut self, diagnostic: ParseDiagnostic) {
        self.diagnostics.push(diagnostic);
    }

    #[inline]
    fn advance_char_unchecked(&mut self) {
        let c = self.current_char_unchecked();
        self.position += c.len_utf8();
    }

    #[inline]
    fn advance(&mut self, n: usize) {
        self.position += n;
    }
}

impl<'src> ReLexer<'src> for HtmlLexer<'src> {
    fn re_lex(&mut self, context: Self::ReLexContext) -> Self::Kind {
        let old_position = self.position;
        self.position = u32::from(self.current_start) as usize;

        let re_lexed_kind = match self.current_byte() {
            Some(current) => match context {
                HtmlReLexContext::Svelte => self.consume_svelte(current),
                HtmlReLexContext::HtmlText { .. } => self.consume_html_text(current),
                // Re-lexing is only used mid-tag (e.g. to split `:`/`.`), never at the
                // tag-name position, so the classification mode is irrelevant here.
                HtmlReLexContext::InsideTag => {
                    self.consume_token_inside_tag(current, TagNameMode::Html, true)
                }
                HtmlReLexContext::InsideTagAstro => {
                    self.consume_token_inside_tag_astro(current, TagNameMode::Html)
                }
                HtmlReLexContext::InsideTagSvelte => {
                    self.consume_token_inside_tag_svelte(current, TagNameMode::Html)
                }
                HtmlReLexContext::SingleCurly => self.consume_byte(T!['{']),
                HtmlReLexContext::SvelteAttributeString => self.consume_string_literal(current),
            },
            None => EOF,
        };

        if self.current() == re_lexed_kind && self.position == old_position {
            // Didn't re-lex anything. Return existing token again
            self.position = old_position;
        } else {
            self.current_kind = re_lexed_kind;
        }

        re_lexed_kind
    }
}

fn is_tag_name_byte(byte: u8) -> bool {
    // Canonical HTML tag names are specified to be case-insensitive and alphanumeric.
    // https://html.spec.whatwg.org/#elements-2
    // https://html.spec.whatwg.org/multipage/syntax.html#syntax-tag-name
    // However, custom tag names must start with a lowercase letter, but they can be followed by pretty much anything else.
    // https://html.spec.whatwg.org/#valid-custom-element-name

    // The extra characters allowed here `-`, `_`, and `:` are not usually allowed in the HTML tag name.
    // However, Prettier considers them to be valid characters in tag names, so we allow them to remain compatible.

    byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b':')
}

fn is_tag_start_byte(byte: u8) -> bool {
    // Tag names must start with an ASCII letter (not a digit)
    // https://html.spec.whatwg.org/#valid-custom-element-name
    byte.is_ascii_alphabetic()
}

fn is_attribute_name_byte(byte: u8) -> bool {
    // https://html.spec.whatwg.org/#attributes-2
    byte.is_ascii()
        && !byte.is_ascii_control()
        && !matches!(
            byte,
            b' ' | b'\t' | b'\n' | b'"' | b'\'' | b'>' | b'<' | b'/' | b'='
        )
}

fn is_attribute_name_byte_astro(byte: u8) -> bool {
    is_attribute_name_byte(byte)
}

fn is_attribute_name_byte_vue(byte: u8) -> bool {
    is_attribute_name_byte(byte) && byte != b':' && byte != b'.' && byte != b']' && byte != b'['
}

fn is_astro_directive_keyword_bytes(bytes: &[u8]) -> bool {
    matches!(
        bytes,
        b"client" | b"set" | b"class" | b"is" | b"server" | b"define"
    )
}

fn is_vue_directive_prefix_bytes(bytes: &[u8]) -> bool {
    bytes.starts_with(b"v-")
}

/// Check if a char is a linebreak (for JS-style comments in Svelte)
fn is_linebreak(chr: char) -> bool {
    matches!(chr, '\n' | '\r' | '\u{2028}' | '\u{2029}')
}

/// For v-for value identifiers: alphanumeric and underscore only
/// Stops at comma, parens, space, quotes
fn is_vue_v_for_identifier_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

/// Returns the length of the default value of a Vue `v-for` binding at the
/// start of `source`, without trailing whitespace.
///
/// The value ends at the `quote` that closes the attribute value, at a `,`,
/// `)`, `]` or `}` outside the brackets, strings, regular expressions and
/// block comments of the value, or before whitespace followed by `in` or `of`
/// and whitespace. Vue splits the value of `v-for` at that operator before it
/// parses the binding as JavaScript, even inside brackets and strings.
fn vue_v_for_default_length(source: &[u8], quote: u8) -> usize {
    let mut depth = 0usize;
    let mut state = DefaultScanState::Code;
    // The last byte of code before the current one, other than whitespace. A
    // `/` after it starts a regular expression rather than a division when it
    // is missing or an operator.
    let mut previous = None;
    let mut index = 0;
    let mut length = 0;
    while let Some(&byte) = source.get(index) {
        if byte == quote {
            break;
        }
        if byte.is_ascii_whitespace() {
            if at_vue_v_for_operator(&source[index..]) {
                break;
            }
            index += 1;
            continue;
        }
        let next = source.get(index + 1).copied();
        let escapes = byte == b'\\' && next.is_some_and(|next| next != quote);
        match state {
            DefaultScanState::String(delimiter) => {
                if escapes {
                    index += 1;
                } else if byte == delimiter {
                    state = DefaultScanState::Code;
                    previous = Some(byte);
                }
            }
            DefaultScanState::Regex { in_class } => match byte {
                _ if escapes => index += 1,
                b'[' => state = DefaultScanState::Regex { in_class: true },
                b']' => state = DefaultScanState::Regex { in_class: false },
                b'/' if !in_class => {
                    state = DefaultScanState::Code;
                    previous = Some(byte);
                }
                _ => {}
            },
            DefaultScanState::BlockComment => {
                if byte == b'*' && next == Some(b'/') {
                    index += 1;
                    state = DefaultScanState::Code;
                }
            }
            DefaultScanState::Code => {
                match byte {
                    b'/' if next == Some(b'*') => {
                        index += 1;
                        state = DefaultScanState::BlockComment;
                    }
                    b'/' if previous.is_none_or(starts_operand) => {
                        state = DefaultScanState::Regex { in_class: false };
                    }
                    b'\'' | b'"' | b'`' => state = DefaultScanState::String(byte),
                    b'(' | b'[' | b'{' => depth += 1,
                    b',' | b')' | b']' | b'}' if depth == 0 => break,
                    b')' | b']' | b'}' => depth -= 1,
                    _ => {}
                }
                if state == DefaultScanState::Code {
                    previous = Some(byte);
                }
            }
        }
        index += 1;
        length = index;
    }
    length
}

/// What the scan of the default value of a Vue `v-for` binding is inside of.
#[derive(Clone, Copy, PartialEq, Eq)]
enum DefaultScanState {
    Code,
    /// A string or template literal, closed by the given quote.
    String(u8),
    /// A regular expression literal, and whether the scan is inside one of
    /// its character classes, where `/` doesn't end it.
    Regex {
        in_class: bool,
    },
    /// A `/* */` comment.
    BlockComment,
}

/// Returns whether `byte`, the last byte of code before a `/`, leaves the
/// expression expecting an operand, so the `/` starts a regular expression.
fn starts_operand(byte: u8) -> bool {
    matches!(
        byte,
        b'(' | b'['
            | b'{'
            | b','
            | b'='
            | b':'
            | b'?'
            | b'!'
            | b'&'
            | b'|'
            | b'+'
            | b'-'
            | b'*'
            | b'%'
            | b'<'
            | b'>'
            | b'~'
            | b'^'
            | b';'
    )
}

/// Returns whether `source` starts with whitespace, followed by the `in` or
/// `of` operator of a Vue `v-for` and whitespace.
fn at_vue_v_for_operator(source: &[u8]) -> bool {
    let start = source
        .iter()
        .position(|byte| !byte.is_ascii_whitespace())
        .unwrap_or(source.len());
    let rest = &source[start..];
    start > 0
        && (rest.starts_with(b"in") || rest.starts_with(b"of"))
        && rest.get(2).is_some_and(u8::is_ascii_whitespace)
}

/// Identifiers can contain letters, numbers and `_`
fn is_at_continue_identifier(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

/// Identifiers should start with letters or `_`
fn is_at_start_identifier(byte: u8) -> bool {
    byte.is_ascii_alphabetic() || byte == b'_'
}

/// What a top-level position means for a restricted Svelte block expression.
enum RestrictedExpressionStop {
    /// The expression ends before a keyword or punctuation of the block.
    Delimiter,
    /// The expression ends before markup, unless an earlier fallback ends it first.
    Markup,
    /// A keyword where an operand was expected. The expression ends here only if no delimiter
    /// follows.
    Fallback,
    Continue,
}

/// Classifies `position` in `source`, the restricted expression being lexed. `byte_before_source`
/// is the byte that precedes `source` in the document.
fn restricted_expression_stop(
    kind: RestrictedExpressionStopAt,
    source: &[u8],
    byte_before_source: Option<u8>,
    position: &JsExpressionPosition,
) -> RestrictedExpressionStop {
    let offset = position.offset();
    let rest = position.remaining();
    let Some(&current) = rest.first() else {
        return RestrictedExpressionStop::Continue;
    };
    if kind.matches_punct(current) {
        return RestrictedExpressionStop::Delimiter;
    }
    let preceding = &source[..offset];
    if current == b'<' {
        let whitespace_before = &preceding[preceding.trim_ascii_end().len()..];
        let starts_tag = rest
            .get(1)
            .is_some_and(|byte| byte.is_ascii_alphabetic() || matches!(byte, b'/' | b'!'));
        let after_line_break = whitespace_before
            .iter()
            .any(|byte| matches!(byte, b'\n' | b'\r'));
        return if !position.has_preceding_code()
            || rest.starts_with(b"<!--")
            || (starts_tag && after_line_break)
        {
            RestrictedExpressionStop::Markup
        } else {
            RestrictedExpressionStop::Continue
        };
    }
    let byte_before = if offset == 0 {
        byte_before_source
    } else {
        preceding.last().copied()
    };
    if !is_at_start_identifier(current)
        || !byte_before.is_some_and(|byte| byte.is_ascii_whitespace())
    {
        return RestrictedExpressionStop::Continue;
    }
    let keyword_length = word_length(rest);
    if !kind.matches_keyword(&rest[..keyword_length]) {
        return RestrictedExpressionStop::Continue;
    }
    let after_keyword = &rest[keyword_length..];
    let next = after_keyword.trim_ascii_start();
    let followed_by_whitespace = next.len() < after_keyword.len();
    if position.has_preceding_code() && !position.can_end_expression() {
        let binding_follows = next
            .first()
            .is_some_and(|byte| is_at_start_identifier(*byte) || matches!(byte, b'{' | b'['));
        return if followed_by_whitespace && binding_follows {
            RestrictedExpressionStop::Fallback
        } else {
            RestrictedExpressionStop::Continue
        };
    }
    if &rest[..keyword_length] == b"as"
        && followed_by_whitespace
        && &next[..word_length(next)] == b"const"
    {
        return RestrictedExpressionStop::Continue;
    }
    RestrictedExpressionStop::Delimiter
}

/// Returns the length of the identifier at the start of `bytes`.
fn word_length(bytes: &[u8]) -> usize {
    bytes
        .iter()
        .take_while(|byte| is_at_continue_identifier(**byte))
        .count()
}

#[derive(Copy, Clone, Debug)]
enum LexStringState {
    /// Between the opening `"` and closing `"` quotes.
    InString,

    /// Properly terminated string
    Terminated,
}

impl<'src> LexerWithCheckpoint<'src> for HtmlLexer<'src> {
    fn checkpoint(&self) -> LexerCheckpoint<Self::Kind> {
        LexerCheckpoint {
            position: TextSize::from(self.position as u32),
            current_start: self.current_start,
            current_flags: self.current_flags,
            current_kind: self.current_kind,
            after_line_break: self.after_newline,
            after_whitespace: false,
            unicode_bom_length: self.unicode_bom_length,
            diagnostics_pos: self.diagnostics.len() as u32,
        }
    }
}

/// Returns whether `name` is a [void element](https://html.spec.whatwg.org/#void-elements),
/// which never has children. The keyword lookup is exact because Astro matches
/// the spec names case-sensitively: `<BR>` is a component, not a line break.
fn is_void_element(name: &[u8]) -> bool {
    std::str::from_utf8(name)
        .ok()
        .and_then(HtmlSyntaxKind::from_keyword)
        .is_some_and(|kind| VOID_ELEMENTS.contains(kind))
}
