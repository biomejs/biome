use crate::prelude::*;
use crate::utils::format_class::{
    FormatHeritageClause, FormatHeritageId, FormatHeritageTypeParameters,
    starts_with_qualified_name,
};

use biome_formatter::{format_args, write};
use biome_js_syntax::{TsInterfaceDeclaration, TsInterfaceDeclarationFields};

#[derive(Debug, Clone, Default)]
pub struct FormatTsInterfaceDeclaration;

impl FormatNodeRule<TsInterfaceDeclaration> for FormatTsInterfaceDeclaration {
    fn fmt_fields(&self, node: &TsInterfaceDeclaration, f: &mut JsFormatter) -> FormatResult<()> {
        let TsInterfaceDeclarationFields {
            interface_token,
            id,
            type_parameters,
            extends_clause,
            members,
            l_curly_token,
            r_curly_token,
        } = node.as_fields();

        let id = id?;
        let comments = f.comments();
        let has_multiple_heritage = extends_clause
            .as_ref()
            .is_some_and(|clause| clause.types().len() > 1);
        let group_mode = comments.has_trailing_comments(id.syntax())
            || type_parameters
                .as_ref()
                .is_some_and(|parameters| comments.has_trailing_comments(parameters.syntax()))
            || has_multiple_heritage
            || extends_clause
                .as_ref()
                .is_some_and(|clause| starts_with_qualified_name(&clause.types()));

        let head = format_with(|f| {
            write!(f, [space(), FormatHeritageId { id: &id }])?;

            if let Some(type_parameters) = &type_parameters {
                write!(
                    f,
                    [FormatHeritageTypeParameters {
                        type_parameters,
                        is_interface: true
                    }]
                )?;
            }

            Ok(())
        });

        let heritage_clause = format_with(|f| {
            if let Some(extends_clause) = &extends_clause {
                write!(
                    f,
                    [FormatHeritageClause::new(
                        extends_clause,
                        group_mode,
                        has_multiple_heritage
                    )]
                )?;
            }

            Ok(())
        });

        write!(f, [interface_token.format()])?;

        if group_mode {
            write!(f, [group(&format_args![head, indent(&heritage_clause)])])?;
        } else {
            write!(f, [head, heritage_clause])?;
        }

        write!(f, [space(), l_curly_token.format()])?;

        if members.is_empty() {
            write!(
                f,
                [format_dangling_comments(node.syntax()).with_block_indent()]
            )?;
        } else {
            write!(f, [block_indent(&members.format())])?;
        }

        write!(f, [r_curly_token.format()])
    }

    fn fmt_dangling_comments(
        &self,
        _: &TsInterfaceDeclaration,
        _: &mut JsFormatter,
    ) -> FormatResult<()> {
        // Handled inside of `fmt_fields`
        Ok(())
    }
}
