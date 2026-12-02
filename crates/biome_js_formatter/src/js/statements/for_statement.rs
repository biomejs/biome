use crate::prelude::*;
use biome_formatter::{CstFormatContext, format_args, write};

use crate::utils::FormatStatementBody;
use biome_js_syntax::{
    AnyJsExpression, AnyJsForInitializer, JsForStatement, JsForStatementFields, JsSyntaxToken,
};
use biome_rowan::SyntaxResult;

#[derive(Debug, Clone, Default)]
pub(crate) struct FormatJsForStatement;

impl FormatNodeRule<JsForStatement> for FormatJsForStatement {
    fn fmt_fields(&self, node: &JsForStatement, f: &mut JsFormatter) -> FormatResult<()> {
        let JsForStatementFields {
            for_token,
            l_paren_token,
            initializer,
            first_semi_token,
            test,
            second_semi_token,
            update,
            r_paren_token,
            body,
        } = node.as_fields();

        let body = body?;
        let l_paren_token = l_paren_token?;

        let format_body = FormatStatementBody::new(&body);

        // Move dangling trivia between the `for /* this */ (` to the top of the `for` and
        // add a line break after.
        let comments = f.context().comments();
        let dangling_comments = comments.dangling_comments(node.syntax());
        if !dangling_comments.is_empty() {
            write!(
                f,
                [
                    format_dangling_comments(node.syntax()),
                    soft_line_break_or_space()
                ]
            )?;
        }

        if initializer.is_none() && test.is_none() && update.is_none() {
            return write!(
                f,
                [group(&format_args![
                    for_token.format(),
                    space(),
                    l_paren_token.format(),
                    first_semi_token.format(),
                    second_semi_token.format(),
                    r_paren_token.format(),
                    format_body
                ])]
            );
        }

        let should_insert_space = f.options().delimiter_spacing().value();

        let format_header = FormatForStatementHeader {
            initializer: initializer.as_ref(),
            first_semi_token: &first_semi_token,
            test: test.as_ref(),
            second_semi_token: &second_semi_token,
            update: update.as_ref(),
        };

        let format_inner = format_with(|f| {
            write!(
                f,
                [
                    for_token.format(),
                    space(),
                    l_paren_token.format(),
                    group(&soft_block_indent_with_maybe_space(
                        &format_header,
                        should_insert_space
                    )),
                    r_paren_token.format(),
                    format_body
                ]
            )
        });

        write!(f, [group(&format_inner)])
    }

    fn fmt_dangling_comments(&self, _: &JsForStatement, _: &mut JsFormatter) -> FormatResult<()> {
        // Formatted inside of `fmt_fields`
        Ok(())
    }
}

/// The clauses between the parentheses of a `for` statement that has at least one clause.
///
/// A missing update clause has no separator before it, so the header ends at the second `;`
/// (`for (a; b;)`), matching Prettier.
struct FormatForStatementHeader<'a> {
    initializer: Option<&'a AnyJsForInitializer>,
    first_semi_token: &'a SyntaxResult<JsSyntaxToken>,
    test: Option<&'a AnyJsExpression>,
    second_semi_token: &'a SyntaxResult<JsSyntaxToken>,
    update: Option<&'a AnyJsExpression>,
}

impl Format<JsFormatContext> for FormatForStatementHeader<'_> {
    fn fmt(&self, f: &mut JsFormatter) -> FormatResult<()> {
        write!(
            f,
            [
                self.initializer.format(),
                self.first_semi_token.format(),
                soft_line_break_or_space(),
                self.test.format(),
                self.second_semi_token.format(),
            ]
        )?;

        if let Some(update) = self.update {
            write!(f, [soft_line_break_or_space(), update.format()])?;
        }

        Ok(())
    }
}
