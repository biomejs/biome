use crate::prelude::*;
use biome_formatter::AttributePosition;

use biome_js_syntax::JsxAttributeList;

#[derive(Debug, Clone, Default)]
pub struct FormatJsxAttributeList;

impl FormatRule<JsxAttributeList> for FormatJsxAttributeList {
    type Context = JsFormatContext;

    fn fmt(&self, node: &JsxAttributeList, f: &mut JsFormatter) -> FormatResult<()> {
        // A blank line between two attributes is kept and breaks the tag.
        let mut join = if f.options().attribute_position() == AttributePosition::Multiline {
            f.join_nodes_with_hardline()
        } else {
            f.join_nodes_with_soft_line()
        };

        for attribute in node {
            join.entry(attribute.syntax(), &attribute.format());
        }

        join.finish()
    }
}
