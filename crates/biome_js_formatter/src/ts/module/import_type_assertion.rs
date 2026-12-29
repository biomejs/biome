use crate::prelude::*;

use biome_formatter::{Expand, write};
use biome_js_syntax::TsImportTypeAssertion;
use biome_js_syntax::TsImportTypeAssertionFields;
#[derive(Debug, Clone, Default)]
pub(crate) struct FormatTsImportTypeAssertion;
impl FormatNodeRule<TsImportTypeAssertion> for FormatTsImportTypeAssertion {
    fn fmt_fields(&self, node: &TsImportTypeAssertion, f: &mut JsFormatter) -> FormatResult<()> {
        let TsImportTypeAssertionFields {
            colon_token,
            l_curly_token,
            assertions,
            r_curly_token,
            with_token,
        } = node.as_fields();

        write!(
            f,
            [
                with_token.format(),
                colon_token.format(),
                space(),
                l_curly_token.format()
            ]
        )?;

        if assertions.is_empty() {
            write!(
                f,
                [format_dangling_comments(node.syntax()).with_soft_block_indent()]
            )?;
        } else {
            let should_expand = (f.options().expand() == Expand::Auto
                && assertions.syntax().has_leading_newline())
                || f.options().expand() == Expand::Always;

            write!(
                f,
                [group(&soft_block_indent_with_maybe_space(
                    &assertions.format(),
                    f.options().bracket_spacing().value()
                ))
                .should_expand(should_expand)]
            )?;
        }

        write!(f, [r_curly_token.format()])
    }

    fn fmt_dangling_comments(
        &self,
        _: &TsImportTypeAssertion,
        _: &mut JsFormatter,
    ) -> FormatResult<()> {
        // Formatted inside of `fmt_fields`
        Ok(())
    }
}
