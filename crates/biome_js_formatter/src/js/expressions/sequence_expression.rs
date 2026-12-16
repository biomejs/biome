use crate::prelude::*;

use biome_formatter::{
    FormatContext, FormatRuleWithOptions, TransformSourceMap, format_args, write,
};
use biome_js_syntax::parentheses::NeedsParentheses;
use biome_js_syntax::{
    AnyJsExpression, AnyJsForInitializer, JsForStatement, JsSequenceExpression,
    JsSequenceExpressionFields, JsSyntaxKind, JsUnaryExpression,
};
use biome_rowan::{AstNode, SyntaxResult, TextRange, TextSize};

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

    /// The start of every sequence in the chain, if the syntax rewriter removed parentheses
    /// anywhere in the file.
    start: Option<TextSize>,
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
            start: f
                .context()
                .source_map()
                .map(|_| node.syntax().text_trimmed_range().start()),
        });

        let continued_left = match &left {
            Ok(AnyJsExpression::JsSequenceExpression(sequence))
                if !chain.start.zip(f.context().source_map()).is_some_and(
                    |(start, source_map)| is_left_operand_parenthesized(node, start, source_map),
                ) =>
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
        } else if node.parent::<JsUnaryExpression>().is_some() {
            write!(f, [group(&soft_block_indent(&format_inner))])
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
        f.context()
            .source_map()
            .is_some_and(|source_map| sequence_needs_source_parentheses(item, source_map))
    }
}

/// Returns `true` if `sequence` is the left operand of a sequence and had parentheses in the
/// source, as in `(a, b), c`.
pub(crate) fn sequence_needs_source_parentheses(
    sequence: &JsSequenceExpression,
    source_map: &TransformSourceMap,
) -> bool {
    sequence
        .parent::<JsSequenceExpression>()
        .is_some_and(|parent| {
            is_left_operand(sequence, &parent)
                && is_left_operand_parenthesized(
                    &parent,
                    sequence.syntax().text_trimmed_range().start(),
                    source_map,
                )
        })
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

/// Returns `true` if the source wraps the left operand of `sequence`, which starts at `start`, in
/// parentheses, as in `(a, b), c`.
pub(crate) fn is_left_operand_parenthesized(
    sequence: &JsSequenceExpression,
    start: TextSize,
    source_map: &TransformSourceMap,
) -> bool {
    let Some(last_token) = sequence
        .comma_token()
        .ok()
        .and_then(|comma| comma.prev_token())
    else {
        return false;
    };
    let end = last_token.text_trimmed_range().end();
    start < end && source_map.has_extended_trimmed_range(TextRange::new(start, end))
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
