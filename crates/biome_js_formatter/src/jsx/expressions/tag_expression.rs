use crate::prelude::*;
use crate::utils::AnyJsAssignmentLike;
use crate::utils::jsx::{WrapState, get_wrap_state};
use crate::verbatim::{format_suppressed_node, format_suppressed_node_skip_comments};

use biome_formatter::{format_args, write};
use biome_js_syntax::parentheses::NeedsParentheses;
use biome_js_syntax::{
    JsArrowFunctionExpression, JsCallArgumentList, JsCallExpression, JsSyntaxKind,
    JsxExpressionChild, JsxTagExpression,
};
use biome_rowan::AstNode;

#[derive(Debug, Clone, Default)]
pub struct FormatJsxTagExpression {
    skip_comments: bool,
}

impl FormatJsxTagExpression {
    pub(crate) fn without_comments() -> Self {
        Self {
            skip_comments: true,
        }
    }
}

impl FormatNodeRule<JsxTagExpression> for FormatJsxTagExpression {
    fn fmt_fields(&self, node: &JsxTagExpression, f: &mut JsFormatter) -> FormatResult<()> {
        let wrap = get_wrap_state(node);

        match wrap {
            WrapState::NoWrap => {
                write![
                    f,
                    [
                        (!self.skip_comments).then_some(format_leading_comments(node.syntax())),
                        node.tag().format(),
                        (!self.skip_comments).then_some(format_trailing_comments(node.syntax()))
                    ]
                ]
            }
            WrapState::WrapOnBreak => {
                let should_expand = should_expand(node);
                let needs_parentheses = node.needs_parentheses();

                let format_inner = format_with(|f| {
                    if !needs_parentheses {
                        write!(f, [if_group_breaks(&token("("))])?;
                    }

                    write!(
                        f,
                        [soft_block_indent(&format_args![
                            (!self.skip_comments).then_some(format_leading_comments(node.syntax())),
                            node.tag().format(),
                            (!self.skip_comments)
                                .then_some(format_trailing_comments(node.syntax()))
                        ])]
                    )?;

                    if !needs_parentheses {
                        write!(f, [if_group_breaks(&token(")"))])?;
                    }

                    Ok(())
                });

                write!(f, [group(&format_inner).should_expand(should_expand)])
            }
        }
    }

    fn fmt_suppressed(&self, node: &JsxTagExpression, f: &mut JsFormatter) -> FormatResult<()> {
        // Default values don't break after the `=`, so the tag keeps its comments in its
        // parentheses.
        let is_default_value = node
            .syntax()
            .parent()
            .filter(|parent| parent.kind() == JsSyntaxKind::JS_INITIALIZER_CLAUSE)
            .and_then(|initializer| initializer.parent())
            .is_some_and(|owner| !AnyJsAssignmentLike::can_cast(owner.kind()));

        if is_default_value && f.comments().has_leading_own_line_comment(node.syntax()) {
            write!(
                f,
                [
                    token("("),
                    block_indent(&format_args![
                        format_leading_comments(node.syntax()),
                        format_suppressed_node_skip_comments(node.syntax()).with_parentheses(false),
                        format_trailing_comments(node.syntax())
                    ]),
                    token(")")
                ]
            )
        } else {
            write!(
                f,
                [format_suppressed_node(node.syntax())
                    .with_parentheses(self.prints_parentheses(node, f))]
            )
        }
    }

    fn needs_parentheses(&self, item: &JsxTagExpression) -> bool {
        item.needs_parentheses()
    }

    fn fmt_leading_comments(&self, _: &JsxTagExpression, _: &mut JsFormatter) -> FormatResult<()> {
        // Handled as part of `fmt_fields`
        Ok(())
    }

    fn fmt_trailing_comments(&self, _: &JsxTagExpression, _: &mut JsFormatter) -> FormatResult<()> {
        // handled as part of `fmt_fields`
        Ok(())
    }
}

/// This is a very special situation where we're returning a JsxElement
/// from an arrow function that's passed as an argument to a function,
/// which is itself inside a JSX expression child.
///
/// If you're wondering why this is the only other case, it's because
/// Prettier defines it to be that way.
///
/// ```jsx
///  let bar = <div>
///    {foo(() => <div> the quick brown fox jumps over the lazy dog </div>)}
///  </div>;
/// ```
pub fn should_expand(expression: &JsxTagExpression) -> bool {
    let arrow = match expression.syntax().parent() {
        Some(parent) if JsArrowFunctionExpression::can_cast(parent.kind()) => parent,
        _ => return false,
    };

    let call = match arrow.parent() {
        // Argument
        Some(grand_parent) if JsCallArgumentList::can_cast(grand_parent.kind()) => {
            let maybe_call_expression = grand_parent.grand_parent();

            match maybe_call_expression {
                Some(call) if JsCallExpression::can_cast(call.kind()) => call,
                _ => return false,
            }
        }
        // Callee
        Some(grand_parent) if JsCallExpression::can_cast(grand_parent.kind()) => grand_parent,
        _ => return false,
    };

    call.parent()
        .is_some_and(|parent| JsxExpressionChild::can_cast(parent.kind()))
}
