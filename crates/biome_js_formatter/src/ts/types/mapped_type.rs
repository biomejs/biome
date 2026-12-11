use crate::comments::FormatJsLeadingComment;
use crate::prelude::*;
use crate::utils::FormatOptionalSemicolon;

use biome_formatter::{FormatRefWithRule, format_args, write};
use biome_js_syntax::{JsSyntaxToken, TsMappedType, TsMappedTypeFields};

#[derive(Debug, Clone, Default)]
pub struct FormatTsMappedType;

impl FormatNodeRule<TsMappedType> for FormatTsMappedType {
    fn fmt_fields(&self, node: &TsMappedType, f: &mut JsFormatter) -> FormatResult<()> {
        let TsMappedTypeFields {
            l_curly_token,
            semicolon_token,
            r_curly_token,
            ..
        } = node.as_fields();

        let l_curly_token = l_curly_token?;
        let should_expand = has_line_break_after_l_curly(&l_curly_token);
        let should_insert_space_around_brackets = f.options().bracket_spacing().value();
        write!(
            f,
            [
                l_curly_token.format(),
                group(&soft_block_indent_with_maybe_space(
                    &format_args![
                        FormatMappedTypeDanglingComments { node },
                        group(&FormatMappedTypeMember { node }),
                        if_group_breaks(&FormatOptionalSemicolon::new(semicolon_token.as_ref()))
                    ],
                    should_insert_space_around_brackets
                ))
                .should_expand(should_expand),
                r_curly_token.format(),
            ]
        )
    }

    fn fmt_dangling_comments(&self, _: &TsMappedType, _: &mut JsFormatter) -> FormatResult<()> {
        // Handled inside of `fmt_fields`
        Ok(())
    }
}

/// Formats the member of a mapped type, `readonly [K in T as U]?: V`, with the key in brackets
/// that break onto their own lines when it doesn't fit.
struct FormatMappedTypeMember<'a> {
    node: &'a TsMappedType,
}

impl Format<JsFormatContext> for FormatMappedTypeMember<'_> {
    fn fmt(&self, f: &mut JsFormatter) -> FormatResult<()> {
        let TsMappedTypeFields {
            readonly_modifier,
            l_brack_token,
            r_brack_token,
            optional_modifier,
            mapped_type,
            ..
        } = self.node.as_fields();

        if let Some(readonly_modifier) = &readonly_modifier {
            write!(f, [readonly_modifier.format(), space()])?;
        }

        let key = FormatMappedTypeKey { node: self.node };
        if f.options().delimiter_spacing().value() {
            write!(
                f,
                [group(&format_args![
                    l_brack_token.format(),
                    indent(&format_args![soft_line_break_or_space(), key]),
                    soft_line_break_or_space(),
                    r_brack_token.format(),
                ])]
            )?;
        } else {
            write!(
                f,
                [group(&format_args![
                    l_brack_token.format(),
                    soft_block_indent(&key),
                    r_brack_token.format(),
                ])]
            )?;
        }

        let type_annotation_has_leading_comment = mapped_type
            .as_ref()
            .is_some_and(|annotation| f.comments().has_leading_comments(annotation.syntax()));
        write!(
            f,
            [
                optional_modifier.format(),
                type_annotation_has_leading_comment.then_some(space()),
                mapped_type.format(),
            ]
        )
    }
}

/// Formats the key of a mapped type, `K in T as U`.
struct FormatMappedTypeKey<'a> {
    node: &'a TsMappedType,
}

impl Format<JsFormatContext> for FormatMappedTypeKey<'_> {
    fn fmt(&self, f: &mut JsFormatter) -> FormatResult<()> {
        let TsMappedTypeFields {
            property_name,
            in_token,
            keys_type,
            as_clause,
            ..
        } = self.node.as_fields();

        write!(
            f,
            [
                property_name.format(),
                space(),
                in_token.format(),
                space(),
                keys_type.format(),
            ]
        )?;
        if let Some(as_clause) = &as_clause {
            write!(f, [space(), as_clause.format()])?;
        }
        Ok(())
    }
}

/// Formats the comments before `[` on their own lines. The last one stays on the line of the
/// member if it is a block comment without a line break after it and the member fits.
struct FormatMappedTypeDanglingComments<'a> {
    node: &'a TsMappedType,
}

impl Format<JsFormatContext> for FormatMappedTypeDanglingComments<'_> {
    fn fmt(&self, f: &mut JsFormatter) -> FormatResult<()> {
        let comments = f.comments().clone();
        let mut dangling = comments
            .dangling_comments(self.node.syntax())
            .iter()
            .peekable();

        while let Some(comment) = dangling.next() {
            let format_comment = FormatRefWithRule::new(comment, FormatJsLeadingComment);
            comment.mark_formatted();

            match dangling.peek() {
                Some(next) if next.lines_before() > 1 => {
                    write!(f, [format_comment, empty_line()])?;
                }
                Some(_) => write!(f, [format_comment, hard_line_break()])?,
                None if comment.kind().is_line() || comment.lines_after() > 0 => {
                    write!(f, [format_comment, hard_line_break()])?;
                }
                None => write!(
                    f,
                    [group(&format_args![
                        format_comment,
                        soft_line_break_or_space()
                    ])]
                )?,
            }
        }

        Ok(())
    }
}

/// Returns `true` if there is a line break between `{` and the next token.
fn has_line_break_after_l_curly(l_curly: &JsSyntaxToken) -> bool {
    let next_leading_trivia = l_curly.next_token().map(|token| token.leading_trivia());
    l_curly
        .trailing_trivia()
        .pieces()
        .chain(
            next_leading_trivia
                .iter()
                .flat_map(|trivia| trivia.pieces()),
        )
        .any(|piece| {
            piece.is_newline()
                || piece
                    .as_comments()
                    .is_some_and(|comment| comment.has_newline())
        })
}
