use crate::prelude::*;

use biome_formatter::write;
use biome_js_syntax::JsArrayBindingPattern;
use biome_js_syntax::JsArrayBindingPatternFields;

#[derive(Debug, Clone, Default)]
pub(crate) struct FormatJsArrayBindingPattern;

impl FormatNodeRule<JsArrayBindingPattern> for FormatJsArrayBindingPattern {
    fn fmt_fields(&self, node: &JsArrayBindingPattern, f: &mut JsFormatter) -> FormatResult<()> {
        let JsArrayBindingPatternFields {
            l_brack_token,
            elements,
            r_brack_token,
        } = node.as_fields();

        write!(f, [l_brack_token.format(),])?;

        if elements.is_empty() {
            write!(
                f,
                [format_dangling_comments(node.syntax()).with_soft_block_indent()]
            )?;
        } else {
            let should_insert_space_around_brackets = f.options().delimiter_spacing().value();
            write!(
                f,
                [group(&soft_block_indent_with_maybe_space(
                    &elements.format(),
                    should_insert_space_around_brackets
                ))]
            )?;
        }

        write!(f, [r_brack_token.format()])
    }

    fn fmt_dangling_comments(
        &self,
        _: &JsArrayBindingPattern,
        _: &mut JsFormatter,
    ) -> FormatResult<()> {
        // Handled inside of `fmt_fields`
        Ok(())
    }
}
