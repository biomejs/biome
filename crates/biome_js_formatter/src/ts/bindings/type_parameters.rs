use crate::prelude::*;
use crate::utils::test_call::is_test_call_argument;
use biome_formatter::FormatError::SyntaxError;
use biome_formatter::{FormatRuleWithOptions, RemoveSoftLinesBuffer, format_args, write};
use biome_js_syntax::{TsTypeParameters, TsTypeParametersFields};
use biome_rowan::SyntaxResult;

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
        } else if is_test_call_argument_type_parameters(node, f)? {
            // Keeps `it("name", <T>(done) => {})` on the line of the test call.
            let mut buffer = RemoveSoftLinesBuffer::new(f);
            write!(
                buffer,
                [
                    l_angle_token.format(),
                    delimiter_spacing.then_some(space()),
                    items.format(),
                    delimiter_spacing.then_some(space()),
                    r_angle_token.format()
                ]
            )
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

/// Returns `true` for the type parameters of a test call callback, unless a
/// parameter has a comment that requires a line break.
fn is_test_call_argument_type_parameters(
    node: &TsTypeParameters,
    f: &JsFormatter,
) -> SyntaxResult<bool> {
    let Some(function) = node.syntax().parent() else {
        return Ok(false);
    };

    if !is_test_call_argument(&function)? {
        return Ok(false);
    }

    let has_breaking_comment = node.items().iter().flatten().any(|parameter| {
        f.comments()
            .leading_trailing_comments(parameter.syntax())
            .any(|comment| comment.kind().is_line() || comment.lines_after() > 0)
    });

    Ok(!has_breaking_comment)
}
