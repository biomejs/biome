use crate::utils::{should_hug_type, single_member_chain};
use crate::{prelude::*, utils::is_object_like_type};
use biome_formatter::FormatError::SyntaxError;
use biome_formatter::{format_args, write};
use biome_js_syntax::{
    AnyJsExpression, AnyTsType, JsSyntaxKind, JsVariableDeclarator, TsTypeArguments,
    TsTypeArgumentsFields,
};

#[derive(Debug, Clone, Default)]
pub struct FormatTsTypeArguments;

impl FormatNodeRule<TsTypeArguments> for FormatTsTypeArguments {
    fn fmt_fields(&self, node: &TsTypeArguments, f: &mut JsFormatter) -> FormatResult<()> {
        let TsTypeArgumentsFields {
            l_angle_token,
            ts_type_argument_list,
            r_angle_token,
        } = node.as_fields();

        if ts_type_argument_list.is_empty() {
            return Err(SyntaxError);
        }

        // We want to check if we are inside something like this:
        // const foo: SomeThing<{ [P in "x" | "y"]: number }> = func();
        //
        //                      ^^^^^^^^^^^^^^^^^^^^^^^^^^^
        //                      |_________________________|
        //                      that's where we start from
        let is_arrow_function_variables = {
            match ts_type_argument_list.first() {
                // first argument is not mapped type or object type
                Some(Ok(ty)) if is_object_like_type(&ty) && ts_type_argument_list.len() == 1 => {
                    false
                }
                Some(Ok(ty)) => {
                    // we then go up until we can find a potential type annotation,
                    // meaning four levels up
                    let maybe_type_annotation = ty.syntax().ancestors().nth(4);

                    let initializer = maybe_type_annotation
                        .and_then(|maybe_type_annotation| {
                            if maybe_type_annotation.kind() == JsSyntaxKind::TS_TYPE_ANNOTATION {
                                maybe_type_annotation.parent()
                            } else {
                                None
                            }
                        })
                        // is so, we try to cast the parent into a variable declarator
                        .and_then(JsVariableDeclarator::cast)
                        // we extract the initializer
                        .and_then(|variable_declarator| variable_declarator.initializer());

                    if let Some(initializer) = initializer {
                        // we verify if we have an arrow function expression
                        let expression = initializer.expression()?;
                        matches!(expression, AnyJsExpression::JsArrowFunctionExpression(_))
                    } else {
                        false
                    }
                }

                _ => false,
            }
        };

        let first_argument_can_be_hugged_or_is_null_type = match ts_type_argument_list.first() {
            _ if ts_type_argument_list.len() != 1 => false,
            Some(Ok(AnyTsType::TsNullLiteralType(_))) => true,
            Some(Ok(ty)) => should_hug_type(&ty, f),
            _ => false,
        };

        // A line comment, or a comment followed by a line break, can't stay inside `<>` on one line.
        // The comments of a single-member union or intersection can be on its member.
        let has_breaking_comment = ts_type_argument_list.iter().flatten().any(|argument| {
            let comments = f.comments();
            let argument_comments: Vec<_> = single_member_chain(argument)
                .flat_map(|ty| comments.leading_trailing_comments(ty.syntax()))
                .collect();
            let has_line_comment = argument_comments
                .iter()
                .any(|comment| comment.kind().is_line());
            let last_comment = argument_comments
                .iter()
                .max_by_key(|comment| comment.piece().text_range().end());
            has_line_comment || last_comment.is_some_and(|comment| comment.lines_after() > 0)
        });

        let should_inline = !is_arrow_function_variables
            && !has_breaking_comment
            && (ts_type_argument_list.len() == 0 || first_argument_can_be_hugged_or_is_null_type);

        let delimiter_spacing = f.options().delimiter_spacing().value();

        if should_inline {
            if delimiter_spacing {
                write!(
                    f,
                    [
                        l_angle_token.format(),
                        space(),
                        ts_type_argument_list.format(),
                        space(),
                        r_angle_token.format()
                    ]
                )
            } else {
                write!(
                    f,
                    [
                        l_angle_token.format(),
                        ts_type_argument_list.format(),
                        r_angle_token.format()
                    ]
                )
            }
        } else {
            write!(
                f,
                [group(&format_args![
                    l_angle_token.format(),
                    soft_block_indent_with_maybe_space(
                        &ts_type_argument_list.format(),
                        delimiter_spacing
                    ),
                    r_angle_token.format()
                ])]
            )
        }
    }
}
