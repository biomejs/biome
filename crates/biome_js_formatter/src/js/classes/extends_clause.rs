use crate::prelude::*;
use crate::utils::format_node_without_comments::{
    FormatAnyJsExpressionWithoutComments, formats_own_dangling_comments,
};

use biome_formatter::{format_args, write};
use biome_js_syntax::JsExtendsClauseFields;
use biome_js_syntax::JsSyntaxKind::JS_ASSIGNMENT_EXPRESSION;
use biome_js_syntax::{AnyJsExpression, JsExtendsClause};

#[derive(Debug, Clone, Default)]
pub(crate) struct FormatJsExtendsClause;

impl FormatNodeRule<JsExtendsClause> for FormatJsExtendsClause {
    fn fmt_fields(&self, node: &JsExtendsClause, f: &mut JsFormatter) -> FormatResult<()> {
        let JsExtendsClauseFields {
            extends_token,
            super_class,
            type_arguments,
        } = node.as_fields();

        let super_class = super_class?;

        write!(f, [extends_token.format(), space()])?;

        let is_assigned = node
            .syntax()
            .grand_parent()
            .is_some_and(|p| p.kind() == JS_ASSIGNMENT_EXPRESSION);

        if !is_assigned || f.comments().is_suppressed(super_class.syntax()) {
            return write!(
                f,
                [group(&format_args![
                    super_class.format(),
                    type_arguments.format()
                ])]
            );
        }

        // The super class of an assigned class breaks inside parentheses. Its comments and type
        // arguments stay outside of them.
        let format_super_class = FormatSuperClassWithoutComments {
            super_class: &super_class,
        }
        .memoized();

        write!(
            f,
            [
                format_leading_comments(super_class.syntax()),
                group(&format_args![
                    if_group_breaks(&format_args![
                        token("("),
                        soft_block_indent(&format_super_class),
                        token(")"),
                    ]),
                    if_group_fits_on_line(&format_super_class)
                ]),
                format_trailing_comments(super_class.syntax()),
                type_arguments.format()
            ]
        )
    }
}

struct FormatSuperClassWithoutComments<'a> {
    super_class: &'a AnyJsExpression,
}

impl Format<JsFormatContext> for FormatSuperClassWithoutComments<'_> {
    fn fmt(&self, f: &mut Formatter<JsFormatContext>) -> FormatResult<()> {
        FormatAnyJsExpressionWithoutComments.fmt(self.super_class, f)?;
        if formats_own_dangling_comments(self.super_class) {
            Ok(())
        } else {
            write!(
                f,
                [format_dangling_comments(self.super_class.syntax()).with_soft_block_indent()]
            )
        }
    }
}
