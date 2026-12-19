use crate::prelude::*;
use biome_formatter::FormatError::SyntaxError;
use biome_formatter::{FormatRuleWithOptions, format_args, write};
use biome_js_syntax::{TsTypeParameters, TsTypeParametersFields};

#[derive(Debug, Copy, Clone, Default)]
pub(crate) struct FormatTsTypeParametersOptions {
    pub(crate) is_type_or_interface_decl: bool,
    /// Indents the trailing comments, which print after the `>` of the type parameters.
    pub(crate) indent_trailing_comments: bool,
}
#[derive(Debug, Clone, Default)]
pub(crate) struct FormatTsTypeParameters {
    options: FormatTsTypeParametersOptions,
}

impl FormatRuleWithOptions<TsTypeParameters> for FormatTsTypeParameters {
    type Options = FormatTsTypeParametersOptions;

    fn with_options(mut self, options: Self::Options) -> Self {
        self.options = options;
        self
    }
}

impl FormatNodeRule<TsTypeParameters> for FormatTsTypeParameters {
    fn fmt_fields(&self, node: &TsTypeParameters, f: &mut JsFormatter) -> FormatResult<()> {
        let TsTypeParametersFields {
            items,
            r_angle_token,
            l_angle_token,
        } = node.as_fields();

        let delimiter_spacing = f.options().delimiter_spacing().value();

        if items.is_empty() && self.options.is_type_or_interface_decl {
            write!(f, [l_angle_token.format(), r_angle_token.format()])
        } else if items.is_empty() {
            Err(SyntaxError)
        } else {
            write!(
                f,
                [group(&format_args![
                    l_angle_token.format(),
                    soft_block_indent_with_maybe_space(&items.format(), delimiter_spacing),
                    r_angle_token.format()
                ])]
            )
        }
    }

    fn fmt_trailing_comments(
        &self,
        node: &TsTypeParameters,
        f: &mut JsFormatter,
    ) -> FormatResult<()> {
        if self.options.indent_trailing_comments {
            write!(f, [indent(&format_trailing_comments(node.syntax()))])
        } else {
            write!(f, [format_trailing_comments(node.syntax())])
        }
    }
}
