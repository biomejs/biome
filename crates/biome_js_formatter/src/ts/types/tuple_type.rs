use crate::prelude::*;
use crate::utils::allow_inline_parent;

use biome_formatter::write;
use biome_js_syntax::{TsTupleType, TsTupleTypeFields};

#[derive(Debug, Clone, Default)]
pub struct FormatTsTupleType;

impl FormatNodeRule<TsTupleType> for FormatTsTupleType {
    fn fmt_fields(&self, node: &TsTupleType, f: &mut JsFormatter) -> FormatResult<()> {
        let TsTupleTypeFields {
            l_brack_token,
            elements,
            r_brack_token,
        } = node.as_fields();

        write!(
            f,
            [
                l_brack_token.format(),
                FormatCollection {
                    node: node.syntax(),
                    members: elements.format(),
                    len: elements.len(),
                    expand: f.options().expand(),
                    spacing: f.options().delimiter_spacing().value(),
                    allow_inline_parent: allow_inline_parent(node.syntax(), f),
                    group_id: None,
                    should_break: false,
                },
                r_brack_token.format()
            ]
        )
    }

    fn fmt_dangling_comments(&self, _: &TsTupleType, _: &mut JsFormatter) -> FormatResult<()> {
        // Handled inside of `fmt_fields`
        Ok(())
    }
}
