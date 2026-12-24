use crate::format_jsdoc_comment::JsDocFormatContext;
use crate::{Jsdoc, JsdocTag, JsdocText};
use biome_formatter::prelude::{
    Format, Formatter, empty_line, format_with, hard_line_break, indent, space, text, token,
};
use biome_formatter::{Buffer as _, FormatResult, format_args, write};

/// The tags printed as a list under a heading, before the other tags.
const LISTS: &[(&str, &[&str])] = &[
    ("Parameters", &["param", "arg", "argument"]),
    ("Properties", &["property", "prop"]),
    ("Type parameters", &["template"]),
];

impl Jsdoc {
    /// Prints the comment as Markdown, for a hover. `source` is the text of
    /// the document that the ranges of the comment refer to.
    ///
    /// The description comes first. The parameters, properties and type
    /// parameters follow as lists under a heading, such as
    /// ``- `size` (`number`, optional, default `1`) — The size.``. Each other
    /// tag is a paragraph that starts with its name in bold, and the code of
    /// an `@example` is a code block. Inline tags such as `{@link Palette}`
    /// become code or links.
    pub fn to_markdown(&self, source: &str) -> FormatResult<String> {
        let markdown = JsdocMarkdown {
            jsdoc: self,
            source,
        };
        Ok(biome_formatter::format!(JsDocFormatContext, [markdown])?
            .print()?
            .into_code())
    }
}

impl JsdocTag {
    /// Prints the description of the tag in `source` as Markdown, with the
    /// inline tags such as `{@link Palette}` turned into code or links.
    pub fn description_to_markdown(&self, source: &str) -> FormatResult<String> {
        let lines = Lines {
            text: self.description,
            source,
            skip: 0,
            is_prose: true,
        };
        Ok(biome_formatter::format!(JsDocFormatContext, [lines])?
            .print()?
            .into_code())
    }
}

struct JsdocMarkdown<'a> {
    jsdoc: &'a Jsdoc,
    source: &'a str,
}

impl Format<JsDocFormatContext> for JsdocMarkdown<'_> {
    fn fmt(&self, f: &mut Formatter<JsDocFormatContext>) -> FormatResult<()> {
        let Self { jsdoc, source } = *self;
        let is_listed = |tag: &&JsdocTag| {
            LISTS
                .iter()
                .any(|(_, names)| names.contains(&&source[tag.name]))
        };
        let mut sections = f.join_with(empty_line());
        if !jsdoc.description.is_empty() {
            sections.entry(&Lines {
                text: jsdoc.description,
                source,
                skip: 0,
                is_prose: true,
            });
        }
        for (heading, names) in LISTS {
            let is_in_list = |tag: &&JsdocTag| names.contains(&&source[tag.name]);
            if !jsdoc.tags.iter().any(|tag| is_in_list(&tag)) {
                continue;
            }
            sections.entry(&format_with(|f| {
                write!(f, [token("**"), token(heading), token("**"), empty_line()])?;
                f.join_with(hard_line_break())
                    .entries(
                        jsdoc
                            .tags
                            .iter()
                            .filter(is_in_list)
                            .map(|tag| ListItem { tag, source }),
                    )
                    .finish()
            }));
        }
        for tag in jsdoc.tags.iter().filter(|tag| !is_listed(tag)) {
            sections.entry(&Paragraph { tag, source });
        }
        sections.finish()
    }
}

/// The lines of a text in `source`, after the first `skip` lines. A blank
/// line between them prints as one blank line, which separates Markdown
/// paragraphs.
///
/// Each line of prose is trimmed and its inline tags are rendered. Lines of
/// code print as written.
struct Lines<'a> {
    text: JsdocText,
    source: &'a str,
    skip: usize,
    is_prose: bool,
}

impl Format<JsDocFormatContext> for Lines<'_> {
    fn fmt(&self, f: &mut Formatter<JsDocFormatContext>) -> FormatResult<()> {
        let mut is_first = true;
        let mut follows_blank_line = false;
        for line in self.text.lines(self.source).skip(self.skip) {
            if line.trim().is_empty() {
                follows_blank_line = true;
                continue;
            }
            if follows_blank_line && !is_first {
                write!(f, [empty_line()])?;
            } else if !is_first {
                write!(f, [hard_line_break()])?;
            }
            if self.is_prose {
                write!(f, [InlineText(line.trim())])?;
            } else {
                write!(f, [text(line, None)])?;
            }
            is_first = false;
            follows_blank_line = false;
        }
        Ok(())
    }
}

/// A tag of a list, such as ``- `color` (`string`) — The color.``. The lines
/// after the first line of the description are indented under the item.
struct ListItem<'a> {
    tag: &'a JsdocTag,
    source: &'a str,
}

impl Format<JsDocFormatContext> for ListItem<'_> {
    fn fmt(&self, f: &mut Formatter<JsDocFormatContext>) -> FormatResult<()> {
        let Self { tag, source } = *self;
        write!(f, [token("-")])?;
        if let Some(subject) = tag.subject {
            write!(f, [space(), Code(&source[subject.name])])?;
        }
        let optional = tag.subject.filter(|subject| subject.optional);
        if tag.type_expression.is_some() || optional.is_some() {
            write!(f, [space(), token("(")])?;
            if let Some(type_expression) = tag.type_expression {
                write!(f, [Code(&source[type_expression])])?;
            }
            if let Some(subject) = optional {
                if tag.type_expression.is_some() {
                    write!(f, [token(", ")])?;
                }
                write!(f, [token("optional")])?;
                if let Some(default) = subject.default {
                    write!(f, [token(", default "), Code(&source[default])])?;
                }
            }
            write!(f, [token(")")])?;
        }
        write!(
            f,
            [Description {
                text: tag.description,
                source,
                is_list_item: true,
            }]
        )
    }
}

/// A tag that isn't part of a list, such as ``**Returns** `void` — Nothing.``.
/// The code of an `@example` follows its heading as a code block.
struct Paragraph<'a> {
    tag: &'a JsdocTag,
    source: &'a str,
}

impl Format<JsDocFormatContext> for Paragraph<'_> {
    fn fmt(&self, f: &mut Formatter<JsDocFormatContext>) -> FormatResult<()> {
        let Self { tag, source } = *self;
        let name = &source[tag.name];
        write!(f, [token("**"), Label(name), token("**")])?;
        if name == "example" {
            return write!(
                f,
                [CodeBlock {
                    code: tag.description,
                    source,
                }]
            );
        }
        if let Some(subject) = tag.subject {
            write!(f, [space(), Code(&source[subject.name])])?;
        }
        if let Some(type_expression) = tag.type_expression {
            write!(f, [space(), Code(&source[type_expression])])?;
        }
        write!(
            f,
            [Description {
                text: tag.description,
                source,
                is_list_item: false,
            }]
        )
    }
}

/// The description of a tag after the text before it, as in
/// ` — The size, in pixels.`, or nothing for a tag without a description.
/// The lines after the first line are indented when the description is part
/// of a list item.
struct Description<'a> {
    text: JsdocText,
    source: &'a str,
    is_list_item: bool,
}

impl Format<JsDocFormatContext> for Description<'_> {
    fn fmt(&self, f: &mut Formatter<JsDocFormatContext>) -> FormatResult<()> {
        let Some(first_line) = self.text.lines(self.source).next() else {
            return Ok(());
        };
        write!(
            f,
            [
                space(),
                text("—", None),
                space(),
                InlineText(first_line.trim())
            ]
        )?;
        if self.text.lines(self.source).nth(1).is_none() {
            return Ok(());
        }
        let rest = Lines {
            text: self.text,
            source: self.source,
            skip: 1,
            is_prose: true,
        };
        if self.is_list_item {
            write!(f, [indent(&format_args![hard_line_break(), rest])])
        } else {
            write!(f, [hard_line_break(), rest])
        }
    }
}

/// The code of an `@example` after a blank line. Code that already starts
/// with a fence, such as ```` ```ts ````, prints as written.
struct CodeBlock<'a> {
    code: JsdocText,
    source: &'a str,
}

impl Format<JsDocFormatContext> for CodeBlock<'_> {
    fn fmt(&self, f: &mut Formatter<JsDocFormatContext>) -> FormatResult<()> {
        let lines = Lines {
            text: self.code,
            source: self.source,
            skip: 0,
            is_prose: false,
        };
        match self.code.lines(self.source).next() {
            None => Ok(()),
            Some(first_line) if first_line.starts_with("```") => {
                write!(f, [empty_line(), lines])
            }
            Some(_) => {
                let length = self
                    .code
                    .lines(self.source)
                    .map(longest_backtick_run)
                    .max()
                    .unwrap_or_default()
                    .max(2)
                    + 1;
                write!(
                    f,
                    [
                        empty_line(),
                        Backticks(length),
                        token("js"),
                        hard_line_break(),
                        lines,
                        hard_line_break(),
                        Backticks(length)
                    ]
                )
            }
        }
    }
}

/// The heading of a tag, such as `Returns` for `@returns` and `@return`. A
/// tag without a heading of its own is named with a capital letter.
struct Label<'a>(&'a str);

impl Format<JsDocFormatContext> for Label<'_> {
    fn fmt(&self, f: &mut Formatter<JsDocFormatContext>) -> FormatResult<()> {
        let heading = match self.0 {
            "returns" | "return" => "Returns",
            "throws" | "exception" => "Throws",
            "yields" | "yield" => "Yields",
            "typedef" => "Type",
            name => {
                let mut characters = name.chars();
                let Some(first) = characters.next() else {
                    return Ok(());
                };
                let mut buffer = [0; 4];
                for upper in first.to_uppercase() {
                    write!(f, [text(upper.encode_utf8(&mut buffer), None)])?;
                }
                return write!(f, [text(characters.as_str(), None)]);
            }
        };
        write!(f, [token(heading)])
    }
}

/// Markdown code, between enough backticks that the backticks inside it
/// don't end it.
struct Code<'a>(&'a str);

impl Format<JsDocFormatContext> for Code<'_> {
    fn fmt(&self, f: &mut Formatter<JsDocFormatContext>) -> FormatResult<()> {
        let fence = Backticks(longest_backtick_run(self.0) + 1);
        // A space keeps a backtick at the start or the end of the code apart
        // from the fence.
        if self.0.starts_with('`') || self.0.ends_with('`') {
            write!(f, [fence, space(), text(self.0, None), space(), fence])
        } else {
            write!(f, [fence, text(self.0, None), fence])
        }
    }
}

#[derive(Clone, Copy)]
struct Backticks(usize);

impl Format<JsDocFormatContext> for Backticks {
    fn fmt(&self, f: &mut Formatter<JsDocFormatContext>) -> FormatResult<()> {
        for _ in 0..self.0 {
            write!(f, [token("`")])?;
        }
        Ok(())
    }
}

/// A line of prose with its inline tags replaced: `{@link Palette}` becomes
/// the code `` `Palette` ``, a link with text such as
/// `{@link Palette|the palette}` becomes its text, and a link to a URL becomes
/// a Markdown link. Other inline tags stay as written.
struct InlineText<'a>(&'a str);

impl Format<JsDocFormatContext> for InlineText<'_> {
    fn fmt(&self, f: &mut Formatter<JsDocFormatContext>) -> FormatResult<()> {
        let mut rest = self.0;
        while let Some(start) = rest.find("{@") {
            let Some(length) = rest[start..].find('}') else {
                break;
            };
            write_text(f, &rest[..start])?;
            let tag = &rest[start + 2..start + length];
            let (kind, content) = tag.split_once(char::is_whitespace).unwrap_or((tag, ""));
            let content = content.trim();
            let (target, label) = match content.split_once('|') {
                Some((target, label)) => (target.trim(), Some(label.trim())),
                None => match content.split_once(char::is_whitespace) {
                    Some((target, label)) => (target, Some(label.trim())),
                    None => (content, None),
                },
            };
            let is_url = target.starts_with("https://") || target.starts_with("http://");
            match (kind, label) {
                ("link" | "linkcode" | "linkplain", Some(label)) if is_url => write!(
                    f,
                    [
                        token("["),
                        text(label, None),
                        token("]("),
                        text(target, None),
                        token(")")
                    ]
                )?,
                ("link" | "linkcode" | "linkplain", None) if is_url => {
                    write!(f, [token("<"), text(target, None), token(">")])?;
                }
                ("linkplain", None) => write_text(f, target)?,
                ("linkcode", Some(label)) => write!(f, [Code(label)])?,
                ("link" | "linkplain", Some(label)) => write_text(f, label)?,
                ("link" | "linkcode", None) => write!(f, [Code(target)])?,
                _ => write_text(f, &rest[start..=start + length])?,
            }
            rest = &rest[start + length + 1..];
        }
        write_text(f, rest)
    }
}

/// Writes `content` as text, unless it is empty.
fn write_text(f: &mut Formatter<JsDocFormatContext>, content: &str) -> FormatResult<()> {
    if content.is_empty() {
        return Ok(());
    }
    write!(f, [text(content, None)])
}

fn longest_backtick_run(text: &str) -> usize {
    text.split(|character| character != '`')
        .map(str::len)
        .max()
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use biome_rowan::TextSize;

    fn markdown(comment: &str) -> String {
        Jsdoc::from_text(comment, TextSize::default())
            .to_markdown(comment)
            .unwrap()
    }

    #[test]
    fn prints_the_description_lists_and_tags() {
        assert_eq!(
            markdown(
                "/**\n\
                 \x20* Paints a color on the canvas.\n\
                 \x20*\n\
                 \x20* Uses the current {@link Palette}.\n\
                 \x20* @param {string} color - The color to paint.\n\
                 \x20* @param {number} [size=1] The size,\n\
                 \x20*   in pixels.\n\
                 \x20* @returns {void} Nothing.\n\
                 \x20* @deprecated Use `draw` instead.\n\
                 \x20* @example\n\
                 \x20* if (dark) {\n\
                 \x20*   paint(\"black\");\n\
                 \x20* }\n\
                 \x20*/"
            ),
            "Paints a color on the canvas.\n\
             \n\
             Uses the current `Palette`.\n\
             \n\
             **Parameters**\n\
             \n\
             - `color` (`string`) — The color to paint.\n\
             - `size` (`number`, optional, default `1`) — The size,\n\
             \x20 in pixels.\n\
             \n\
             **Returns** `void` — Nothing.\n\
             \n\
             **Deprecated** — Use `draw` instead.\n\
             \n\
             **Example**\n\
             \n\
             ```js\n\
             if (dark) {\n\
             \x20 paint(\"black\");\n\
             }\n\
             ```"
        );
    }

    #[test]
    fn prints_the_properties_and_type_parameters_of_a_typedef() {
        assert_eq!(
            markdown(
                "/**\n\
                 \x20* @typedef {Object} User - A user account.\n\
                 \x20* @template T\n\
                 \x20* @property {string} name - The name.\n\
                 \x20* @property {T} [data] - Extra data.\n\
                 \x20* @see {@link https://jsdoc.app/tags-typedef the reference}\n\
                 \x20* @since 1.0\n\
                 \x20*/"
            ),
            "**Properties**\n\
             \n\
             - `name` (`string`) — The name.\n\
             - `data` (`T`, optional) — Extra data.\n\
             \n\
             **Type parameters**\n\
             \n\
             - `T`\n\
             \n\
             **Type** `User` `Object` — A user account.\n\
             \n\
             **See** — [the reference](https://jsdoc.app/tags-typedef)\n\
             \n\
             **Since** — 1.0"
        );
    }

    #[test]
    fn prints_an_example_that_is_already_fenced() {
        assert_eq!(
            markdown("/**\n * @example ```ts\n * paint(\"red\");\n * ```\n */"),
            "**Example**\n\n```ts\npaint(\"red\");\n```"
        );
    }

    #[test]
    fn prints_a_tag_without_a_description() {
        assert_eq!(markdown("/** @deprecated */"), "**Deprecated**");
    }

    #[test]
    fn prints_the_description_of_a_tag() {
        let comment = "/** @param color One of\n * the colors of {@link Palette}. */";
        let jsdoc = Jsdoc::from_text(comment, TextSize::default());

        assert_eq!(
            jsdoc.tags[0].description_to_markdown(comment).unwrap(),
            "One of\nthe colors of `Palette`."
        );
    }

    #[test]
    fn prints_a_comment_at_its_position_in_the_document() {
        let source = "const colors = 1;\n/** Paints {@link colors}. */\nfunction paint() {}";
        let start = TextSize::from(source.find("/**").unwrap() as u32);
        let comment = &source[usize::from(start)..source.find("*/").unwrap() + 2];
        let jsdoc = Jsdoc::from_text(comment, start);

        assert_eq!(jsdoc.to_markdown(source).unwrap(), "Paints `colors`.");
    }

    #[test]
    fn renders_inline_tags() {
        for (comment, expected) in [
            ("/** See {@link Palette}. */", "See `Palette`."),
            (
                "/** See {@link Palette|the palette}. */",
                "See the palette.",
            ),
            (
                "/** See {@link Palette the palette}. */",
                "See the palette.",
            ),
            ("/** See {@linkcode Palette}. */", "See `Palette`."),
            ("/** See {@linkplain Palette}. */", "See Palette."),
            (
                "/** See {@link https://biomejs.dev the docs}. */",
                "See [the docs](https://biomejs.dev).",
            ),
            (
                "/** See {@link https://biomejs.dev}. */",
                "See <https://biomejs.dev>.",
            ),
            ("/** See {@tutorial basics}. */", "See {@tutorial basics}."),
            ("/** See {@link Palette */", "See {@link Palette"),
        ] {
            assert_eq!(markdown(comment), expected, "{comment:?}");
        }
    }

    #[test]
    fn quotes_code_that_contains_backticks() {
        assert_eq!(
            markdown("/** @param {a`b} x */"),
            "**Parameters**\n\n- `x` (``a`b``)"
        );
        assert_eq!(markdown("/** @returns {`a`} */"), "**Returns** `` `a` ``");
    }

    #[test]
    fn capitalizes_the_name_of_an_unknown_tag() {
        assert_eq!(markdown("/** @ünicode Text. */"), "**Ünicode** — Text.");
    }
}
