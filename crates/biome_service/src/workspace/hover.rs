use super::HoverDeclaration;
use biome_formatter::prelude::*;
use biome_formatter::{
    FormatResult, IndentStyle, SimpleFormatContext, SimpleFormatOptions, format, format_args, write,
};

impl HoverDeclaration {
    /// Prints the declaration on one line, such as
    /// `function paint<T>(color: T, size = 1): void`. When the line is longer
    /// than 80 columns, the type parameters or the parameters move to lines of
    /// their own, indented by two spaces and each followed by a comma.
    pub fn print(&self) -> FormatResult<String> {
        let context = SimpleFormatContext::new(SimpleFormatOptions {
            indent_style: IndentStyle::Space,
            ..SimpleFormatOptions::default()
        });
        Ok(format!(context, [self])?.print()?.into_code())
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

    fn declaration(
        keywords: &[&str],
        name: &str,
        type_parameters: &[&str],
        parameters: Option<&[&str]>,
        type_annotation: Option<&str>,
    ) -> HoverDeclaration {
        let strings = |parts: &[&str]| parts.iter().map(ToString::to_string).collect();
        HoverDeclaration {
            keywords: strings(keywords),
            name: name.to_string(),
            type_parameters: strings(type_parameters),
            parameters: parameters.map(strings),
            type_annotation: type_annotation.map(ToString::to_string),
        }
    }

    #[test]
    fn prints_a_declaration_on_one_line() {
        for (declaration, expected) in [
            (
                declaration(&["const"], "colors", &[], None, Some("Palette")),
                "const colors: Palette",
            ),
            (
                declaration(&["const"], "copy", &[], None, None),
                "const copy",
            ),
            (
                declaration(&["(parameter)"], "size?", &[], None, Some("number")),
                "(parameter) size?: number",
            ),
            (
                declaration(
                    &["async", "function*"],
                    "load",
                    &["T"],
                    Some(&["url: string", "retries = 1"]),
                    Some("AsyncGenerator<T>"),
                ),
                "async function* load<T>(url: string, retries = 1): AsyncGenerator<T>",
            ),
            (
                declaration(&["function"], "reset", &[], Some(&[]), None),
                "function reset()",
            ),
        ] {
            assert_eq!(declaration.print().unwrap(), expected);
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
        );

        assert_eq!(
            declaration.print().unwrap(),
            "function paint<T>(\n  color: 'light' | 'dark' | 'system',\n  size: number = 1,\n  options?: PaintOptions,\n): void"
        );
    }
}
