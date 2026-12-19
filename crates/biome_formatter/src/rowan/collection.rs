use crate::prelude::*;
use crate::{CstFormatContext, Expand, GroupId, format_args, write};
use biome_rowan::{Language, SyntaxNode};

pub struct FormatCollection<'a, L: Language, Members> {
    pub node: &'a SyntaxNode<L>,
    pub members: Members,
    pub len: usize,
    pub expand: Expand,
    pub spacing: bool,
    pub group_id: Option<GroupId>,
    pub should_break: bool,
    pub allow_inline_parent: bool,
}

impl<Context, Members> Format<Context> for FormatCollection<'_, Context::Language, Members>
where
    Context: CstFormatContext,
    Members: Format<Context>,
{
    fn fmt(&self, f: &mut Formatter<Context>) -> FormatResult<()> {
        if self.len == 0 {
            let comments = f.comments().dangling_comments(self.node);

            if comments.is_empty() {
                return Ok(());
            }

            let should_break = self.expand != Expand::WhenMultiple
                || comments
                    .iter()
                    .any(|comment| !comment.kind().is_inline_block());

            return write!(
                f,
                [group(&soft_block_indent_with_maybe_space(
                    &format_dangling_comments(self.node),
                    self.spacing
                ))
                .should_expand(should_break)]
            );
        }

        let has_comments = f.comments().has_dangling_comments(self.node);
        let members = format_with(|f| {
            write!(f, [&self.members])?;

            if has_comments {
                write!(f, [format_dangling_comments(self.node)])?;
            }

            Ok(())
        });
        let should_expand =
            has_comments || self.should_break || self.expand.should_expand_for_length(self.len);

        if self.expand == Expand::WhenMultiple && self.len == 1 {
            let id = self.group_id.unwrap_or_else(|| f.group_id("single member"));
            let line = if self.spacing {
                soft_line_break_or_space()
            } else {
                soft_line_break()
            };

            // A nested collection can break without adding an indent for its inline parent
            return write!(
                f,
                [group(&format_args![
                    indent_if_group_breaks(&format_args![line, &members], id),
                    line
                ])
                .with_group_id(Some(id))
                .should_expand(should_expand)]
            );
        }

        let content = soft_block_indent_with_maybe_space(&members, self.spacing);

        // Only a nested collection should stop the break from reaching its parent
        let layout = if self.expand == Expand::WhenMultiple && self.allow_inline_parent {
            boundary_group(&content)
        } else {
            group(&content)
        };

        write!(
            f,
            [layout
                .with_group_id(self.group_id)
                .should_expand(should_expand)]
        )
    }
}
