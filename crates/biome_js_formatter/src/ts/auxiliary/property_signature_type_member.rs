use crate::comments::FormatJsLeadingComment;
use crate::prelude::*;
use crate::utils::FormatTypeMemberSeparator;

use biome_formatter::{FormatRefWithRule, format_args, write};
use biome_js_syntax::{TsPropertySignatureTypeMember, TsPropertySignatureTypeMemberFields};

#[derive(Debug, Clone, Default)]
pub struct FormatTsPropertySignatureTypeMember;

impl FormatNodeRule<TsPropertySignatureTypeMember> for FormatTsPropertySignatureTypeMember {
    fn fmt_fields(
        &self,
        node: &TsPropertySignatureTypeMember,
        f: &mut JsFormatter,
    ) -> FormatResult<()> {
        let TsPropertySignatureTypeMemberFields {
            readonly_token,
            name,
            optional_token,
            type_annotation,
            separator_token,
        } = node.as_fields();

        write![
            f,
            [
                readonly_token.format(),
                maybe_space(readonly_token.is_some()),
                name.format(),
                optional_token.format(),
                type_annotation.format(),
                FormatTypeMemberSeparator::new(separator_token.as_ref()),
                FormatPropertySignatureDanglingComments { node }
            ]
        ]
    }

    fn fmt_dangling_comments(
        &self,
        _: &TsPropertySignatureTypeMember,
        _: &mut JsFormatter,
    ) -> FormatResult<()> {
        // Formatted inside of `fmt_fields`
        Ok(())
    }
}

/// Formats the line comments that follow the `:` at the end of the member's line.
struct FormatPropertySignatureDanglingComments<'a> {
    node: &'a TsPropertySignatureTypeMember,
}

impl Format<JsFormatContext> for FormatPropertySignatureDanglingComments<'_> {
    fn fmt(&self, f: &mut JsFormatter) -> FormatResult<()> {
        let comments = f.comments().clone();
        for comment in comments.dangling_comments(self.node.syntax()) {
            let format_comment = FormatRefWithRule::new(comment, FormatJsLeadingComment);
            comment.mark_formatted();
            write!(
                f,
                [
                    line_suffix(&format_args![space(), format_comment]),
                    expand_parent()
                ]
            )?;
        }
        Ok(())
    }
}
