use crate::prelude::*;
use crate::utils::{FormatTypeMemberSeparator, should_hug_type};

use biome_formatter::{Buffer, format_args, write};
use biome_js_syntax::TsUnionTypeFields;
use biome_js_syntax::parentheses::NeedsParentheses;
use biome_js_syntax::{
    AnyTsType, JsSyntaxKind, JsSyntaxNode, JsSyntaxToken, TsConditionalType,
    TsTupleTypeElementList, TsUnionType,
};
use biome_rowan::SyntaxNodeOptionExt;

#[derive(Debug, Clone, Default)]
pub struct FormatTsUnionType;

impl FormatNodeRule<TsUnionType> for FormatTsUnionType {
    // [Prettier applies]: https://github.com/prettier/prettier/blob/3.10.1/src/language-js/print/union-type.js
    fn fmt_fields(&self, node: &TsUnionType, f: &mut JsFormatter) -> FormatResult<()> {
        let TsUnionTypeFields {
            leading_separator_token,
            types,
        } = node.as_fields();

        // ```ts
        // {
        //   a: string
        // } | null | void
        // ```
        // should be inlined and not be printed in the multi-line variant
        let should_hug = should_hug_type(&node.clone().into(), f);
        if should_hug {
            return write!(
                f,
                [
                    FormatTypeMemberSeparator::new(leading_separator_token.as_ref()),
                    types.format().with_options(should_hug)
                ]
            );
        }

        let union_type_at_top = single_member_wrapper_top(node.syntax());

        let should_indent = should_indent(&union_type_at_top);

        let is_inside_complex_tuple_type = node
            .parent::<TsTupleTypeElementList>()
            .is_some_and(|tuple| tuple.len() > 1);

        // Members break onto `| `-prefixed lines only when they don't fit on one line, which
        // can be the line after the one that the union starts on.
        let printed = format_with(|f| {
            if self.prints_own_comments(node) {
                write!(f, [format_leading_comments(node.syntax())])?;
            }
            write!(
                f,
                [group(&format_args![
                    FormatUnionLeadingSeparator {
                        leading_separator: leading_separator_token.as_ref(),
                    },
                    types.format()
                ])]
            )
        });

        // it is necessary to add parentheses for unions in intersections
        // ```ts
        // type Some = B & (C | A) & D
        // ```
        if node.needs_parentheses() {
            write!(
                f,
                [group(&format_args![
                    indent(&format_args![soft_line_break(), printed]),
                    soft_line_break()
                ])]
            )
        } else if is_inside_complex_tuple_type {
            write!(
                f,
                [group(&format_args![
                    indent(&format_args![
                        if_group_breaks(&format_args![token("("), soft_line_break()]),
                        printed
                    ]),
                    soft_line_break(),
                    if_group_breaks(&token(")"))
                ])]
            )
        } else if should_indent {
            // Own trailing line comments break the group, moving the union to the next line.
            let format_trailing = format_with(|f| {
                if self.prints_own_trailing_comments(node, f) {
                    write!(f, [format_trailing_comments(node.syntax())])?;
                }
                Ok(())
            });
            write!(
                f,
                [group(&indent(&format_args![
                    soft_line_break(),
                    printed, format_trailing
                ]))]
            )
        } else {
            write!(f, [printed])
        }
    }

    fn fmt_leading_comments(&self, node: &TsUnionType, f: &mut JsFormatter) -> FormatResult<()> {
        if self.prints_own_comments(node) && !should_hug_type(&node.clone().into(), f) {
            Ok(())
        } else {
            format_leading_comments(node.syntax()).fmt(f)
        }
    }

    fn fmt_trailing_comments(&self, node: &TsUnionType, f: &mut JsFormatter) -> FormatResult<()> {
        if self.prints_own_trailing_comments(node, f) {
            Ok(())
        } else {
            format_trailing_comments(node.syntax()).fmt(f)
        }
    }

    fn needs_parentheses(&self, item: &TsUnionType) -> bool {
        item.needs_parentheses()
    }

    fn is_suppressed(&self, node: &TsUnionType, f: &JsFormatter) -> bool {
        f.comments().mark_suppression_checked(node.syntax());

        if node.types().is_empty() {
            f.comments().is_suppressed(node.syntax())
        } else {
            // Suppression applies to first variant
            false
        }
    }
}

impl FormatTsUnionType {
    /// Returns `true` if the union prints its leading comments after the line break that
    /// precedes it, rather than its parent printing them before it.
    fn prints_own_comments(&self, node: &TsUnionType) -> bool {
        let top = single_member_wrapper_top(node.syntax());
        !matches!(
            top.parent().kind(),
            Some(
                JsSyntaxKind::TS_UNION_TYPE_VARIANT_LIST
                    | JsSyntaxKind::TS_INTERSECTION_TYPE_ELEMENT_LIST
            )
        ) && !top
            .parent()
            .and_then(TsTupleTypeElementList::cast)
            .is_some_and(|tuple| tuple.len() > 1)
    }

    /// Returns `true` if the union prints its trailing comments inside the indented group that
    /// starts with the line break before it.
    fn prints_own_trailing_comments(&self, node: &TsUnionType, f: &JsFormatter) -> bool {
        self.prints_own_comments(node)
            && !node.needs_parentheses()
            && should_indent(&single_member_wrapper_top(node.syntax()))
            && !should_hug_type(&node.clone().into(), f)
    }
}

/// Returns `true` if the union, whose outermost single-member wrapper is `top`, indents its
/// members on the line after the one it starts on when they don't fit.
fn should_indent(top: &JsSyntaxNode) -> bool {
    let parent = top.parent();

    // These parents have indent for their content, so we don't need to indent here.
    // A type alias always uses the break-after-operator layout for a union that
    // can't be hugged, and indents the union itself.
    let is_indented_by_parent = matches!(
        parent.kind(),
        Some(
            JsSyntaxKind::TS_TYPE_ALIAS_DECLARATION
                | JsSyntaxKind::TS_TYPE_ASSERTION_EXPRESSION
                | JsSyntaxKind::TS_TUPLE_TYPE_ELEMENT_LIST
                | JsSyntaxKind::TS_TYPE_ASSERTION_ASSIGNMENT
                | JsSyntaxKind::TS_TYPE_ARGUMENT_LIST
        )
    );
    // A conditional type aligns its branches after `? ` and `: `.
    let is_conditional_branch =
        parent
            .and_then(TsConditionalType::cast)
            .is_some_and(|conditional| {
                conditional.true_type().is_ok_and(|ty| ty.syntax() == top)
                    || conditional.false_type().is_ok_and(|ty| ty.syntax() == top)
            });
    !is_indented_by_parent && !is_conditional_branch
}

/// Returns the outermost union or intersection with a single member that wraps `node`, or `node`
/// itself. The formatter prints only the member of such a type:
///
/// ```ts
/// type A = | (& (B | C));
/// //       ^^^^^^^^^^^^^ the top of `B | C`
/// ```
fn single_member_wrapper_top(node: &JsSyntaxNode) -> JsSyntaxNode {
    let mut top = node.clone();
    while let Some(grand_parent) = top.grand_parent() {
        let is_single_member = match AnyTsType::cast(grand_parent.clone()) {
            Some(AnyTsType::TsUnionType(union)) => union.types().len() == 1,
            Some(AnyTsType::TsIntersectionType(intersection)) => intersection.types().len() == 1,
            _ => false,
        };
        if !is_single_member {
            break;
        }
        top = grand_parent;
    }
    top
}

/// Prints the `| ` before the first member when the members break onto separate lines.
struct FormatUnionLeadingSeparator<'a> {
    leading_separator: Option<&'a JsSyntaxToken>,
}

impl Format<JsFormatContext> for FormatUnionLeadingSeparator<'_> {
    fn fmt(&self, f: &mut JsFormatter) -> FormatResult<()> {
        match self.leading_separator {
            Some(separator) => format_only_if_breaks(
                separator,
                &format_args![separator.format(), space()],
                on_skipped,
            )
            .fmt(f),
            None => write!(f, [if_group_breaks(&format_args![token("|"), space()])]),
        }
    }
}
