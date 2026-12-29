use crate::prelude::*;

use biome_formatter::write;
use biome_js_syntax::{TsTypeAnnotation, TsTypeAnnotationFields};

#[derive(Debug, Clone, Default)]
pub struct FormatTsTypeAnnotation;

impl FormatNodeRule<TsTypeAnnotation> for FormatTsTypeAnnotation {
    fn fmt_fields(&self, node: &TsTypeAnnotation, f: &mut JsFormatter) -> FormatResult<()> {
        let TsTypeAnnotationFields { colon_token, ty } = node.as_fields();
        let colon = colon_token.format();
        let ty = ty.format();

        write![f, [colon, space(), ty]]
    }

    fn fmt_leading_comments(
        &self,
        node: &TsTypeAnnotation,
        f: &mut JsFormatter,
    ) -> FormatResult<()> {
        if f.comments().has_leading_comments(node.syntax()) {
            write!(f, [space(), format_leading_comments(node.syntax())])
        } else {
            Ok(())
        }
    }
}
