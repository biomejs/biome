use crate::prelude::*;
use biome_formatter::{Expand, format_args, write};
use biome_json_syntax::JsonObjectValue;
use biome_rowan::{AstNode, AstSeparatedList};

#[derive(Debug, Clone, Default)]
pub(crate) struct FormatJsonObjectValue;

impl FormatNodeRule<JsonObjectValue> for FormatJsonObjectValue {
    fn fmt_fields(&self, node: &JsonObjectValue, f: &mut JsonFormatter) -> FormatResult<()> {
        let members = node.json_member_list();
        let expand = f.options().expand();
        let list = FormatCollection {
            node: node.syntax(),
            members: members.format(),
            len: members.len(),
            expand,
            spacing: f.options().bracket_spacing().value(),
            group_id: None,
            allow_inline_parent: true,
            should_break: expand == Expand::Auto && members.syntax().has_leading_newline(),
        };

        if f.comments().has_leading_comments(node.syntax()) {
            write!(
                f,
                [
                    format_leading_comments(node.syntax()),
                    group(&format_args![
                        node.l_curly_token().format(),
                        list,
                        node.r_curly_token().format()
                    ]),
                ]
            )
        } else {
            write!(
                f,
                [
                    node.l_curly_token().format(),
                    list,
                    node.r_curly_token().format()
                ]
            )
        }
    }

    fn fmt_leading_comments(&self, _: &JsonObjectValue, _: &mut JsonFormatter) -> FormatResult<()> {
        // Formatted as part of `fmt_fields`
        Ok(())
    }

    fn fmt_dangling_comments(
        &self,
        _: &JsonObjectValue,
        _: &mut JsonFormatter,
    ) -> FormatResult<()> {
        // Formatted as part of `fmt_fields`
        Ok(())
    }
}
