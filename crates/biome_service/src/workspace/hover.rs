use super::{HoverDeclaration, HoverResult};
use biome_formatter::prelude::*;
use biome_formatter::{
    FormatResult, IndentStyle, LINE_TERMINATORS, SimpleFormatContext, SimpleFormatOptions, format,
    format_args, normalize_newlines, write,
};

/// How a client shows a hover.
pub enum HoverFormat<'a> {
    /// The declaration, then the documentation.
    PlainText,
    /// The declaration in a code block of `language`, such as `ts`, then the
    /// links, then the documentation.
    Markdown {
        language: &'a str,
        /// The link to the declaration of the written type, as
        /// `Type: [Palette](...)`.
        type_link: Option<HoverLink<'a>>,
        /// The link to the declaration in another document, as
        /// `Declared in: [theme.ts](...)`.
        declaration_link: Option<HoverLink<'a>>,
    },
}

/// A link in a Markdown hover.
pub struct HoverLink<'a> {
    /// The text of the link as it's shown. Markdown punctuation in it is
    /// escaped when it's printed.
    pub label: &'a str,
    /// The URI that the link opens, such as a `file:` URI with a
    /// `#L<line>,<column>` fragment.
    pub target: &'a str,
}

impl HoverResult {
    /// Prints the hover in `format`. The declaration is on one line, such as
    /// `function paint<T>(color: T, size = 1): void`. When the line is longer
    /// than 80 columns, the type parameters or the parameters move to lines of
    /// their own, indented by two spaces and each followed by a comma.
    pub fn print(&self, format: &HoverFormat) -> FormatResult<String> {
        let context = SimpleFormatContext::new(SimpleFormatOptions {
            indent_style: IndentStyle::Space,
            ..SimpleFormatOptions::default()
        });
        Ok(format!(
            context,
            [HoverContent {
                hover: self,
                format
            }]
        )?
        .print()?
        .into_code())
    }
}

struct HoverContent<'a> {
    hover: &'a HoverResult,
    format: &'a HoverFormat<'a>,
}

impl Format<SimpleFormatContext> for HoverContent<'_> {
    fn fmt(&self, f: &mut Formatter<SimpleFormatContext>) -> FormatResult<()> {
        let declaration = &self.hover.declaration;
        match self.format {
            HoverFormat::PlainText => write!(f, [declaration])?,
            HoverFormat::Markdown {
                language,
                type_link,
                declaration_link,
            } => {
                // A fence longer than any run of backticks in the declaration,
                // such as one in a template literal type, keeps the code block
                // closed.
                let fence = "`".repeat(declaration.longest_backtick_run().max(2) + 1);
                write!(
                    f,
                    [
                        text(&fence, None),
                        text(language, None),
                        hard_line_break(),
                        declaration,
                        hard_line_break(),
                        text(&fence, None)
                    ]
                )?;
                if let Some(link) = type_link {
                    write!(f, [empty_line(), token("Type:"), space(), link])?;
                }
                if let Some(link) = declaration_link {
                    write!(f, [empty_line(), token("Declared in:"), space(), link])?;
                }
            }
        }
        if let Some(documentation) = &self.hover.documentation {
            write!(
                f,
                [
                    empty_line(),
                    text(&normalize_newlines(documentation, LINE_TERMINATORS), None)
                ]
            )?;
        }
        Ok(())
    }
}

impl Format<SimpleFormatContext> for HoverLink<'_> {
    fn fmt(&self, f: &mut Formatter<SimpleFormatContext>) -> FormatResult<()> {
        // A backslash keeps punctuation in the label, such as the underscores
        // of `__Palette__`, from being read as Markdown. A parenthesis in the
        // target, such as in a folder named `(app)`, would end the link early.
        let label: String = self
            .label
            .chars()
            .flat_map(|character| {
                let escape = character.is_ascii_punctuation().then_some('\\');
                escape.into_iter().chain([character])
            })
            .collect();
        let target = self.target.replace('(', "%28").replace(')', "%29");
        write!(
            f,
            [
                token("["),
                text(&label, None),
                token("]("),
                text(&target, None),
                token(")")
            ]
        )
    }
}

impl HoverDeclaration {
    /// Returns the length of the longest run of backticks in the parts of the
    /// declaration.
    fn longest_backtick_run(&self) -> usize {
        self.keywords
            .iter()
            .chain([&self.name])
            .chain(&self.type_parameters)
            .chain(self.parameters.iter().flatten())
            .chain(&self.type_annotation)
            .chain(&self.value)
            .flat_map(|part| part.split(|character| character != '`'))
            .map(str::len)
            .max()
            .unwrap_or_default()
    }
}

impl Format<SimpleFormatContext> for HoverDeclaration {
    fn fmt(&self, f: &mut Formatter<SimpleFormatContext>) -> FormatResult<()> {
        for keyword in &self.keywords {
            write!(f, [text(keyword, None), space()])?;
        }
        write!(f, [text(&self.name, None)])?;
        if !self.type_parameters.is_empty() {
            write!(
                f,
                [group(&format_args![
                    token("<"),
                    soft_block_indent(&List(&self.type_parameters)),
                    token(">")
                ])]
            )?;
        }
        if let Some(parameters) = &self.parameters {
            write!(
                f,
                [group(&format_args![
                    token("("),
                    soft_block_indent(&List(parameters)),
                    token(")")
                ])]
            )?;
        }
        if let Some(type_annotation) = &self.type_annotation {
            write!(f, [token(":"), space(), text(type_annotation, None)])?;
        }
        if let Some(value) = &self.value {
            write!(f, [space(), token("="), space(), text(value, None)])?;
        }
        Ok(())
    }
}

/// Items separated by commas, with a comma after the last item when the list
/// breaks onto lines of its own.
struct List<'a>(&'a [String]);

impl Format<SimpleFormatContext> for List<'_> {
    fn fmt(&self, f: &mut Formatter<SimpleFormatContext>) -> FormatResult<()> {
        f.join_with(&format_args![token(","), soft_line_break_or_space()])
            .entries(self.0.iter().map(|item| text(item, None)))
            .finish()?;
        if self.0.is_empty() {
            return Ok(());
        }
        write!(f, [if_group_breaks(&token(","))])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use biome_rowan::TextRange;

    fn declaration(
        keywords: &[&str],
        name: &str,
        type_parameters: &[&str],
        parameters: Option<&[&str]>,
        type_annotation: Option<&str>,
        value: Option<&str>,
    ) -> HoverDeclaration {
        let strings = |parts: &[&str]| parts.iter().map(ToString::to_string).collect();
        HoverDeclaration {
            keywords: strings(keywords),
            name: name.to_string(),
            type_parameters: strings(type_parameters),
            parameters: parameters.map(strings),
            type_annotation: type_annotation.map(ToString::to_string),
            value: value.map(ToString::to_string),
        }
    }

    fn hover(declaration: HoverDeclaration, documentation: Option<&str>) -> HoverResult {
        HoverResult {
            range: TextRange::default(),
            declaration,
            documentation: documentation.map(ToString::to_string),
            type_definition: None,
            declared_in: None,
        }
    }

    #[test]
    fn prints_a_declaration_on_one_line() {
        for (declaration, expected) in [
            (
                declaration(&["const"], "colors", &[], None, Some("Palette"), None),
                "const colors: Palette",
            ),
            (
                declaration(&["const"], "copy", &[], None, None, None),
                "const copy",
            ),
            (
                declaration(&["(parameter)"], "size?", &[], None, Some("number"), None),
                "(parameter) size?: number",
            ),
            (
                declaration(
                    &["async", "function*"],
                    "load",
                    &["T"],
                    Some(&["url: string", "retries = 1"]),
                    Some("AsyncGenerator<T>"),
                    None,
                ),
                "async function* load<T>(url: string, retries = 1): AsyncGenerator<T>",
            ),
            (
                declaration(&["function"], "reset", &[], Some(&[]), None, None),
                "function reset()",
            ),
            (
                declaration(&["type"], "Palette", &[], None, None, Some("Theme")),
                "type Palette = Theme",
            ),
            (
                declaration(&["type"], "Box", &["T"], None, None, Some("{ value: T }")),
                "type Box<T> = { value: T }",
            ),
            (
                declaration(&["interface"], "Swatch", &["T"], None, None, None),
                "interface Swatch<T>",
            ),
        ] {
            assert_eq!(
                hover(declaration, None)
                    .print(&HoverFormat::PlainText)
                    .unwrap(),
                expected
            );
        }
    }

    #[test]
    fn breaks_the_parameters_of_a_long_declaration() {
        let declaration = declaration(
            &["function"],
            "paint",
            &["T"],
            Some(&[
                "color: 'light' | 'dark' | 'system'",
                "size: number = 1",
                "options?: PaintOptions",
            ]),
            Some("void"),
            None,
        );

        assert_eq!(
            hover(declaration, None)
                .print(&HoverFormat::PlainText)
                .unwrap(),
            "function paint<T>(\n  color: 'light' | 'dark' | 'system',\n  size: number = 1,\n  options?: PaintOptions,\n): void"
        );
    }

    #[test]
    fn prints_the_documentation_after_the_declaration() {
        let hover = hover(
            declaration(&["const"], "colors", &[], None, Some("Palette"), None),
            Some("The colors in use.\r\n\r\nSee `Palette`."),
        );

        assert_eq!(
            hover.print(&HoverFormat::PlainText).unwrap(),
            "const colors: Palette\n\nThe colors in use.\n\nSee `Palette`."
        );
        assert_eq!(
            hover
                .print(&HoverFormat::Markdown {
                    language: "ts",
                    type_link: None,
                    declaration_link: None,
                })
                .unwrap(),
            "```ts\nconst colors: Palette\n```\n\nThe colors in use.\n\nSee `Palette`."
        );
    }

    #[test]
    fn links_the_written_type_between_the_code_block_and_the_documentation() {
        let hover = hover(
            declaration(&["const"], "colors", &[], None, Some("Palette"), None),
            Some("The colors in use."),
        );

        assert_eq!(
            hover
                .print(&HoverFormat::Markdown {
                    language: "ts",
                    type_link: Some(HoverLink {
                        label: "Palette",
                        target: "file:///project/theme.ts#L7,13",
                    }),
                    declaration_link: None,
                })
                .unwrap(),
            "```ts\nconst colors: Palette\n```\n\nType: [Palette](file:///project/theme.ts#L7,13)\n\nThe colors in use."
        );
    }

    #[test]
    fn links_a_declaration_in_another_document() {
        let hover = hover(
            declaration(&["type"], "Palette", &[], None, None, Some("Theme")),
            Some("The palette in use."),
        );

        assert_eq!(
            hover
                .print(&HoverFormat::Markdown {
                    language: "ts",
                    type_link: None,
                    declaration_link: Some(HoverLink {
                        label: "theme.ts",
                        target: "file:///project/theme.ts#L2,13",
                    }),
                })
                .unwrap(),
            "```ts\ntype Palette = Theme\n```\n\nDeclared in: [theme\\.ts](file:///project/theme.ts#L2,13)\n\nThe palette in use."
        );
    }

    #[test]
    fn escapes_the_markdown_of_a_link() {
        let hover = hover(
            declaration(
                &["const"],
                "internal",
                &[],
                None,
                Some("__Internal__"),
                None,
            ),
            None,
        );

        assert_eq!(
            hover
                .print(&HoverFormat::Markdown {
                    language: "ts",
                    type_link: Some(HoverLink {
                        label: "__Internal__",
                        target: "file:///project/(app)/screen.ts#L1,6",
                    }),
                    declaration_link: None,
                })
                .unwrap(),
            "```ts\nconst internal: __Internal__\n```\n\nType: [\\_\\_Internal\\_\\_](file:///project/%28app%29/screen.ts#L1,6)"
        );
    }

    #[test]
    fn fences_a_declaration_that_contains_backticks() {
        let hover = hover(
            declaration(&["type"], "Fence", &[], None, None, Some("`a```b`")),
            None,
        );

        assert_eq!(
            hover
                .print(&HoverFormat::Markdown {
                    language: "ts",
                    type_link: None,
                    declaration_link: None,
                })
                .unwrap(),
            "````ts\ntype Fence = `a```b`\n````"
        );
    }
}
