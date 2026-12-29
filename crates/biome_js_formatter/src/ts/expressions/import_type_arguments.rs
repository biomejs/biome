use crate::prelude::*;
use biome_formatter::{format_args, write};
use biome_js_syntax::{AnyTsType, TsImportTypeArguments, TsImportTypeArgumentsFields};

#[derive(Debug, Clone, Default)]
pub(crate) struct FormatTsImportTypeArguments;
impl FormatNodeRule<TsImportTypeArguments> for FormatTsImportTypeArguments {
    fn fmt_fields(&self, node: &TsImportTypeArguments, f: &mut JsFormatter) -> FormatResult<()> {
        let TsImportTypeArgumentsFields {
            l_paren_token,
            argument,
            comma_token,
            ts_import_type_assertion_block,
            r_paren_token,
        } = node.as_fields();

        let argument = argument?;
        let has_argument_comments = f.comments().has_comments(argument.syntax());

        let Some(assertion_block) = ts_import_type_assertion_block else {
            write!(f, [l_paren_token.format()])?;

            // A module name without comments never breaks, like the argument of `import("a")`.
            if matches!(argument, AnyTsType::TsStringLiteralType(_)) && !has_argument_comments {
                write!(f, [argument.format()])?;
            } else {
                write!(f, [group(&soft_block_indent(&argument.format()))])?;
            }

            if let Some(comma_token) = comma_token {
                write!(f, [format_removed(&comma_token)])?;
            }

            return write!(f, [r_paren_token.format()]);
        };

        let can_hug_assertion_block =
            !has_argument_comments && !f.comments().has_comments(assertion_block.syntax());

        if !can_hug_assertion_block {
            return write!(
                f,
                [group(&format_args![
                    l_paren_token.format(),
                    soft_block_indent(&format_args![
                        argument.format(),
                        comma_token.format(),
                        soft_line_break_or_space(),
                        assertion_block.format()
                    ]),
                    r_paren_token.format()
                ])]
            );
        }

        let l_paren = l_paren_token.format().memoized();
        let argument = argument.format().memoized();
        let comma = comma_token.format().memoized();
        let mut assertion_block = assertion_block.format().memoized();
        let r_paren = r_paren_token.format().memoized();

        // Like call arguments, a block that breaks also breaks the enclosing groups, so that they
        // don't depend on whether the block broke in the source.
        if assertion_block.inspect(f)?.will_break() {
            write!(f, [expand_parent()])?;
        }

        write!(
            f,
            [best_fitting![
                format_args![l_paren, argument, comma, space(), assertion_block, r_paren],
                format_args![
                    l_paren,
                    argument,
                    comma,
                    space(),
                    group(&assertion_block).should_expand(true),
                    r_paren
                ],
                group(&format_args![
                    l_paren,
                    soft_block_indent(&format_args![
                        argument,
                        comma,
                        soft_line_break_or_space(),
                        assertion_block
                    ]),
                    r_paren
                ])
                .should_expand(true)
            ]]
        )
    }
}
