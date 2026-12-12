use crate::prelude::*;
use biome_formatter::{format_args, write};
use biome_js_syntax::{JsSvelteAwaitBindingRoot, JsSvelteAwaitBindingRootFields};

#[derive(Debug, Clone, Default)]
pub(crate) struct FormatJsSvelteAwaitBindingRoot;

impl FormatNodeRule<JsSvelteAwaitBindingRoot> for FormatJsSvelteAwaitBindingRoot {
    fn fmt_fields(&self, node: &JsSvelteAwaitBindingRoot, f: &mut JsFormatter) -> FormatResult<()> {
        let JsSvelteAwaitBindingRootFields {
            binding,
            type_annotation,
            eof_token,
        } = node.as_fields();

        write!(
            f,
            [
                group(&format_args![binding.format(), type_annotation.format()]),
                eof_token.format(),
            ]
        )
    }
}
