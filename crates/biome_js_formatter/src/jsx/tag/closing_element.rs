use crate::jsx::tag::opening_element::FormatJsxElementName;
use crate::prelude::*;
use crate::utils::jsx::can_line_comment_follow_jsx;

use biome_formatter::write;
use biome_js_syntax::{JsxClosingElement, JsxClosingElementFields, JsxElement};

#[derive(Debug, Clone, Default)]
pub struct FormatJsxClosingElement;

impl FormatNodeRule<JsxClosingElement> for FormatJsxClosingElement {
    fn fmt_fields(&self, node: &JsxClosingElement, f: &mut JsFormatter) -> FormatResult<()> {
        let JsxClosingElementFields {
            l_angle_token,
            slash_token,
            name,
            r_angle_token,
        } = node.as_fields();
        let name = name?;

        write![
            f,
            [
                l_angle_token.format(),
                slash_token.format(),
                FormatJsxElementName::new_closing(&name),
            ]
        ]?;

        let can_comment_follow = node
            .parent::<JsxElement>()
            .is_some_and(|element| can_line_comment_follow_jsx(element.syntax()));
        if !can_comment_follow {
            write!(f, [line_suffix_boundary()])?;
        }

        write!(f, [r_angle_token.format()])
    }
}
