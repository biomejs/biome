//! Lexer for [TOML 1.1](https://toml.io/en/v1.1.0).
//!
//! The same text can be a different token in a key and in a value. For example,
//! `1.5 = 1.5` assigns the float `1.5` to the key `5` of the table `1`. The
//! parser passes a [`TomlLexContext`] to say which of the two it expects.

#[rustfmt::skip]
mod tests;

use biome_diagnostics::Diagnostic;
use biome_parser::diagnostic::ParseDiagnostic;
use biome_parser::lexer::{
    LexContext, Lexer, LexerCheckpoint, LexerWithCheckpoint, ReLexer, TokenFlags,
};
use biome_rowan::SyntaxKind;
use biome_toml_syntax::{T, TextRange, TextSize, TomlSyntaxKind, TomlSyntaxKind::*};
use biome_unicode_table::{Dispatch::*, lookup_byte};
use std::borrow::Cow;

/// Selects how the lexer interprets the next token.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Default)]
pub(crate) enum TomlLexContext {
    /// Keys, table headers, and the punctuation around them.
    ///
    /// Words made of `A-Za-z0-9_-` are bare keys, and `[[`/`]]` are lexed as
    /// single tokens.
    #[default]
    Key,
    /// Values: the right-hand side of `=` and the elements of an array.
    ///
    /// Words are numbers, booleans, or date-times, and every bracket is a
    /// single token.
    Value,
}

impl LexContext for TomlLexContext {
    fn is_regular(&self) -> bool {
        matches!(self, Self::Key)
    }
}

pub(crate) struct TomlLexer<'src> {
    source: &'src str,

    /// The start byte position in the source text of the next token.
    position: usize,

    /// Byte offset of the current token from the start of the source.
    current_start: TextSize,

    current_kind: TomlSyntaxKind,

    current_flags: TokenFlags,

    /// `true` if a newline was lexed since the last non-trivia token.
    after_newline: bool,

    /// If the source starts with a Unicode BOM, this is the number of bytes for that token.
    unicode_bom_length: usize,

    diagnostics: Vec<ParseDiagnostic>,
}

impl<'src> Lexer<'src> for TomlLexer<'src> {
    const NEWLINE: Self::Kind = NEWLINE;
    const WHITESPACE: Self::Kind = WHITESPACE;

    type Kind = TomlSyntaxKind;
    type LexContext = TomlLexContext;
    type ReLexContext = TomlLexContext;

    fn source(&self) -> &'src str {
        self.source
    }

    fn current(&self) -> Self::Kind {
        self.current_kind
    }

    fn current_start(&self) -> TextSize {
        self.current_start
    }

    fn next_token(&mut self, context: Self::LexContext) -> Self::Kind {
        self.current_start = TextSize::from(self.position as u32);
        self.current_flags = TokenFlags::empty();

        let kind = match self.current_byte() {
            Some(current) => self.consume_token(current, context),
            None => EOF,
        };

        self.current_flags
            .set(TokenFlags::PRECEDING_LINE_BREAK, self.after_newline);
        self.current_kind = kind;

        if kind == NEWLINE {
            self.after_newline = true;
        } else if !kind.is_trivia() {
            self.after_newline = false;
        }

        kind
    }

    fn has_preceding_line_break(&self) -> bool {
        self.current_flags.has_preceding_line_break()
    }

    fn has_unicode_escape(&self) -> bool {
        false
    }

    fn rewind(&mut self, checkpoint: LexerCheckpoint<Self::Kind>) {
        let LexerCheckpoint {
            position,
            current_start,
            current_flags,
            current_kind,
            after_line_break,
            unicode_bom_length,
            diagnostics_pos,
            ..
        } = checkpoint;

        self.position = usize::from(position);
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

    fn current_flags(&self) -> TokenFlags {
        self.current_flags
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

impl<'src> LexerWithCheckpoint<'src> for TomlLexer<'src> {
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

impl<'src> ReLexer<'src> for TomlLexer<'src> {
    /// Lexes the current token again in `context`. The token keeps its flags,
    /// including whether it follows a line break.
    fn re_lex(&mut self, context: Self::ReLexContext) -> Self::Kind {
        self.position = usize::from(self.current_start);
        // Drop the diagnostics of the previous interpretation. The lexer
        // reports diagnostics in source order, inside the token's range.
        while self.diagnostics.last().is_some_and(|diagnostic| {
            diagnostic
                .location()
                .span
                .is_some_and(|range| range.start() >= self.current_start)
        }) {
            self.diagnostics.pop();
        }

        let kind = match self.current_byte() {
            Some(current) => self.consume_token(current, context),
            None => EOF,
        };

        self.current_kind = kind;
        kind
    }
}

impl<'src> TomlLexer<'src> {
    pub fn from_str(source: &'src str) -> Self {
        Self {
            source,
            position: 0,
            current_start: TextSize::from(0),
            current_kind: TOMBSTONE,
            current_flags: TokenFlags::empty(),
            after_newline: false,
            unicode_bom_length: 0,
            diagnostics: Vec::new(),
        }
    }

    /// Lexes the next token. Must not be called at the end of the file.
    fn consume_token(&mut self, current: u8, context: TomlLexContext) -> TomlSyntaxKind {
        match lookup_byte(current) {
            WHS => match current {
                b' ' | b'\t' => self.consume_whitespace(),
                b'\n' => self.consume_byte(NEWLINE),
                b'\r' => self.consume_carriage_return(),
                _ => self.consume_unexpected_character(),
            },
            HAS => self.consume_comment(),
            QOT if current == b'"' => self.consume_basic_string(),
            QOT => self.consume_literal_string(),
            BTO if context == TomlLexContext::Key && self.peek_byte() == Some(b'[') => {
                self.advance(2);
                T!["[["]
            }
            BTO => self.consume_byte(T!['[']),
            BTC if context == TomlLexContext::Key && self.peek_byte() == Some(b']') => {
                self.advance(2);
                T!["]]"]
            }
            BTC => self.consume_byte(T![']']),
            BEO => self.consume_byte(T!['{']),
            BEC => self.consume_byte(T!['}']),
            EQL => self.consume_byte(T![=]),
            COM => self.consume_byte(T![,]),
            IDT | ZER | DIG | MIN => match context {
                TomlLexContext::Key => self.consume_bare_key(),
                TomlLexContext::Value => self.consume_value(current),
            },
            PRD => match context {
                TomlLexContext::Key => self.consume_byte(T![.]),
                TomlLexContext::Value => self.consume_value(current),
            },
            PLS | COL if context == TomlLexContext::Value => self.consume_value(current),
            UNI if self.position == 0 => {
                if let Some((bom, bom_size)) = self.consume_potential_bom(UNICODE_BOM) {
                    self.unicode_bom_length = bom_size;
                    bom
                } else {
                    self.consume_unexpected_character()
                }
            }
            _ => self.consume_unexpected_character(),
        }
    }

    #[inline]
    fn consume_byte(&mut self, kind: TomlSyntaxKind) -> TomlSyntaxKind {
        self.advance(1);
        kind
    }

    fn consume_whitespace(&mut self) -> TomlSyntaxKind {
        self.assert_current_char_boundary();

        while matches!(self.current_byte(), Some(b' ' | b'\t')) {
            self.advance(1);
        }
        WHITESPACE
    }

    /// Consumes a `\r`, and reports it if it isn't followed by a `\n`.
    ///
    /// TOML only allows LF and CRLF as newlines:
    /// <https://toml.io/en/v1.1.0#preliminaries>
    fn consume_carriage_return(&mut self) -> TomlSyntaxKind {
        self.assert_current_char_boundary();

        if self.peek_byte() == Some(b'\n') {
            self.advance(2);
        } else {
            let start = self.text_position();
            self.advance(1);
            self.push_diagnostic(
                ParseDiagnostic::new(
                    "A carriage return must be followed by a line feed.",
                    start..self.text_position(),
                )
                .with_hint("TOML only allows LF and CRLF line endings."),
            );
        }
        NEWLINE
    }

    /// Consumes a comment up to the end of the line, and reports the control
    /// characters in it.
    ///
    /// TOML doesn't allow control characters other than tab in comments:
    /// <https://toml.io/en/v1.1.0#comment>
    fn consume_comment(&mut self) -> TomlSyntaxKind {
        self.assert_current_char_boundary();
        self.assert_byte(b'#');
        self.advance(1);

        while let Some(byte) = self.current_byte() {
            match byte {
                b'\n' => break,
                b'\r' if self.peek_byte() == Some(b'\n') => break,
                b'\t' | 0x20..=0x7E => self.advance(1),
                _ if byte >= 0x80 => self.advance_char_unchecked(),
                _ => self.consume_control_character("comments"),
            }
        }

        COMMENT
    }

    fn consume_bare_key(&mut self) -> TomlSyntaxKind {
        self.assert_current_char_boundary();

        while self.is_at_bare_key_byte() {
            self.advance(1);
        }
        TOML_BARE_KEY_LITERAL
    }

    fn consume_unexpected_character(&mut self) -> TomlSyntaxKind {
        self.assert_current_char_boundary();

        let start = self.text_position();
        let char = self.current_char_unchecked();
        self.advance_char_unchecked();

        let diagnostic = if char.is_whitespace() {
            ParseDiagnostic::new(
                format!("Unexpected whitespace character U+{:04X}.", char as u32),
                start..self.text_position(),
            )
            .with_hint("TOML only allows spaces and tabs as whitespace.")
        } else if char.is_control() {
            ParseDiagnostic::new(
                format!("Unexpected control character U+{:04X}.", char as u32),
                start..self.text_position(),
            )
        } else {
            ParseDiagnostic::new(
                format!("Unexpected character `{char}`."),
                start..self.text_position(),
            )
        };

        self.push_diagnostic(diagnostic);
        ERROR_TOKEN
    }

    /// Reports and skips a control character that isn't allowed in `place`,
    /// which is a comment or one of the kinds of string.
    ///
    /// TOML doesn't allow control characters other than tab in either of them,
    /// except for the newlines of multi-line strings:
    /// - Comments: <https://toml.io/en/v1.1.0#comment>
    /// - Strings: <https://toml.io/en/v1.1.0#string>
    #[cold]
    fn consume_control_character(&mut self, place: &str) {
        self.assert_current_char_boundary();

        let start = self.text_position();
        let char = self.current_char_unchecked();
        self.advance_char_unchecked();
        self.push_diagnostic(
            ParseDiagnostic::new(
                format!(
                    "Control character U+{:04X} isn't allowed in {place}.",
                    char as u32
                ),
                start..self.text_position(),
            )
            .with_hint("Use an escape sequence in a basic string instead."),
        );
    }

    /// Consumes a basic string, such as `"a\tb"`, or a multi-line basic string
    /// if it starts with `"""`.
    ///
    /// A basic string is surrounded by double quotes, can contain escape
    /// sequences, and must be on a single line:
    /// <https://toml.io/en/v1.1.0#string>
    fn consume_basic_string(&mut self) -> TomlSyntaxKind {
        self.assert_current_char_boundary();

        let start = self.text_position();
        self.assert_byte(b'"');

        if self.peek_byte() == Some(b'"') && self.byte_at(2) == Some(b'"') {
            self.advance(3);
            return self.consume_multiline_basic_string_body(start);
        }

        self.advance(1);

        loop {
            match self.current_byte() {
                Some(b'"') => {
                    self.advance(1);
                    break;
                }
                Some(b'\\') => self.consume_escape_sequence(false),
                None | Some(b'\n') => {
                    self.report_unterminated_string(start, "\"");
                    break;
                }
                Some(b'\r') if self.peek_byte() == Some(b'\n') => {
                    self.report_unterminated_string(start, "\"");
                    break;
                }
                Some(b'\t' | 0x20..=0x7E) => self.advance(1),
                Some(byte) if byte >= 0x80 => self.advance_char_unchecked(),
                Some(_) => self.consume_control_character("basic strings"),
            }
        }

        TOML_BASIC_STRING_LITERAL
    }

    /// Consumes the rest of a multi-line basic string, such as `"""a"""`, after
    /// its opening quotes. `start` is the position of the opening quotes.
    ///
    /// It's a basic string that can also contain newlines, and up to two
    /// consecutive double quotes without escaping them.
    fn consume_multiline_basic_string_body(&mut self, start: TextSize) -> TomlSyntaxKind {
        loop {
            match self.current_byte() {
                Some(b'"') => {
                    if self.consume_multiline_closing_quotes(b'"') {
                        break;
                    }
                }
                Some(b'\\') => self.consume_escape_sequence(true),
                Some(b'\n') => self.advance(1),
                Some(b'\r') if self.peek_byte() == Some(b'\n') => self.advance(2),
                Some(b'\t' | 0x20..=0x7E) => self.advance(1),
                Some(byte) if byte >= 0x80 => self.advance_char_unchecked(),
                Some(_) => self.consume_control_character("multi-line basic strings"),
                None => {
                    self.report_unterminated_string(start, "\"\"\"");
                    break;
                }
            }
        }

        TOML_ML_BASIC_STRING_LITERAL
    }

    /// Consumes a literal string, such as `'C:\temp'`, or a multi-line literal
    /// string if it starts with `'''`.
    ///
    /// A literal string is surrounded by single quotes, has no escape
    /// sequences, and must be on a single line:
    /// <https://toml.io/en/v1.1.0#string>
    fn consume_literal_string(&mut self) -> TomlSyntaxKind {
        self.assert_current_char_boundary();

        let start = self.text_position();
        self.assert_byte(b'\'');

        if self.peek_byte() == Some(b'\'') && self.byte_at(2) == Some(b'\'') {
            self.advance(3);
            return self.consume_multiline_literal_string_body(start);
        }

        self.advance(1);

        loop {
            match self.current_byte() {
                Some(b'\'') => {
                    self.advance(1);
                    break;
                }
                None | Some(b'\n') => {
                    self.report_unterminated_string(start, "'");
                    break;
                }
                Some(b'\r') if self.peek_byte() == Some(b'\n') => {
                    self.report_unterminated_string(start, "'");
                    break;
                }
                Some(b'\t' | 0x20..=0x7E) => self.advance(1),
                Some(byte) if byte >= 0x80 => self.advance_char_unchecked(),
                Some(_) => self.consume_control_character("literal strings"),
            }
        }

        TOML_LITERAL_STRING_LITERAL
    }

    /// Consumes the rest of a multi-line literal string, such as `'''a'''`,
    /// after its opening quotes. `start` is the position of the opening quotes.
    ///
    /// It's a literal string that can also contain newlines, and up to two
    /// consecutive single quotes.
    fn consume_multiline_literal_string_body(&mut self, start: TextSize) -> TomlSyntaxKind {
        loop {
            match self.current_byte() {
                Some(b'\'') => {
                    if self.consume_multiline_closing_quotes(b'\'') {
                        break;
                    }
                }
                Some(b'\n') => self.advance(1),
                Some(b'\r') if self.peek_byte() == Some(b'\n') => self.advance(2),
                Some(b'\t' | 0x20..=0x7E) => self.advance(1),
                Some(byte) if byte >= 0x80 => self.advance_char_unchecked(),
                Some(_) => self.consume_control_character("multi-line literal strings"),
                None => {
                    self.report_unterminated_string(start, "'''");
                    break;
                }
            }
        }

        TOML_ML_LITERAL_STRING_LITERAL
    }

    /// Consumes a run of `quote` bytes inside a multi-line string and returns
    /// `true` if the run closes the string.
    ///
    /// The body may end with one or two quotes right before the closing
    /// delimiter, so a run of three to five quotes closes the string. Longer
    /// runs are reported and still close the string.
    fn consume_multiline_closing_quotes(&mut self, quote: u8) -> bool {
        let start = self.text_position();
        let mut count = 0;
        while self.current_byte() == Some(quote) {
            self.advance(1);
            count += 1;
        }

        if count > 5 {
            self.push_diagnostic(
                ParseDiagnostic::new(
                    "Too many quotes at the end of a multi-line string.",
                    start..self.text_position(),
                )
                .with_hint(
                    "A multi-line string can end with at most two quotes before its closing delimiter.",
                ),
            );
        }

        count >= 3
    }

    fn report_unterminated_string(&mut self, start: TextSize, delimiter: &str) {
        self.push_diagnostic(
            ParseDiagnostic::new("Missing closing quote.", start..self.text_position())
                .with_detail(
                    self.text_position()..self.text_position(),
                    format!("The string should be closed with `{delimiter}` here."),
                ),
        );
    }

    /// Consumes an escape sequence that starts at the current `\`.
    ///
    /// In multi-line basic strings, a `\` followed by optional whitespace and a
    /// newline is a line-ending backslash.
    fn consume_escape_sequence(&mut self, multiline: bool) {
        let start = self.text_position();
        self.assert_byte(b'\\');
        self.advance(1);

        match self.current_byte() {
            Some(b'b' | b't' | b'n' | b'f' | b'r' | b'e' | b'"' | b'\\') => self.advance(1),
            Some(b'x') => {
                self.advance(1);
                self.consume_unicode_escape(start, 2);
            }
            Some(b'u') => {
                self.advance(1);
                self.consume_unicode_escape(start, 4);
            }
            Some(b'U') => {
                self.advance(1);
                self.consume_unicode_escape(start, 8);
            }
            Some(b' ' | b'\t' | b'\n' | b'\r') if multiline => {
                let mut offset = 0;
                while matches!(self.byte_at(offset), Some(b' ' | b'\t')) {
                    offset += 1;
                }
                match self.byte_at(offset) {
                    Some(b'\n') => self.advance(offset + 1),
                    Some(b'\r') if self.byte_at(offset + 1) == Some(b'\n') => {
                        self.advance(offset + 2)
                    }
                    _ => {
                        self.advance(offset);
                        self.push_diagnostic(
                            ParseDiagnostic::new(
                                "A line-ending backslash must only be followed by whitespace and a newline.",
                                start..self.text_position(),
                            )
                            .with_hint("Use `\\\\` to write a literal backslash."),
                        );
                    }
                }
            }
            Some(byte) => {
                if byte >= 0x80 {
                    self.advance_char_unchecked();
                } else if byte != b'\n' && byte != b'\r' {
                    self.advance(1);
                }
                self.push_diagnostic(
                    ParseDiagnostic::new("Invalid escape sequence.", start..self.text_position())
                        .with_alternatives(
                            "Expected one of the following escape sequences:",
                            &[
                                r"\b",
                                r"\t",
                                r"\n",
                                r"\f",
                                r"\r",
                                r"\e",
                                r#"\""#,
                                r"\\",
                                r"\xHH",
                                r"\uHHHH",
                                r"\UHHHHHHHH",
                            ],
                        ),
                );
            }
            None => self.push_diagnostic(ParseDiagnostic::new(
                "Invalid escape sequence.",
                start..self.text_position(),
            )),
        }
    }

    /// Consumes the `digits` hex digits of a `\x`, `\u`, or `\U` escape whose
    /// backslash is at `start`.
    fn consume_unicode_escape(&mut self, start: TextSize, digits: usize) {
        let mut value: u32 = 0;
        for _ in 0..digits {
            match self.current_byte() {
                Some(byte) if byte.is_ascii_hexdigit() => {
                    value = (value << 4) | (byte as char).to_digit(16).unwrap_or_default();
                    self.advance(1);
                }
                _ => {
                    self.push_diagnostic(ParseDiagnostic::new(
                        format!("Expected {digits} hexadecimal digits in this escape sequence."),
                        start..self.text_position(),
                    ));
                    return;
                }
            }
        }

        if char::from_u32(value).is_none() {
            self.push_diagnostic(
                ParseDiagnostic::new(
                    format!("U+{value:X} isn't a Unicode scalar value."),
                    start..self.text_position(),
                )
                .with_hint("Surrogate code points and values above U+10FFFF can't be escaped."),
            );
        }
    }

    /// Returns `true` at a byte that can be part of a bare key: `A-Za-z0-9_-`.
    #[inline]
    fn is_at_bare_key_byte(&self) -> bool {
        self.current_byte()
            .is_some_and(|byte| matches!(lookup_byte(byte), IDT | ZER | DIG | MIN))
    }

    /// Returns `true` at a byte that can be part of a number, boolean, date, or
    /// time.
    #[inline]
    fn is_at_value_byte(&self) -> bool {
        self.current_byte().is_some_and(|byte| {
            matches!(lookup_byte(byte), IDT | ZER | DIG | MIN | PLS | PRD | COL)
        })
    }

    /// Returns the value of the `count` digits at `offset` from the current
    /// position, or `None` if one of the bytes isn't a digit.
    #[inline]
    fn digits_at(&self, offset: usize, count: usize) -> Option<u32> {
        let mut value = 0;
        for offset in offset..offset + count {
            value = value * 10 + char::from(self.byte_at(offset)?).to_digit(10)?;
        }
        Some(value)
    }

    /// Consumes a number, boolean, date, or time.
    fn consume_value(&mut self, current: u8) -> TomlSyntaxKind {
        self.assert_current_char_boundary();

        if self.byte_at(4) == Some(b'-') && self.digits_at(0, 4).is_some() {
            return self.consume_date();
        }
        if self.byte_at(2) == Some(b':') && self.digits_at(0, 2).is_some() {
            return self.consume_local_time();
        }

        match current {
            b'+' | b'-' if matches!(self.peek_byte(), Some(b'i' | b'n')) => self.consume_keyword(),
            b'+' | b'-' | b'0'..=b'9' => self.consume_number(),
            _ => self.consume_keyword(),
        }
    }

    /// Consumes `true`, `false`, `inf`, or `nan`.
    fn consume_keyword(&mut self) -> TomlSyntaxKind {
        self.assert_current_char_boundary();

        let start = self.text_position();
        while self.is_at_value_byte() {
            self.advance(1);
        }

        let text = &self.source[TextRange::new(start, self.text_position())];
        let (message, hint) = match text {
            "true" => return T![true],
            "false" => return T![false],
            "inf" | "+inf" | "-inf" | "nan" | "+nan" | "-nan" => return TOML_FLOAT_LITERAL,
            _ if text.eq_ignore_ascii_case("true") || text.eq_ignore_ascii_case("false") => {
                ("Booleans must be lowercase.", "Use `true` or `false`.")
            }
            _ if text.eq_ignore_ascii_case("inf") || text.eq_ignore_ascii_case("nan") => (
                "Special float values must be lowercase.",
                "Use `inf` or `nan`.",
            ),
            _ => (
                "Invalid value.",
                "Strings must be quoted, for example `\"value\"`.",
            ),
        };

        self.consume_invalid_value(start, message, Some(hint))
    }

    /// Consumes an integer or a float, such as `-1_000` or `6.5e-3`:
    /// <https://toml.io/en/v1.1.0#integer>
    fn consume_number(&mut self) -> TomlSyntaxKind {
        self.assert_current_char_boundary();

        let start = self.text_position();
        let is_signed = matches!(self.current_byte(), Some(b'+' | b'-'));
        if is_signed {
            self.advance(1);
        }

        let has_leading_zero = match (self.current_byte(), self.peek_byte()) {
            (Some(b'0'), Some(b'x' | b'X' | b'o' | b'O' | b'b' | b'B')) => {
                return self.consume_prefixed_integer(start, is_signed);
            }
            (Some(b'0'), Some(b'0'..=b'9' | b'_')) => true,
            (Some(b'0'..=b'9'), _) => false,
            _ => return self.consume_invalid_value(start, "Invalid number.", None),
        };

        if self.consume_digits(start, 10) == ERROR_TOKEN {
            return ERROR_TOKEN;
        }

        let kind = match self.current_byte() {
            Some(b'.' | b'e' | b'E') => self.consume_fraction_and_exponent(start),
            _ => TOML_INTEGER_LITERAL,
        };
        if kind == ERROR_TOKEN {
            return ERROR_TOKEN;
        }

        if self.is_at_value_byte() {
            return self.consume_invalid_value(start, "Invalid number.", None);
        }

        if has_leading_zero {
            return self.consume_invalid_value(start, "Leading zeros aren't allowed.", None);
        }

        let text = &self.source[TextRange::new(start, self.text_position())];
        if kind == TOML_INTEGER_LITERAL && !fits_in_i64(text, 10) {
            return self.consume_invalid_value(start, INTEGER_OUT_OF_RANGE, None);
        }

        kind
    }

    /// Consumes a hexadecimal, octal, or binary integer, such as `0xFF`, after
    /// its sign. `start` is the position of the sign or the prefix.
    fn consume_prefixed_integer(&mut self, start: TextSize, is_signed: bool) -> TomlSyntaxKind {
        self.assert_byte(b'0');

        let radix = match self.peek_byte() {
            Some(b'x') => 16,
            Some(b'o') => 8,
            Some(b'b') => 2,
            _ => {
                return self.consume_invalid_value(
                    start,
                    "Integer prefixes must be lowercase.",
                    Some("Use `0x`, `0o`, or `0b`."),
                );
            }
        };
        self.advance(2);

        if is_signed {
            return self.consume_invalid_value(
                start,
                "Hexadecimal, octal, and binary integers can't have a sign.",
                None,
            );
        }

        let digits_start = self.text_position();
        if self.consume_digits(start, radix) == ERROR_TOKEN {
            return ERROR_TOKEN;
        }

        if self.is_at_value_byte() {
            return self.consume_invalid_value(start, "Invalid number.", None);
        }

        let digits = &self.source[TextRange::new(digits_start, self.text_position())];
        if !fits_in_i64(digits, radix) {
            return self.consume_invalid_value(start, INTEGER_OUT_OF_RANGE, None);
        }

        TOML_INTEGER_LITERAL
    }

    /// Consumes the fraction, the exponent, or both, of the float that starts at
    /// `start`: <https://toml.io/en/v1.1.0#float>
    fn consume_fraction_and_exponent(&mut self, start: TextSize) -> TomlSyntaxKind {
        if self.current_byte() == Some(b'.') {
            self.advance(1);
            if self.consume_digits(start, 10) == ERROR_TOKEN {
                return ERROR_TOKEN;
            }
        }

        if matches!(self.current_byte(), Some(b'e' | b'E')) {
            self.advance(1);
            if matches!(self.current_byte(), Some(b'+' | b'-')) {
                self.advance(1);
            }
            if self.consume_digits(start, 10) == ERROR_TOKEN {
                return ERROR_TOKEN;
            }
        }

        TOML_FLOAT_LITERAL
    }

    /// Consumes one or more digits in `radix` of the number that starts at
    /// `start`. The digits can have single underscores between them.
    fn consume_digits(&mut self, start: TextSize, radix: u32) -> TomlSyntaxKind {
        let digits_start = self.position;
        let mut is_after_digit = false;
        let mut has_misplaced_underscore = false;

        while let Some(byte) = self.current_byte() {
            if byte == b'_' {
                has_misplaced_underscore |= !is_after_digit;
                is_after_digit = false;
            } else if char::from(byte).is_digit(radix) {
                is_after_digit = true;
            } else {
                break;
            }
            self.advance(1);
        }

        if self.position == digits_start {
            let (message, hint) = match radix {
                16 => ("Expected hexadecimal digits.", None),
                8 => ("Expected octal digits.", None),
                2 => ("Expected binary digits.", None),
                _ => (
                    "Expected digits.",
                    Some("A decimal point and an exponent must be followed by digits."),
                ),
            };
            return self.consume_invalid_value(start, message, hint);
        }

        if has_misplaced_underscore || !is_after_digit {
            return self.consume_invalid_value(
                start,
                "An underscore must be surrounded by digits.",
                None,
            );
        }

        TOML_INTEGER_LITERAL
    }

    /// Consumes a date, which can be followed by a time and a time offset, such
    /// as `1979-05-27` or `1979-05-27T07:32:00Z`:
    /// <https://toml.io/en/v1.1.0#offset-date-time>
    fn consume_date(&mut self) -> TomlSyntaxKind {
        self.assert_current_char_boundary();

        let start = self.text_position();
        let (Some(year), Some(b'-'), Some(month), Some(b'-'), Some(day)) = (
            self.digits_at(0, 4),
            self.byte_at(4),
            self.digits_at(5, 2),
            self.byte_at(7),
            self.digits_at(8, 2),
        ) else {
            return self.consume_invalid_value(
                start,
                "Invalid date-time.",
                Some("Dates use the `YYYY-MM-DD` format."),
            );
        };
        self.advance(10);

        let has_time = match self.current_byte() {
            Some(b'T' | b't') => true,
            // The space can also be followed by a comment, as in
            // `1979-05-27 # comment`.
            Some(b' ') => self.byte_at(3) == Some(b':') && self.digits_at(1, 2).is_some(),
            _ => false,
        };

        if has_time {
            self.advance(1);
            if self.consume_time(start) == ERROR_TOKEN
                || self.consume_time_offset(start) == ERROR_TOKEN
            {
                return ERROR_TOKEN;
            }
        } else if self.is_at_value_byte() {
            return self.consume_invalid_value(
                start,
                "Invalid date-time.",
                Some("Separate the date and the time with `T` or a space."),
            );
        }

        if !(1..=12).contains(&month) {
            return self.consume_invalid_value(start, "The month must be between 01 and 12.", None);
        }

        if day < 1 || day > days_in_month(year, month) {
            return self.consume_invalid_value(start, "The day doesn't exist in this month.", None);
        }

        TOML_DATE_LITERAL
    }

    /// Consumes a time without a date, such as `07:32:00`:
    /// <https://toml.io/en/v1.1.0#local-time>
    fn consume_local_time(&mut self) -> TomlSyntaxKind {
        self.assert_current_char_boundary();

        let start = self.text_position();
        if self.consume_time(start) == ERROR_TOKEN {
            return ERROR_TOKEN;
        }

        if self.is_at_value_byte() {
            return self.consume_invalid_time(start);
        }

        TOML_TIME_LITERAL
    }

    /// Consumes the `HH:MM`, `HH:MM:SS`, or `HH:MM:SS.fraction` of the date-time
    /// or time that starts at `start`.
    fn consume_time(&mut self, start: TextSize) -> TomlSyntaxKind {
        let (Some(hour), Some(b':'), Some(minute)) =
            (self.digits_at(0, 2), self.byte_at(2), self.digits_at(3, 2))
        else {
            return self.consume_invalid_time(start);
        };
        self.advance(5);

        let mut second = 0;
        if self.current_byte() == Some(b':') {
            let Some(value) = self.digits_at(1, 2) else {
                return self.consume_invalid_time(start);
            };
            second = value;
            self.advance(3);

            if self.current_byte() == Some(b'.') {
                self.advance(1);
                if !matches!(self.current_byte(), Some(b'0'..=b'9')) {
                    return self.consume_invalid_time(start);
                }
                while matches!(self.current_byte(), Some(b'0'..=b'9')) {
                    self.advance(1);
                }
            }
        }

        // TOML allows a second of 60 for leap seconds.
        if hour > 23 || minute > 59 || second > 60 {
            return self.consume_invalid_value(start, "The time is out of range.", None);
        }

        TOML_TIME_LITERAL
    }

    /// Consumes the optional time offset, such as `Z` or `-07:00`, at the end of
    /// the date-time that starts at `start`.
    fn consume_time_offset(&mut self, start: TextSize) -> TomlSyntaxKind {
        match self.current_byte() {
            Some(b'Z' | b'z') => self.advance(1),
            Some(b'+' | b'-') => {
                let (Some(hours), Some(b':'), Some(minutes)) =
                    (self.digits_at(1, 2), self.byte_at(3), self.digits_at(4, 2))
                else {
                    return self.consume_invalid_time_offset(start);
                };
                self.advance(6);

                if hours > 23 || minutes > 59 {
                    return self.consume_invalid_value(
                        start,
                        "The time offset is out of range.",
                        None,
                    );
                }
            }
            _ if self.is_at_value_byte() => return self.consume_invalid_time(start),
            _ => {}
        }

        if self.is_at_value_byte() {
            return self.consume_invalid_time_offset(start);
        }

        TOML_DATE_LITERAL
    }

    #[cold]
    fn consume_invalid_time_offset(&mut self, start: TextSize) -> TomlSyntaxKind {
        self.consume_invalid_value(
            start,
            "Invalid date-time.",
            Some("Time offsets use the `Z` or `+HH:MM` format."),
        )
    }

    #[cold]
    fn consume_invalid_time(&mut self, start: TextSize) -> TomlSyntaxKind {
        self.consume_invalid_value(
            start,
            "Invalid time.",
            Some("Times use the `HH:MM:SS` format, optionally followed by a fraction."),
        )
    }

    /// Consumes the rest of the invalid value that starts at `start`, so it's a
    /// single token, and reports the whole value.
    #[cold]
    fn consume_invalid_value(
        &mut self,
        start: TextSize,
        message: &str,
        hint: Option<&str>,
    ) -> TomlSyntaxKind {
        while self.is_at_value_byte() {
            self.advance(1);
        }

        let mut diagnostic = ParseDiagnostic::new(message, start..self.text_position());
        if let Some(hint) = hint {
            diagnostic = diagnostic.with_hint(hint);
        }
        self.push_diagnostic(diagnostic);

        ERROR_TOKEN
    }
}

const INTEGER_OUT_OF_RANGE: &str = "This integer doesn't fit in a 64-bit signed integer.";

/// Returns `true` if the integer in `text`, which can have underscores, fits in
/// an [`i64`].
fn fits_in_i64(text: &str, radix: u32) -> bool {
    let digits = if text.contains('_') {
        Cow::Owned(text.replace('_', ""))
    } else {
        Cow::Borrowed(text)
    };
    i64::from_str_radix(&digits, radix).is_ok()
}

fn days_in_month(year: u32, month: u32) -> u32 {
    match month {
        2 if year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400)) => {
            29
        }
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}
