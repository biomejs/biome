use crate::prelude::*;
use biome_formatter::write;
use biome_json_syntax::{JsonArrayValue, JsonArrayValueFields};
use biome_rowan::AstSeparatedList;

#[derive(Debug, Clone, Default)]
pub(crate) struct FormatJsonArrayValue;
impl FormatNodeRule<JsonArrayValue> for FormatJsonArrayValue {
    fn fmt_fields(&self, node: &JsonArrayValue, f: &mut JsonFormatter) -> FormatResult<()> {
        let JsonArrayValueFields {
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
                    group_id: None,
                    allow_inline_parent: true,
                    should_break: false,
                },
                line_suffix_boundary(),
                r_brack_token.format()
            ]
        )
    }

    fn fmt_dangling_comments(&self, _: &JsonArrayValue, _: &mut JsonFormatter) -> FormatResult<()> {
        // Handled as part of `fmt_fields`
        Ok(())
    }
}
