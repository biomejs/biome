use crate::prelude::*;

use biome_formatter::{format_args, write};
use biome_js_syntax::{
    AnyTsType, JsSyntaxToken, TsTypeConstraintClause, TsTypeConstraintClauseFields,
};
use biome_rowan::SyntaxResult;

#[derive(Debug, Clone, Default)]
pub struct FormatTsTypeConstraintClause;

impl FormatNodeRule<TsTypeConstraintClause> for FormatTsTypeConstraintClause {
    fn fmt_fields(&self, node: &TsTypeConstraintClause, f: &mut JsFormatter) -> FormatResult<()> {
        let TsTypeConstraintClauseFields { extends_token, ty } = node.as_fields();

        write!(
            f,
            [FormatTypeParameterClause {
                operator: extends_token,
                ty,
                group_name: "constraint",
            }]
        )
    }
}

/// Formats the `extends` or `=` of a type parameter and the type after it, which moves to the
/// next line if it doesn't fit after the operator.
pub(crate) struct FormatTypeParameterClause {
    pub(crate) operator: SyntaxResult<JsSyntaxToken>,
    pub(crate) ty: SyntaxResult<AnyTsType>,
    pub(crate) group_name: &'static str,
}

impl Format<JsFormatContext> for FormatTypeParameterClause {
    fn fmt(&self, f: &mut JsFormatter) -> FormatResult<()> {
        let ty = self.ty.as_ref().map_err(Clone::clone)?;

        // A union prints its own leading comments after the line break.
        let has_leading_own_line_comment = !matches!(ty, AnyTsType::TsUnionType(_))
            && f.comments().has_leading_own_line_comment(ty.syntax());
        if has_leading_own_line_comment {
            return write!(
                f,
                [
                    self.operator.format(),
                    indent(&format_args![hard_line_break(), ty.format()])
                ]
            );
        }

        let group_id = f.group_id(self.group_name);
        write!(
            f,
            [
                self.operator.format(),
                group(&indent(&soft_line_break_or_space())).with_group_id(Some(group_id)),
                line_suffix_boundary(),
                indent_if_group_breaks(&ty.format(), group_id)
            ]
        )
    }
}
