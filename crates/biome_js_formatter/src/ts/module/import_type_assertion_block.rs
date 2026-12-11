use crate::context::trailing_commas::FormatTrailingCommas;
use crate::prelude::*;

use biome_formatter::{Expand, format_args, write};
use biome_js_syntax::{
    JsSyntaxToken, TsImportTypeAssertionBlock, TsImportTypeAssertionBlockFields,
};
#[derive(Debug, Clone, Default)]
pub(crate) struct FormatTsImportTypeAssertionBlock;
impl FormatNodeRule<TsImportTypeAssertionBlock> for FormatTsImportTypeAssertionBlock {
    fn fmt_fields(
        &self,
        node: &TsImportTypeAssertionBlock,
        f: &mut JsFormatter,
    ) -> FormatResult<()> {
        let TsImportTypeAssertionBlockFields {
            l_curly_token,
            type_assertion,
            comma_token,
            r_curly_token,
        } = node.as_fields();

        let type_assertion = type_assertion?;
        let should_expand = (f.options().expand() == Expand::Auto
            && type_assertion.syntax().has_leading_newline())
            || f.options().expand() == Expand::Always;

        write!(
            f,
            [
                l_curly_token.format(),
                group(&soft_block_indent_with_maybe_space(
                    &format_args![
                        type_assertion.format(),
                        FormatAssertionTrailingComma {
                            comma_token: comma_token.as_ref()
                        }
                    ],
                    f.options().bracket_spacing().value()
                ))
                .should_expand(should_expand),
                r_curly_token.format(),
            ]
        )
    }
}

/// Prints the comma after `with: { ... }` only when the block breaks.
struct FormatAssertionTrailingComma<'a> {
    comma_token: Option<&'a JsSyntaxToken>,
}

impl Format<JsFormatContext> for FormatAssertionTrailingComma<'_> {
    fn fmt(&self, f: &mut JsFormatter) -> FormatResult<()> {
        match self.comma_token {
            Some(comma) if f.options().trailing_commas().is_none() => {
                write!(f, [format_removed(comma)])
            }
            Some(comma) => write!(
                f,
                [format_only_if_breaks(comma, &comma.format(), on_skipped)]
            ),
            None => write!(f, [FormatTrailingCommas::ES5]),
        }
    }
}
