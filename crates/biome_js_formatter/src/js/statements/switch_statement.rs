use crate::prelude::*;

use biome_formatter::write;
use biome_js_syntax::{JsSwitchStatement, JsSwitchStatementFields};
use biome_rowan::AstNodeList;

#[derive(Debug, Clone, Default)]
pub(crate) struct FormatJsSwitchStatement;

impl FormatNodeRule<JsSwitchStatement> for FormatJsSwitchStatement {
    fn fmt_fields(&self, node: &JsSwitchStatement, f: &mut JsFormatter) -> FormatResult<()> {
        let JsSwitchStatementFields {
            switch_token,
            l_paren_token,
            discriminant,
            r_paren_token,
            l_curly_token,
            cases,
            r_curly_token,
        } = node.as_fields();

        let should_insert_space = f.options().delimiter_spacing().value();

        write![
            f,
            [
                switch_token.format(),
                space(),
                l_paren_token.format(),
                group(&soft_block_indent_with_maybe_space(
                    &discriminant.format(),
                    should_insert_space
                )),
                r_paren_token.format(),
                space(),
                l_curly_token.format(),
            ]
        ]?;

        if !cases.is_empty() {
            write!(f, [block_indent(&cases.format())])?;
        } else if f.comments().has_dangling_comments(node.syntax()) {
            write!(
                f,
                [format_dangling_comments(node.syntax()).with_block_indent()]
            )?;
        } else {
            write!(f, [hard_line_break()])?;
        }

        write!(f, [r_curly_token.format()])
    }

    fn fmt_dangling_comments(
        &self,
        _: &JsSwitchStatement,
        _: &mut JsFormatter,
    ) -> FormatResult<()> {
        // Formatted inside of `fmt_fields`
        Ok(())
    }
}
