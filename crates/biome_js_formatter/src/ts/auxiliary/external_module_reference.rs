use crate::prelude::*;

use biome_formatter::write;
use biome_js_syntax::TsExternalModuleReference;
use biome_js_syntax::TsExternalModuleReferenceFields;

#[derive(Debug, Clone, Default)]
pub struct FormatTsExternalModuleReference;

impl FormatNodeRule<TsExternalModuleReference> for FormatTsExternalModuleReference {
    fn fmt_fields(
        &self,
        node: &TsExternalModuleReference,
        f: &mut JsFormatter,
    ) -> FormatResult<()> {
        let TsExternalModuleReferenceFields {
            require_token,
            l_paren_token,
            source,
            r_paren_token,
        } = node.as_fields();

        let source = source?;

        write!(f, [require_token.format(), l_paren_token.format()])?;

        // A module name without comments never breaks, like the argument of `require("a")`.
        if f.comments().has_comments(source.syntax()) {
            write!(f, [group(&soft_block_indent(&source.format()))])?;
        } else {
            write!(f, [source.format()])?;
        }

        write!(f, [r_paren_token.format()])
    }
}
