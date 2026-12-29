use crate::prelude::*;

use biome_formatter::{Expand, write};
use biome_js_syntax::{
    AnyJsImportAssertionEntry, JsImportAssertion, JsImportAssertionEntryList,
    JsImportAssertionFields, inner_string_text,
};
use biome_rowan::AstSeparatedList;

#[derive(Debug, Clone, Default)]
pub(crate) struct FormatJsImportAssertion;

impl FormatNodeRule<JsImportAssertion> for FormatJsImportAssertion {
    fn fmt_fields(&self, node: &JsImportAssertion, f: &mut JsFormatter) -> FormatResult<()> {
        let JsImportAssertionFields {
            l_curly_token,
            assertions,
            r_curly_token,
            with_token,
        } = node.as_fields();

        write!(
            f,
            [
                space(),
                with_token.format(),
                space(),
                l_curly_token.format()
            ]
        )?;

        if assertions.is_empty() {
            write!(
                f,
                [format_dangling_comments(node.syntax()).with_soft_block_indent()]
            )?;
        } else if let Some(entry) = single_type_entry(&assertions, f.comments()) {
            // `with { type: "json" }` stays on one line, however long the import is.
            let bracket_spacing = f.options().bracket_spacing().value();
            write!(f, [bracket_spacing.then_some(space()), entry.format()])?;
            if let Some(comma) = assertions.trailing_separator() {
                write!(f, [format_removed(&comma)])?;
            }
            write!(f, [bracket_spacing.then_some(space())])?;
        } else {
            let should_expand = match f.options().expand() {
                Expand::Always => true,
                Expand::Never => false,
                Expand::Auto => assertions.syntax().has_leading_newline(),
            };

            write!(
                f,
                [group(&soft_block_indent_with_maybe_space(
                    &assertions.format(),
                    f.options().bracket_spacing().value()
                ))
                .should_expand(should_expand)]
            )?;
        }

        write!(f, [r_curly_token.format()])
    }

    fn fmt_dangling_comments(
        &self,
        _: &JsImportAssertion,
        _: &mut JsFormatter,
    ) -> FormatResult<()> {
        // Handled as part of `fmt_fields`
        Ok(())
    }
}

/// Returns the only entry of `assertions` if it's a `type` key with a string value and no
/// comments.
fn single_type_entry(
    assertions: &JsImportAssertionEntryList,
    comments: &JsComments,
) -> Option<AnyJsImportAssertionEntry> {
    if assertions.len() != 1 {
        return None;
    }
    let entry = assertions.first()?.ok()?;
    let is_type = entry
        .as_js_import_assertion_entry()?
        .key()
        .is_ok_and(|key| inner_string_text(&key) == "type");
    (is_type && !comments.has_comments(entry.syntax())).then_some(entry)
}
