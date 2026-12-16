use crate::comments::FormatJsLeadingComment;
use crate::prelude::*;
use biome_formatter::{CstFormatContext, FormatRefWithRule, format_args, write};

use crate::utils::{FormatStatementBody, FormatStatementCondition};
use biome_js_syntax::JsIfStatement;
use biome_js_syntax::JsIfStatementFields;

#[derive(Debug, Clone, Default)]
pub(crate) struct FormatJsIfStatement;

impl FormatNodeRule<JsIfStatement> for FormatJsIfStatement {
    fn fmt_fields(&self, node: &JsIfStatement, f: &mut JsFormatter) -> FormatResult<()> {
        use biome_js_syntax::AnyJsStatement::*;

        let JsIfStatementFields {
            if_token,
            l_paren_token,
            test,
            r_paren_token,
            consequent,
            else_clause,
        } = node.as_fields();

        let l_paren_token = l_paren_token?;
        let r_paren_token = r_paren_token?;
        let consequent = consequent?;

        write!(
            f,
            [group(&format_args![
                if_token.format(),
                space(),
                l_paren_token.format(),
                FormatStatementCondition::new(&test?),
                r_paren_token.format(),
                FormatStatementBody::new(&consequent),
            ]),]
        )?;

        if let Some(else_clause) = else_clause {
            let comments = f.context().comments().clone();
            let dangling_comments = comments.dangling_comments(node.syntax());
            let trailing_line_comment = comments
                .trailing_comments(consequent.syntax())
                .iter()
                .any(|comment| comment.kind().is_line());
            let else_follows_consequent =
                matches!(consequent, JsBlockStatement(_)) && !trailing_line_comment;

            if !else_follows_consequent {
                write!(f, [hard_line_break()])?;
            }

            for (index, comment) in dangling_comments.iter().enumerate() {
                match comment.lines_before() {
                    0 if index == 0 && else_follows_consequent => write!(f, [space()])?,
                    0 if index == 0 => {}
                    0 | 1 => write!(f, [hard_line_break()])?,
                    _ => write!(f, [empty_line()])?,
                }
                write!(f, [FormatRefWithRule::new(comment, FormatJsLeadingComment)])?;
                comment.mark_formatted();
            }

            if let Some(last) = dangling_comments.last() {
                if last.kind().is_line() || last.lines_after() > 0 {
                    write!(f, [hard_line_break()])?;
                } else {
                    write!(f, [space()])?;
                }
            } else if else_follows_consequent {
                write!(f, [space()])?;
            }

            write!(f, [else_clause.format()])?;
        }

        Ok(())
    }

    fn fmt_dangling_comments(&self, _: &JsIfStatement, _: &mut JsFormatter) -> FormatResult<()> {
        // Formatted inside of `fmt_fields`
        Ok(())
    }
}
