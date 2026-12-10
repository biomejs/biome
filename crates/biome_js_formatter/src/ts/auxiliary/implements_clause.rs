use crate::prelude::*;

use crate::utils::format_class::FormatHeritageTypes;
use biome_formatter::write;
use biome_js_syntax::JsSyntaxKind;
use biome_js_syntax::TsImplementsClause;
use biome_js_syntax::TsImplementsClauseFields;

#[derive(Debug, Clone, Default)]
pub struct FormatTsImplementsClause;

impl FormatNodeRule<TsImplementsClause> for FormatTsImplementsClause {
    fn fmt_fields(&self, node: &TsImplementsClause, f: &mut JsFormatter) -> FormatResult<()> {
        let TsImplementsClauseFields {
            implements_token,
            types,
        } = node.as_fields();

        let is_after_extends_clause = node
            .syntax()
            .prev_sibling()
            .is_some_and(|sibling| sibling.kind() == JsSyntaxKind::JS_EXTENDS_CLAUSE);

        write!(
            f,
            [
                implements_token.format(),
                FormatHeritageTypes::new(&types, is_after_extends_clause)
            ]
        )
    }
}
