use crate::prelude::*;
use crate::utils::FormatTypeMemberSeparator;

use biome_formatter::write;
use biome_js_syntax::{TsGetterSignatureTypeMember, TsGetterSignatureTypeMemberFields};

#[derive(Debug, Clone, Default)]
pub struct FormatTsGetterSignatureTypeMember;

impl FormatNodeRule<TsGetterSignatureTypeMember> for FormatTsGetterSignatureTypeMember {
    fn fmt_fields(
        &self,
        node: &TsGetterSignatureTypeMember,
        f: &mut JsFormatter,
    ) -> FormatResult<()> {
        let TsGetterSignatureTypeMemberFields {
            get_token,
            name,
            l_paren_token,
            r_paren_token,
            type_annotation,
            separator_token,
        } = node.as_fields();

        write![
            f,
            [
                get_token.format(),
                space(),
                name.format(),
                l_paren_token.format(),
                format_dangling_comments(node.syntax()).with_soft_block_indent(),
                r_paren_token.format(),
                type_annotation.format(),
                FormatTypeMemberSeparator::new(separator_token.as_ref())
            ]
        ]
    }

    fn fmt_dangling_comments(
        &self,
        _: &TsGetterSignatureTypeMember,
        _: &mut JsFormatter,
    ) -> FormatResult<()> {
        // Formatted inside of `fmt_fields`
        Ok(())
    }
}
