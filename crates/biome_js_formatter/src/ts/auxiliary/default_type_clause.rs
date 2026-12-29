use crate::prelude::*;
use crate::ts::auxiliary::type_constraint_clause::FormatTypeParameterClause;

use biome_formatter::write;
use biome_js_syntax::{TsDefaultTypeClause, TsDefaultTypeClauseFields};

#[derive(Debug, Clone, Default)]
pub struct FormatTsDefaultTypeClause;

impl FormatNodeRule<TsDefaultTypeClause> for FormatTsDefaultTypeClause {
    fn fmt_fields(&self, node: &TsDefaultTypeClause, f: &mut JsFormatter) -> FormatResult<()> {
        let TsDefaultTypeClauseFields { eq_token, ty } = node.as_fields();

        write!(
            f,
            [FormatTypeParameterClause {
                operator: eq_token,
                ty,
                group_name: "default",
            }]
        )
    }
}
