use crate::jsx::attribute::spread_attribute::FormatJsxSpread;
use crate::prelude::*;
use biome_formatter::write;

use biome_js_syntax::{JsxSpreadChild, JsxSpreadChildFields};

#[derive(Debug, Clone, Default)]
pub struct FormatJsxSpreadChild;

impl FormatNodeRule<JsxSpreadChild> for FormatJsxSpreadChild {
    fn fmt_fields(&self, node: &JsxSpreadChild, f: &mut JsFormatter) -> FormatResult<()> {
        let JsxSpreadChildFields {
            l_curly_token,
            dotdotdot_token,
            expression,
            r_curly_token,
        } = node.as_fields();

        write!(
            f,
            [FormatJsxSpread {
                l_curly_token: l_curly_token?,
                dotdotdot_token: dotdotdot_token?,
                argument: expression?,
                r_curly_token: r_curly_token?,
            }]
        )
    }
}
