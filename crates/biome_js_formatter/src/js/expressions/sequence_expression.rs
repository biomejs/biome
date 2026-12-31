use crate::prelude::*;

use biome_formatter::{
    FormatContext, FormatRuleWithOptions, TransformSourceMap, format_args, write,
};
use biome_js_syntax::parentheses::NeedsParentheses;
use biome_js_syntax::{
    AnyJsExpression, AnyJsForInitializer, JsForStatement, JsSequenceExpression,
    JsSequenceExpressionFields, JsSyntaxKind,
};
use biome_rowan::{AstNode, SyntaxResult, TextRange};
use std::iter;

#[derive(Debug, Clone, Default)]
pub(crate) struct FormatJsSequenceExpression {
    /// Set if the sequence is the left operand of a sequence that continues it.
    continued: Option<ContinuedSequence>,
}

/// The layout that the outermost sequence of an `a, b, c` chain passes to the sequences it contains.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ContinuedSequence {
    /// Whether the operands after the first are indented.
    indent: bool,

    /// Whether assignment operands need parentheses. Only `for` initializers and updates omit them.
    parenthesize_assignments: bool,
}

impl FormatRuleWithOptions<JsSequenceExpression> for FormatJsSequenceExpression {
    type Options = ContinuedSequence;

    fn with_options(mut self, options: Self::Options) -> Self {
        self.continued = Some(options);
        self
    }
}

impl FormatNodeRule<JsSequenceExpression> for FormatJsSequenceExpression {
    fn fmt_fields(&self, node: &JsSequenceExpression, f: &mut JsFormatter) -> FormatResult<()> {
        let JsSequenceExpressionFields {
            left,
            comma_token,
            right,
        } = node.as_fields();

        let chain = self.continued.unwrap_or_else(|| ContinuedSequence {
            indent: node.syntax().parent().is_some_and(|parent| {
                matches!(
                    parent.kind(),
                    JsSyntaxKind::JS_EXPRESSION_STATEMENT | JsSyntaxKind::JS_FOR_STATEMENT
                )
            }),
            parenthesize_assignments: !is_for_initializer_or_update(node),
        });

        let continued_left = match &left {
            Ok(AnyJsExpression::JsSequenceExpression(sequence))
                if !f
                    .context()
                    .source_map()
                    .is_some_and(|source_map| is_left_operand_parenthesized(node, source_map)) =>
            {
                Some(sequence)
            }
            _ => None,
        };
        let format_left = format_with(|f| match continued_left {
            Some(sequence) => write!(f, [sequence.format().with_options(chain)]),
            None => write!(f, [FormatSequenceOperand::new(&left, chain)]),
        });

        let format_inner = format_with(|f| {
            if chain.indent {
                write!(
                    f,
                    [
                        format_left,
                        comma_token.format(),
                        line_suffix_boundary(),
                        indent(&format_args![
                            soft_line_break_or_space(),
                            FormatSequenceOperand::new(&right, chain)
                        ])
                    ]
                )
            } else {
                write!(
                    f,
                    [
                        format_left,
                        comma_token.format(),
                        line_suffix_boundary(),
                        soft_line_break_or_space(),
                        FormatSequenceOperand::new(&right, chain)
                    ]
                )
            }
        });

        if self.continued.is_some() {
            write!(f, [format_inner])
        } else {
            write!(f, [group(&format_inner)])
        }
    }

    fn needs_parentheses(&self, item: &JsSequenceExpression) -> bool {
        item.needs_parentheses()
    }

    fn needs_source_parentheses(&self, item: &JsSequenceExpression, f: &JsFormatter) -> bool {
        if self.continued.is_some() {
            return false;
        }
        let (Some(source_map), Some(parent)) = (
            f.context().source_map(),
            item.parent::<JsSequenceExpression>(),
        ) else {
            return false;
        };
        is_left_operand(item, &parent) && is_left_operand_parenthesized(&parent, source_map)
    }
}

/// Formats an operand of a sequence, passing assignments the parentheses decision of the chain.
struct FormatSequenceOperand<'a> {
    operand: &'a SyntaxResult<AnyJsExpression>,
    parenthesize_assignments: bool,
}

impl<'a> FormatSequenceOperand<'a> {
    fn new(operand: &'a SyntaxResult<AnyJsExpression>, chain: ContinuedSequence) -> Self {
        Self {
            operand,
            parenthesize_assignments: chain.parenthesize_assignments,
        }
    }
}

impl Format<JsFormatContext> for FormatSequenceOperand<'_> {
    fn fmt(&self, f: &mut JsFormatter) -> FormatResult<()> {
        match self.operand {
            Ok(AnyJsExpression::JsAssignmentExpression(assignment)) => write!(
                f,
                [assignment
                    .format()
                    .with_options(self.parenthesize_assignments)]
            ),
            operand => write!(f, [operand.format()]),
        }
    }
}

fn is_for_initializer_or_update(sequence: &JsSequenceExpression) -> bool {
    sequence
        .parent::<JsForStatement>()
        .is_some_and(|for_statement| {
            let is_initializer = matches!(
                for_statement.initializer(),
                Some(AnyJsForInitializer::AnyJsExpression(initializer))
                    if initializer.syntax() == sequence.syntax()
            );
            is_initializer
                || for_statement
                    .update()
                    .is_some_and(|update| update.syntax() == sequence.syntax())
        })
}

pub(crate) fn is_left_operand(
    operand: &JsSequenceExpression,
    sequence: &JsSequenceExpression,
) -> bool {
    sequence
        .left()
        .is_ok_and(|left| left.syntax() == operand.syntax())
}

/// Returns `true` if the left operand of `sequence` is a sequence that the source wraps in
/// parentheses, as in `(a, b), c`.
///
/// Only looks at the end of the left operand, so that checking every sequence of a long chain
/// takes linear time.
pub(crate) fn is_left_operand_parenthesized(
    sequence: &JsSequenceExpression,
    source_map: &TransformSourceMap,
) -> bool {
    let (Ok(AnyJsExpression::JsSequenceExpression(left)), Ok(comma)) =
        (sequence.left(), sequence.comma_token())
    else {
        return false;
    };
    let (Ok(last_operand), Some(last_token)) = (left.right(), comma.prev_token()) else {
        return false;
    };

    // The last operand can have parentheses too, as in `a, (b), c`. Only a `)` after those closes
    // the parentheses around the whole left operand.
    let last_operand_end = source_map.trimmed_source_range(last_operand.syntax()).end();
    let last_token_range = last_token.text_trimmed_range();
    let comma_end = comma.text_trimmed_range().end();
    iter::once(last_token_range.end())
        .chain(
            last_token
                .trailing_trivia()
                .pieces()
                .map(|piece| piece.text_range().end()),
        )
        .any(|offset| {
            // The source has more text here than the tree if the rewriter removed a `)`.
            let text_end = source_map
                .source_range(TextRange::new(last_token_range.start(), offset))
                .end();
            let next_start = source_map
                .source_range(TextRange::new(offset, comma_end))
                .start();
            text_end < next_start && last_operand_end < next_start
        })
}

#[cfg(test)]
mod tests {

    use crate::{assert_needs_parentheses, assert_not_needs_parentheses};
    use biome_js_syntax::JsSequenceExpression;

    #[test]
    fn needs_parentheses() {
        assert_not_needs_parentheses!("function test() { return a, b }", JsSequenceExpression);
        assert_not_needs_parentheses!("function test() { throw a, b }", JsSequenceExpression);
        assert_not_needs_parentheses!("for (let i, x; i++, x++;) {}", JsSequenceExpression);
        assert_needs_parentheses!("a, b;", JsSequenceExpression);
        assert_needs_parentheses!("a, b, c", JsSequenceExpression[0]);
        assert_not_needs_parentheses!("a, b, c", JsSequenceExpression[1]);
        assert_needs_parentheses!("a, (b, c)", JsSequenceExpression[1]);
        assert_needs_parentheses!("a => a, b", JsSequenceExpression);
    }
}
