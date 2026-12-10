use crate::prelude::*;
use biome_formatter::write;

use crate::js::statements::return_statement::FormatReturnLikeArgument;
use biome_js_syntax::JsYieldArgument;
use biome_js_syntax::JsYieldArgumentFields;

#[derive(Debug, Clone, Default)]
pub(crate) struct FormatJsYieldArgument;

impl FormatNodeRule<JsYieldArgument> for FormatJsYieldArgument {
    fn fmt_fields(&self, node: &JsYieldArgument, f: &mut JsFormatter) -> FormatResult<()> {
        let JsYieldArgumentFields {
            star_token,
            expression,
        } = node.as_fields();

        write![
            f,
            [
                star_token.format(),
                space(),
                FormatReturnLikeArgument::new(&expression?)
            ]
        ]
    }
}
