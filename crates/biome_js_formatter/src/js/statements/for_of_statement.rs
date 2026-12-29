use crate::prelude::*;
use biome_formatter::{format_args, write};
use biome_js_syntax::JsForOfStatement;

use crate::utils::FormatStatementBody;
use biome_js_syntax::JsForOfStatementFields;

#[derive(Debug, Clone, Default)]
pub(crate) struct FormatJsForOfStatement;

impl FormatNodeRule<JsForOfStatement> for FormatJsForOfStatement {
    fn fmt_fields(&self, node: &JsForOfStatement, f: &mut JsFormatter) -> FormatResult<()> {
        let JsForOfStatementFields {
            for_token,
            await_token,
            l_paren_token,
            initializer,
            of_token,
            expression,
            r_paren_token,
            body,
        } = node.as_fields();

        let body = body?;

        let l_paren = format_with(|f: &mut JsFormatter| {
            if f.options().delimiter_spacing().value() {
                write!(f, [l_paren_token.format(), space()])
            } else {
                write!(f, [l_paren_token.format()])
            }
        });

        let r_paren = format_with(|f: &mut JsFormatter| {
            if f.options().delimiter_spacing().value() {
                write!(f, [space(), r_paren_token.format()])
            } else {
                write!(f, [r_paren_token.format()])
            }
        });

        let format_inner = format_with(|f| {
            write!(f, [for_token.format()])?;

            if let Some(await_token) = await_token.as_ref() {
                write!(f, [space(), await_token.format()])?;
            }

            write!(
                f,
                [
                    space(),
                    l_paren,
                    initializer.format(),
                    // A line comment after the left side moves the keyword to the next line, two
                    // spaces in.
                    align(
                        " ",
                        &format_args![line_suffix_boundary(), token(" "), of_token.format()]
                    ),
                    space(),
                    expression.format(),
                    r_paren,
                    FormatStatementBody::new(&body)
                ]
            )
        });

        write!(f, [group(&format_inner)])
    }
}
