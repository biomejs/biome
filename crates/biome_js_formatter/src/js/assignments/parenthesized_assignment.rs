use crate::prelude::*;

use biome_formatter::{format_args, write};
use biome_js_syntax::JsParenthesizedAssignment;
use biome_js_syntax::JsParenthesizedAssignmentFields;

#[derive(Debug, Clone, Default)]
pub(crate) struct FormatJsParenthesizedAssignment;

impl FormatNodeRule<JsParenthesizedAssignment> for FormatJsParenthesizedAssignment {
    fn fmt_fields(
        &self,
        node: &JsParenthesizedAssignment,
        f: &mut JsFormatter,
    ) -> FormatResult<()> {
        let JsParenthesizedAssignmentFields {
            l_paren_token,
            assignment,
            r_paren_token,
        } = node.as_fields();

        let should_insert_space = f.options().delimiter_spacing().value();

        write!(
            f,
            [group(&format_args![
                l_paren_token.format(),
                soft_block_indent_with_maybe_space(&assignment.format(), should_insert_space),
                r_paren_token.format()
            ])]
        )
    }
}
