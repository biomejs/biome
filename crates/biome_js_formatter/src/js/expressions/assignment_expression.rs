use crate::js::expressions::sequence_expression::{is_left_operand, is_left_operand_parenthesized};
use crate::prelude::*;
use crate::utils::AnyJsAssignmentLike;

use biome_formatter::{FormatContext, write};
use biome_js_syntax::parentheses::NeedsParentheses;
use biome_js_syntax::{JsAssignmentExpression, JsSequenceExpression};

#[derive(Debug, Clone, Default)]
pub(crate) struct FormatJsAssignmentExpression;

impl FormatNodeRule<JsAssignmentExpression> for FormatJsAssignmentExpression {
    fn fmt_fields(&self, node: &JsAssignmentExpression, f: &mut JsFormatter) -> FormatResult<()> {
        write![f, [AnyJsAssignmentLike::from(node.clone())]]
    }

    fn needs_parentheses(&self, item: &JsAssignmentExpression) -> bool {
        item.needs_parentheses()
    }

    /// An assignment in a `for` head sequence only omits its parens when the sequence isn't
    /// nested in another one, so `for ((a = 1, b), c;;)` keeps them.
    fn needs_source_parentheses(&self, item: &JsAssignmentExpression, f: &JsFormatter) -> bool {
        let (Some(source_map), Some(mut sequence)) = (
            f.context().source_map(),
            item.parent::<JsSequenceExpression>(),
        ) else {
            return false;
        };
        let start = sequence.syntax().text_trimmed_range().start();
        while let Some(parent) = sequence.parent::<JsSequenceExpression>() {
            // `needs_parentheses` handles a sequence on the right, as in `a, (b = 1, c)`.
            if !is_left_operand(&sequence, &parent) {
                return false;
            }
            if is_left_operand_parenthesized(&parent, start, source_map) {
                return true;
            }
            sequence = parent;
        }
        false
    }
}

#[cfg(test)]
mod tests {

    use crate::{assert_needs_parentheses, assert_not_needs_parentheses};
    use biome_js_syntax::JsAssignmentExpression;

    #[test]
    fn needs_parentheses() {
        assert_not_needs_parentheses!("({ [a = 3]: value })", JsAssignmentExpression);
        assert_not_needs_parentheses!("class Test { [a = 3]: value }", JsAssignmentExpression);
        assert_not_needs_parentheses!("type Test  = { [a = 3]: value }", JsAssignmentExpression);
        assert_not_needs_parentheses!("interface Test { [a = 3]: value }", JsAssignmentExpression);

        assert_needs_parentheses!("a => (a = 3)", JsAssignmentExpression);
        assert_not_needs_parentheses!("a => { a = 3 }", JsAssignmentExpression);

        assert_not_needs_parentheses!("for(a = 3;;) {}", JsAssignmentExpression);
        assert_not_needs_parentheses!("for(a = 3, b = 2;;) {}", JsAssignmentExpression[1]);
        assert_not_needs_parentheses!("for(a = 3, b = 2, c= 3;;) {}", JsAssignmentExpression[2]);
        assert_needs_parentheses!("for(; a = 3; ) {}", JsAssignmentExpression);
        assert_not_needs_parentheses!("for(;;a = 3) {}", JsAssignmentExpression);

        assert_not_needs_parentheses!("for ((a, a = 3);;) {}", JsAssignmentExpression);
        assert_needs_parentheses!("for (; (a, a = 3);) {}", JsAssignmentExpression);
        assert_not_needs_parentheses!("for (;;(a, a = 3)) {}", JsAssignmentExpression);
        assert_needs_parentheses!("for (a, (b = 1, c);;) {}", JsAssignmentExpression);

        assert_not_needs_parentheses!("a = 3", JsAssignmentExpression);
        assert_needs_parentheses!("({ a } = { a: 3 })", JsAssignmentExpression);
    }
}
