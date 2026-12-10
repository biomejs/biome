use crate::{prelude::*, utils::is_object_like_type};
use biome_formatter::{format_args, write};
use biome_js_syntax::TsIntersectionTypeElementList;
use biome_rowan::AstSeparatedList;

#[derive(Debug, Clone, Default)]
pub struct FormatTsIntersectionTypeElementList;

impl FormatRule<TsIntersectionTypeElementList> for FormatTsIntersectionTypeElementList {
    type Context = JsFormatContext;

    // [Prettier applies]: https://github.com/prettier/prettier/blob/3.10.1/src/language-js/print/intersection-type.js
    fn fmt(&self, node: &TsIntersectionTypeElementList, f: &mut JsFormatter) -> FormatResult<()> {
        let last_index = node.len().saturating_sub(1);
        let operator_linebreak = f.options().operator_linebreak();

        let mut is_prev_object_type_like = false;
        let mut is_chain_indented = false;
        let mut separator = None;

        for (index, element) in node.elements().enumerate() {
            let node = element.node()?;

            let is_object_type_like = is_object_like_type(node);

            let has_leading_own_line_comment =
                f.comments().has_leading_own_line_comment(node.syntax());

            // always inline first element
            if index == 0 {
                write!(f, [node.format()])?;
            } else if (!is_prev_object_type_like && !is_object_type_like)
                || has_leading_own_line_comment
            {
                // If no object is involved, or the element starts with an own-line comment, go
                // to the next line if it breaks. Keep `&` before an own-line comment: Prettier's
                // `& // c` moves the comment when formatted again.
                if operator_linebreak.is_before() && !has_leading_own_line_comment {
                    write!(
                        f,
                        [indent(&format_args![
                            soft_line_break_or_space(),
                            separator.format(),
                            space(),
                            node.format()
                        ])]
                    )?;
                } else {
                    write!(
                        f,
                        [
                            space(),
                            separator.format(),
                            indent(&format_args![soft_line_break_or_space(), node.format()])
                        ]
                    )?;
                }
            } else {
                write!(f, [space(), separator.format(), space()])?;

                if !is_prev_object_type_like || !is_object_type_like {
                    // indent if we move from object to non-object or vice versa, otherwise keep inline
                    is_chain_indented = index > 1;
                }

                if is_chain_indented {
                    write!(f, [indent(&node.format())])?;
                } else {
                    write!(f, [node.format()])?;
                }
            }

            separator = element.trailing_separator()?.cloned();
            if index == last_index
                && let Some(token) = &separator
            {
                write![f, [format_removed(token)]]?;
            }

            is_prev_object_type_like = is_object_type_like;
        }

        Ok(())
    }
}
