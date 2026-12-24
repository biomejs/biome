use crate::jsdoc_comment::last_jsdoc_piece;
use biome_js_syntax::{JsLanguage, JsSyntaxNode};
use biome_rowan::{SyntaxTriviaPiece, TextRange, TextSize};

/// Returns the JSDoc comment that documents the code starting at `node`: the
/// closest one in the leading trivia of its first token.
pub fn jsdoc_comment_before(node: &JsSyntaxNode) -> Option<SyntaxTriviaPiece<JsLanguage>> {
    last_jsdoc_piece(&node.first_token()?)
}

/// A JSDoc comment parsed into its description and its block tags.
///
/// Every part is a range in the document of the comment, so parsing copies
/// no text. The methods that read text take `source`, the text of that
/// document, and the text of a part is `&source[range]`.
///
/// ```
/// use biome_jsdoc_comment::Jsdoc;
/// use biome_rowan::TextSize;
///
/// let source = "/** @param {string} [color=\"red\"] - The color. */";
/// let jsdoc = Jsdoc::from_text(source, TextSize::default());
///
/// let tag = &jsdoc.tags[0];
/// assert_eq!(&source[tag.name], "param");
/// assert_eq!(&source[tag.type_expression.unwrap()], "string");
/// let subject = tag.subject.unwrap();
/// assert_eq!(&source[subject.name], "color");
/// assert!(subject.optional);
/// assert_eq!(&source[subject.default.unwrap()], "\"red\"");
/// assert_eq!(&source[tag.description.range], "The color.");
/// ```
///
/// See <https://jsdoc.app/> for the JSDoc reference.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Jsdoc {
    /// The range of the comment, from `/**` to `*/`.
    pub range: TextRange,
    /// The text before the first block tag.
    pub description: JsdocText,
    /// The block tags, in the order they are written.
    pub tags: Vec<JsdocTag>,
}

/// A block tag, such as `@param {string} [color="red"] - The color.`, with
/// the lines that follow it until the next block tag.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct JsdocTag {
    /// The range of the tag, from its `@` to the end of its last line.
    pub range: TextRange,
    /// The range of the name of the tag without `@`, such as `param`.
    pub name: TextRange,
    /// The range of the type between braces, such as `string` in
    /// `@param {string} color`.
    pub type_expression: Option<TextRange>,
    /// The name that a tag such as `@param`, `@property` or `@typedef`
    /// documents.
    pub subject: Option<JsdocSubject>,
    /// The text after the type and the subject, without a `-` that separates
    /// it from them. The code of an `@example` keeps its indentation.
    pub description: JsdocText,
}

/// The name that a tag documents, such as `color` in `@param [color="red"]`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct JsdocSubject {
    /// The range of the name.
    pub name: TextRange,
    /// Whether the name is written between brackets, as in `[color]`.
    pub optional: bool,
    /// The range of the default value written after `=` between the brackets.
    pub default: Option<TextRange>,
}

/// Text of a JSDoc comment, which can span lines of the comment.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct JsdocText {
    /// The range from the first character of the text, after the blank lines
    /// and the `*` that precede it, to its last character.
    pub range: TextRange,
}

/// The tags whose text starts with the name they document, after an optional
/// type.
const TAGS_WITH_SUBJECT: &[&str] = &[
    "arg", "argument", "callback", "param", "prop", "property", "template", "typedef",
];

impl Jsdoc {
    /// Parses the JSDoc comment `piece`, with the ranges of its parts in the
    /// document of the comment.
    pub fn from_trivia(piece: &SyntaxTriviaPiece<JsLanguage>) -> Self {
        Self::from_text(piece.text(), piece.text_range().start())
    }

    /// Parses `comment`, the text of a JSDoc comment with its `/**` and `*/`,
    /// which starts at `start` in its document.
    ///
    /// A line that starts with `@` followed by a letter starts a block tag,
    /// unless it is inside a code block fenced with three backticks. The text
    /// right after `/**` keeps a `*` it starts with, as in the list of
    /// `/** * item */`.
    pub fn from_text(comment: &str, start: TextSize) -> Self {
        let source = Comment {
            text: comment,
            start,
        };
        let body = comment.strip_prefix("/**").unwrap_or(comment);
        let body = body.strip_suffix("*/").unwrap_or(body);

        let mut description_end = body.len();
        let mut tags = Vec::new();
        // The byte offset in `body` of the `@` of the tag being read.
        let mut tag_start = None;
        let mut is_in_code_block = false;
        let mut line_start = 0;
        for (index, line) in body.split_inclusive('\n').enumerate() {
            let after_prefix = if index == 0 {
                line
            } else {
                strip_line_prefix(line)
            };
            let content = after_prefix.trim_start();
            let content_start = line_start + line.len() - content.len();

            let starts_tag = !is_in_code_block
                && content
                    .strip_prefix('@')
                    .is_some_and(|tag| tag.starts_with(char::is_alphabetic));
            if starts_tag {
                match tag_start {
                    Some(start) => {
                        tags.push(JsdocTag::from_text(&source, &body[start..content_start]));
                    }
                    None => description_end = content_start,
                }
                tag_start = Some(content_start);
            }
            // A line can open and close a fence, as in ```` ```ts ``` ````.
            if content.matches("```").count() % 2 == 1 {
                is_in_code_block = !is_in_code_block;
            }
            line_start += line.len();
        }
        if let Some(start) = tag_start {
            tags.push(JsdocTag::from_text(&source, &body[start..]));
        }

        Self {
            range: TextRange::at(start, TextSize::of(comment)),
            description: JsdocText::new(&source, &body[..description_end]),
            tags,
        }
    }

    /// Returns the `@param`, `@arg` or `@argument` tag that documents the
    /// parameter `name`.
    pub fn parameter(&self, source: &str, name: &str) -> Option<&JsdocTag> {
        self.tags.iter().find(|tag| {
            tag.is_parameter(source)
                && tag
                    .subject
                    .is_some_and(|subject| &source[subject.name] == name)
        })
    }
}

impl JsdocTag {
    /// Parses a tag from `text`, a slice of `comment` that starts with the
    /// `@` of the tag and ends before the next tag.
    ///
    /// The type and the subject can be on the lines after the name of the
    /// tag. The text of an `@example` is kept as written.
    fn from_text(comment: &Comment, text: &str) -> Self {
        let after_at = &text[1..];
        let name_end = after_at
            .find(|character: char| character.is_whitespace() || character == '{')
            .unwrap_or(after_at.len());
        let (name, mut rest) = after_at.split_at(name_end);
        let range = comment.range_of(trim_blank_end(text));
        if name == "example" {
            return Self {
                range,
                name: comment.range_of(name),
                type_expression: None,
                subject: None,
                description: JsdocText::new(comment, rest),
            };
        }
        rest = skip_blank(rest);

        // `{@link Palette}` at the start of the text is an inline tag, not a
        // type.
        let type_expression = if rest.starts_with('{') && !rest.starts_with("{@") {
            closing_bracket(rest, '{', '}').map(|end| {
                let type_expression = comment.range_of(rest[1..end].trim());
                rest = skip_blank(&rest[end + 1..]);
                type_expression
            })
        } else {
            None
        };

        let subject = if TAGS_WITH_SUBJECT.contains(&name) && !rest.is_empty() {
            if rest.starts_with('[') {
                // A bracket that isn't closed, as in `@property [`, doesn't
                // give a name.
                closing_bracket(rest, '[', ']').map(|end| {
                    let (subject, default) = match rest[1..end].split_once('=') {
                        Some((subject, default)) => {
                            (subject, Some(comment.range_of(default.trim())))
                        }
                        None => (&rest[1..end], None),
                    };
                    rest = &rest[end + 1..];
                    JsdocSubject {
                        name: comment.range_of(subject.trim()),
                        optional: true,
                        default,
                    }
                })
            } else {
                let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
                let (subject, after_subject) = rest.split_at(end);
                rest = after_subject;
                Some(JsdocSubject {
                    name: comment.range_of(subject),
                    optional: false,
                    default: None,
                })
            }
        } else {
            None
        };

        rest = skip_blank(rest);
        if let Some(after_dash) = rest.strip_prefix('-').filter(|after_dash| {
            after_dash.is_empty() || after_dash.starts_with(char::is_whitespace)
        }) {
            rest = skip_blank(after_dash);
        }

        Self {
            range,
            name: comment.range_of(name),
            type_expression,
            subject,
            description: JsdocText::new(comment, rest),
        }
    }

    /// Returns whether the tag documents a parameter of a function.
    pub fn is_parameter(&self, source: &str) -> bool {
        matches!(&source[self.name], "param" | "arg" | "argument")
    }
}

impl JsdocText {
    /// Creates the text that `text`, a slice of `comment`, holds after its
    /// blank lines.
    fn new(comment: &Comment, text: &str) -> Self {
        let text = trim_blank_end(text);
        // The first line keeps what comes after the spaces that start it. A
        // later line keeps what comes after its `*` and one space, so the code
        // of an example keeps its indentation.
        let mut content = text.trim_start_matches([' ', '\t', '\r']);
        while let Some(next_line) = content.strip_prefix('\n') {
            let line = strip_line_prefix(next_line);
            let blank = line.trim_start_matches([' ', '\t', '\r']);
            content = if blank.is_empty() || blank.starts_with('\n') {
                blank
            } else {
                line
            };
        }
        Self {
            range: comment.range_of(content),
        }
    }

    /// Returns the lines of the text in `source`: the first line as it is,
    /// and each later line without the spaces, the `*` and the one space
    /// that start it.
    pub fn lines<'a>(&self, source: &'a str) -> impl Iterator<Item = &'a str> + 'a {
        let text = &source[self.range];
        let mut lines = text.split('\n');
        let first_line = lines.next().filter(|_| !text.is_empty());
        first_line
            .into_iter()
            .chain(lines.map(strip_line_prefix))
            .map(str::trim_end)
    }

    pub fn is_empty(&self) -> bool {
        self.range.is_empty()
    }
}

/// The text of a comment and where it starts in its document.
struct Comment<'a> {
    text: &'a str,
    start: TextSize,
}

impl Comment<'_> {
    /// Returns the range in the document of `slice`, a slice of the text of
    /// the comment.
    fn range_of(&self, slice: &str) -> TextRange {
        let offset = slice.as_ptr() as usize - self.text.as_ptr() as usize;
        debug_assert!(
            offset + slice.len() <= self.text.len(),
            "the slice should be part of the comment"
        );
        TextRange::at(
            self.start + TextSize::from(offset as u32),
            TextSize::of(slice),
        )
    }
}

/// Returns `line` without the spaces, the `*` and the one space that start
/// it.
fn strip_line_prefix(line: &str) -> &str {
    let content = line.trim_start();
    content
        .strip_prefix('*')
        .map_or(content, |rest| rest.strip_prefix(' ').unwrap_or(rest))
}

/// Returns `text` without the blank lines and spaces that end it. A line with
/// only the `*` that starts it is blank.
fn trim_blank_end(text: &str) -> &str {
    let mut text = text.trim_end();
    while let Some(line_break) = text.rfind('\n') {
        if text[line_break + 1..].trim_start() != "*" {
            break;
        }
        text = text[..line_break].trim_end();
    }
    text
}

/// Returns `text` without the spaces and line breaks that start it, and
/// without the `*` that starts each line it skips.
fn skip_blank(text: &str) -> &str {
    let mut rest = text.trim_start_matches([' ', '\t', '\r']);
    while let Some(next_line) = rest.strip_prefix('\n') {
        let content = next_line.trim_start_matches([' ', '\t']);
        rest = content
            .strip_prefix('*')
            .unwrap_or(content)
            .trim_start_matches([' ', '\t', '\r']);
    }
    rest
}

/// Returns the byte index of the bracket that closes the `open` bracket that
/// `text` starts with, counting the brackets nested in it.
fn closing_bracket(text: &str, open: char, close: char) -> Option<usize> {
    let mut depth = 0;
    for (index, character) in text.char_indices() {
        if character == open {
            depth += 1;
        } else if character == close {
            depth -= 1;
            if depth == 0 {
                return Some(index);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use biome_js_parser::{JsParserOptions, parse};
    use biome_js_syntax::JsSyntaxKind::JS_FUNCTION_DECLARATION;
    use biome_languages::JsFileSource;

    fn parse_text(comment: &str) -> Jsdoc {
        Jsdoc::from_text(comment, TextSize::default())
    }

    /// Returns the lines of `text` in `source`, joined with line breaks.
    fn joined(text: JsdocText, source: &str) -> String {
        let lines: Vec<_> = text.lines(source).collect();
        lines.join("\n")
    }

    /// Returns the name, type, subject name and description of each tag of
    /// `jsdoc`, parsed from `source`.
    fn tag_parts<'a>(
        jsdoc: &Jsdoc,
        source: &'a str,
    ) -> Vec<(&'a str, Option<&'a str>, Option<&'a str>, String)> {
        jsdoc
            .tags
            .iter()
            .map(|tag| {
                (
                    &source[tag.name],
                    tag.type_expression.map(|range| &source[range]),
                    tag.subject.map(|subject| &source[subject.name]),
                    joined(tag.description, source),
                )
            })
            .collect()
    }

    #[test]
    fn parses_the_description_and_the_tags() {
        let comment = "/**\n\
             \x20* Paints a color.\n\
             \x20*\n\
             \x20* Uses the current {@link Palette}.\n\
             \x20* @param {string} color - The color to paint.\n\
             \x20* @param {number} [size=1] The size,\n\
             \x20*   in pixels.\n\
             \x20* @returns {void} Nothing.\n\
             \x20* @deprecated\n\
             \x20*/";
        let jsdoc = parse_text(comment);

        assert_eq!(
            joined(jsdoc.description, comment),
            "Paints a color.\n\nUses the current {@link Palette}."
        );
        let size = jsdoc.tags[1].subject.unwrap();
        assert_eq!(
            (
                &comment[size.name],
                size.optional,
                size.default.map(|range| &comment[range])
            ),
            ("size", true, Some("1"))
        );
        assert_eq!(
            tag_parts(&jsdoc, comment),
            [
                (
                    "param",
                    Some("string"),
                    Some("color"),
                    String::from("The color to paint.")
                ),
                (
                    "param",
                    Some("number"),
                    Some("size"),
                    String::from("The size,\n  in pixels.")
                ),
                ("returns", Some("void"), None, String::from("Nothing.")),
                ("deprecated", None, None, String::new()),
            ]
        );
    }

    #[test]
    fn records_the_range_of_each_part() {
        let comment = "/**\n\
             \x20* Paints a color.\n\
             \x20* @param {number} [size=1] The size,\n\
             \x20*   in pixels.\n\
             \x20*/";
        let start = TextSize::from(100);
        let jsdoc = Jsdoc::from_text(comment, start);
        // Returns the text that `range` covers in `comment`.
        let text_at = |range: TextRange| &comment[range - start];

        assert_eq!(jsdoc.range, TextRange::at(start, TextSize::of(comment)));
        assert_eq!(text_at(jsdoc.description.range), "Paints a color.");
        let tag = &jsdoc.tags[0];
        assert_eq!(
            text_at(tag.range),
            "@param {number} [size=1] The size,\n *   in pixels."
        );
        assert_eq!(text_at(tag.name), "param");
        assert_eq!(text_at(tag.type_expression.unwrap()), "number");
        let subject = tag.subject.unwrap();
        assert_eq!(text_at(subject.name), "size");
        assert_eq!(text_at(subject.default.unwrap()), "1");
        assert_eq!(text_at(tag.description.range), "The size,\n *   in pixels.");
    }

    #[test]
    fn records_the_ranges_of_a_comment_in_its_document() {
        let source =
            "const colors = 1;\n/** @param color The color. */\nfunction paint(color) {}\n";
        let root = parse(
            source,
            JsFileSource::js_module(),
            JsParserOptions::default(),
        );
        let function = root
            .syntax()
            .descendants()
            .find(|node| node.kind() == JS_FUNCTION_DECLARATION)
            .unwrap();
        let piece = jsdoc_comment_before(&function).unwrap();
        let jsdoc = Jsdoc::from_trivia(&piece);

        assert_eq!(&source[jsdoc.range], "/** @param color The color. */");
        let tag = jsdoc.parameter(source, "color").unwrap();
        assert_eq!(&source[tag.subject.unwrap().name], "color");
        assert_eq!(&source[tag.description.range], "The color.");
    }

    #[test]
    fn parses_a_comment_on_a_single_line() {
        let comment = "/** @param color The color. */";
        let jsdoc = parse_text(comment);

        assert!(jsdoc.description.is_empty());
        assert_eq!(
            tag_parts(&jsdoc, comment),
            [("param", None, Some("color"), String::from("The color."))]
        );
    }

    #[test]
    fn keeps_the_indentation_of_an_example() {
        let comment = "/**\n\
             \x20* @example\n\
             \x20*   if (dark) {\n\
             \x20*     paint(\"black\");\n\
             \x20*   }\n\
             \x20*/";
        let jsdoc = parse_text(comment);

        assert_eq!(
            joined(jsdoc.tags[0].description, comment),
            "  if (dark) {\n    paint(\"black\");\n  }"
        );
    }

    #[test]
    fn reads_no_tag_in_a_fenced_code_block() {
        let comment = "/**\n\
             \x20* This is a comment, `@xxx` isn't a tag.\n\
             \x20*\n\
             \x20* @example ```ts\n\
             \x20* // @comment\n\
             \x20* @decoratorInComment\n\
             \x20* class Foo {}\n\
             \x20* ```\n\
             \x20*/";
        let jsdoc = parse_text(comment);

        assert_eq!(jsdoc.tags.len(), 1);
        assert_eq!(
            joined(jsdoc.tags[0].description, comment),
            "```ts\n// @comment\n@decoratorInComment\nclass Foo {}\n```"
        );
    }

    #[test]
    fn parses_nested_braces_and_brackets() {
        let comment = "/** @param {{ dark: boolean }} [theme={ dark: true }] - The theme. */";
        let jsdoc = parse_text(comment);

        let tag = &jsdoc.tags[0];
        assert_eq!(&comment[tag.type_expression.unwrap()], "{ dark: boolean }");
        let subject = tag.subject.unwrap();
        assert_eq!(
            (
                &comment[subject.name],
                subject.optional,
                subject.default.map(|range| &comment[range])
            ),
            ("theme", true, Some("{ dark: true }"))
        );
        assert_eq!(joined(tag.description, comment), "The theme.");
    }

    #[test]
    fn finds_the_tag_of_a_parameter() {
        let comment = "/**\n * @property color The property.\n * @arg color The argument.\n */";
        let jsdoc = parse_text(comment);

        assert_eq!(
            jsdoc
                .parameter(comment, "color")
                .map(|tag| joined(tag.description, comment)),
            Some(String::from("The argument."))
        );
        assert_eq!(jsdoc.parameter(comment, "size"), None);
    }

    #[test]
    fn reads_an_at_sign_without_a_name_as_text() {
        let comment = "/**@*/";
        let jsdoc = parse_text(comment);

        assert_eq!(joined(jsdoc.description, comment), "@");
        assert!(jsdoc.tags.is_empty());
    }

    // The cases below match how the JSDoc parser of oxc reads descriptions,
    // tags, types and subjects, with two intended differences: the text of a
    // tag doesn't keep the `-` that separates it from the subject, and `/***`
    // doesn't start a JSDoc comment. The cases come from
    // https://github.com/oxc-project/oxc/blob/bac203189f79d1d593e4eebaca18cdaa40a58add/crates/oxc_semantic/src/jsdoc.rs.

    #[test]
    fn parses_descriptions() {
        for (comment, description, tag_count) in [
            ("/** single line @k1 c1 @k2 */", "single line @k1 c1 @k2", 0),
            (
                "/**\n * multi\n * line\n * @k1 c1a\n * c1b\n * @k2 c2\n * @k3 c3a\n * c3b\n */",
                "multi\nline",
                3,
            ),
            ("/** * list */", "* list", 0),
            ("/**\n * * x\n ** y\n */", "* x\n* y", 0),
            ("/** <- trim -> */", "<- trim ->", 0),
            (
                "/**\n * <- omit this, keep this -> *\n */",
                "<- omit this, keep this -> *",
                0,
            ),
            (
                "/**\nthis is\ncomment {@link link} ...\n@x\n*/",
                "this is\ncomment {@link link} ...",
                1,
            ),
            (
                "/**\n * 日本語とか\n * multibyte文字はどう⁉️\n */",
                "日本語とか\nmultibyte文字はどう⁉️",
                0,
            ),
            (
                "/**\nhello {@see inline} source {@a 2}\n*/",
                "hello {@see inline} source {@a 2}",
                0,
            ),
            ("/** ハロー @comment だよ*/", "ハロー @comment だよ", 0),
        ] {
            let jsdoc = parse_text(comment);
            assert_eq!(
                joined(jsdoc.description, comment),
                description,
                "{comment:?}"
            );
            assert_eq!(jsdoc.tags.len(), tag_count, "{comment:?}");
        }
    }

    #[test]
    fn parses_the_name_and_the_text_of_a_tag() {
        for (comment, name, description) in [
            (
                "/**\n * multi\n * line\n * @k3 c3a\n * c3b\n */",
                "k3",
                "c3a\nc3b",
            ),
            ("/**@k5 c5 w/ {@inline}!*/", "k5", "c5 w/ {@inline}!"),
            ("/**@k6 */", "k6", ""),
            ("/** @あいう え */", "あいう", "え"),
            ("/**\n * @k2 c2a\n * c2b\n *\n */", "k2", "c2a\nc2b"),
            (
                "/**\n * Has single quote ' in comment\n * @k5 c5\n */",
                "k5",
                "c5",
            ),
            (
                "/**\n * @import {T} from '@k6'\n */",
                "import",
                "from '@k6'",
            ),
        ] {
            let jsdoc = parse_text(comment);
            let tag = &jsdoc.tags[0];
            assert_eq!(&comment[tag.name], name, "{comment:?}");
            assert_eq!(joined(tag.description, comment), description, "{comment:?}");
        }
    }

    #[test]
    fn parses_the_type_of_a_tag() {
        for (comment, type_expression) in [
            ("/** @returns */", None),
            ("/** @returns {t1} */", Some("t1")),
            ("/** @returns {} */", Some("")),
            ("/** @returns\n{t2} */", Some("t2")),
            ("/** @returns { t3  } */", Some("t3")),
            ("/** @returns x{t4}y */", None),
            ("/** @returns {t5}} */", Some("t5")),
            ("/** @returns  */", None),
            ("/** @returns x */", None),
            ("/** @returns { */", None),
            ("/** @returns {t9 */", None),
            ("/** @returns {{t10} */", None),
            ("/** @see {@link Palette} for the colors. */", None),
        ] {
            let jsdoc = parse_text(comment);
            assert_eq!(
                jsdoc.tags[0].type_expression.map(|range| &comment[range]),
                type_expression,
                "{comment:?}"
            );
        }
    }

    #[test]
    fn parses_the_type_subject_and_text_of_a_tag() {
        for (comment, type_expression, subject_name, description) in [
            ("/** @param */", None, None, ""),
            ("/** @param\n\n*/", None, None, ""),
            ("/** @param {t1} n1 c1 */", Some("t1"), Some("n1"), "c1"),
            ("/** @param {t2} n2*/", Some("t2"), Some("n2"), ""),
            ("/** @param n3 c3 */", None, Some("n3"), "c3"),
            ("/** @param n4 c4\n...*/", None, Some("n4"), "c4\n..."),
            (
                "/** @param  {t5}  n5  - c5 */",
                Some("t5"),
                Some("n5"),
                "c5",
            ),
            ("/** @param\n{t6}\nn6\nc6 */", Some("t6"), Some("n6"), "c6"),
            (
                "/** @param\n\n{t7}\n\nn7\n\nc7 */",
                Some("t7"),
                Some("n7"),
                "c7",
            ),
            (
                "/**\n * @param\n * {t8}\n * n8\n * c8\n */",
                Some("t8"),
                Some("n8"),
                "c8",
            ),
            ("/** @param {t9} */", Some("t9"), None, ""),
            ("/** @param n10 */", None, Some("n10"), ""),
            ("/** @property n[].n11 */", None, Some("n[].n11"), ""),
            ("/** @property n.n12 */", None, Some("n.n12"), ""),
            (
                r#"/** @property [cfg.n13="default value"] */"#,
                None,
                Some("cfg.n13"),
                "",
            ),
            (
                "/** @property {t14} [n = 14] c14 */",
                Some("t14"),
                Some("n"),
                "c14",
            ),
            (
                "/** @param {t15} [n15] - opt */",
                Some("t15"),
                Some("n15"),
                "opt",
            ),
            ("/** @param {t16}a */", Some("t16"), Some("a"), ""),
            (
                "/** @param entries Entries in the {@link SearchableMap} */",
                None,
                Some("entries"),
                "Entries in the {@link SearchableMap}",
            ),
            (
                "/** @param bar - With braces {} */",
                None,
                Some("bar"),
                "With braces {}",
            ),
            (
                "/** @param {string} name See {@link Foo} */",
                Some("string"),
                Some("name"),
                "See {@link Foo}",
            ),
            ("/**@property [\n*/", None, None, "["),
        ] {
            let jsdoc = parse_text(comment);
            let tag = &jsdoc.tags[0];
            assert_eq!(
                tag.type_expression.map(|range| &comment[range]),
                type_expression,
                "{comment:?}"
            );
            assert_eq!(
                tag.subject.map(|subject| &comment[subject.name]),
                subject_name,
                "{comment:?}"
            );
            assert_eq!(joined(tag.description, comment), description, "{comment:?}");
        }
    }

    #[test]
    fn parses_a_typedef_and_its_properties() {
        let comment = "/**\n\
             \x20* @typedef {Object} User - a User account\n\
             \x20* @property {string} displayName - the name used to show the user\n\
             \x20* @property {number} id - a unique id\n\
             \x20*/";
        let jsdoc = parse_text(comment);

        assert!(jsdoc.description.is_empty());
        assert_eq!(
            tag_parts(&jsdoc, comment),
            [
                (
                    "typedef",
                    Some("Object"),
                    Some("User"),
                    String::from("a User account")
                ),
                (
                    "property",
                    Some("string"),
                    Some("displayName"),
                    String::from("the name used to show the user")
                ),
                (
                    "property",
                    Some("number"),
                    Some("id"),
                    String::from("a unique id")
                ),
            ]
        );
    }

    #[test]
    fn parses_tags_with_multibyte_text() {
        let comment = "/**\n\
             \x20* flat tree data on expanded state\n\
             \x20*\n\
             \x20* @export\n\
             \x20* @template T\n\
             \x20* @param {*} data : table data\n\
             \x20* @param {string} childrenColumnName : 指定树形结构的列名\n\
             \x20* @param {Set<Key>} expandedKeys : 展开的行对应的keys\n\
             \x20* @param {GetRowKey<T>} getRowKey  : 获取当前rowKey的方法\n\
             \x20* @returns flattened data\n\
             \x20*/";
        let jsdoc = parse_text(comment);

        assert_eq!(
            joined(jsdoc.description, comment),
            "flat tree data on expanded state"
        );
        assert_eq!(
            tag_parts(&jsdoc, comment),
            [
                ("export", None, None, String::new()),
                ("template", None, Some("T"), String::new()),
                (
                    "param",
                    Some("*"),
                    Some("data"),
                    String::from(": table data")
                ),
                (
                    "param",
                    Some("string"),
                    Some("childrenColumnName"),
                    String::from(": 指定树形结构的列名")
                ),
                (
                    "param",
                    Some("Set<Key>"),
                    Some("expandedKeys"),
                    String::from(": 展开的行对应的keys")
                ),
                (
                    "param",
                    Some("GetRowKey<T>"),
                    Some("getRowKey"),
                    String::from(": 获取当前rowKey的方法")
                ),
                ("returns", None, None, String::from("flattened data")),
            ]
        );
    }
}
