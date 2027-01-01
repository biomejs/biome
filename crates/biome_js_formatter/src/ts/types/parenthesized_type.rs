use crate::prelude::*;

use biome_formatter::{format_args, write};
use biome_js_syntax::TsParenthesizedType;
use biome_js_syntax::TsParenthesizedTypeFields;

#[derive(Debug, Clone, Default)]
pub struct FormatTsParenthesizedType;

impl FormatNodeRule<TsParenthesizedType> for FormatTsParenthesizedType {
    fn fmt_fields(&self, node: &TsParenthesizedType, f: &mut JsFormatter) -> FormatResult<()> {
        let TsParenthesizedTypeFields {
            l_paren_token,
            ty,
            r_paren_token,
        } = node.as_fields();

        let should_insert_space = f.options().delimiter_spacing().value();

        write!(
            f,
            [group(&format_args![
                l_paren_token.format(),
                soft_block_indent_with_maybe_space(&ty.format(), should_insert_space),
                r_paren_token.format()
            ])]
        )
    }
}
