use crate::prelude::*;
use crate::utils::{FormatTypeMemberSeparator, should_hug_type, single_member_wrapper_top};

use biome_formatter::{Buffer, format_args, write};
use biome_js_syntax::TsUnionTypeFields;
use biome_js_syntax::parentheses::NeedsParentheses;
use biome_js_syntax::{
    JsSyntaxKind, JsSyntaxNode, JsSyntaxToken, TsConditionalType, TsTupleTypeElementList,
    TsUnionType, TsUnionTypeVariantList,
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

        let printed = FormatUnionMembers {
            node,
            leading_separator: leading_separator_token.as_ref(),
            types: &types,
        };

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
            let trailing_comments = Self::prints_own_trailing_comments(node, f)
                .then(|| format_trailing_comments(node.syntax()));
            write!(
                f,
                [group(&indent(&format_args![
                    soft_line_break(),
                    printed, trailing_comments
                ]))]
            )
        } else {
            write!(f, [printed])
        }
    }

    fn fmt_leading_comments(&self, node: &TsUnionType, f: &mut JsFormatter) -> FormatResult<()> {
        if Self::prints_own_leading_comments(node, f) {
            Ok(())
        } else {
            format_leading_comments(node.syntax()).fmt(f)
        }
    }

    fn fmt_trailing_comments(&self, node: &TsUnionType, f: &mut JsFormatter) -> FormatResult<()> {
        if Self::prints_own_trailing_comments(node, f) {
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
    /// precedes it, rather than before it. The union then prints them in its fields, also when
    /// it is the member of a single-member union.
    pub(crate) fn prints_own_leading_comments(node: &TsUnionType, f: &JsFormatter) -> bool {
        let top = single_member_wrapper_top(node.syntax());
        let is_member = matches!(
            top.parent().kind(),
            Some(
                JsSyntaxKind::TS_UNION_TYPE_VARIANT_LIST
                    | JsSyntaxKind::TS_INTERSECTION_TYPE_ELEMENT_LIST
            )
        ) || top
            .parent()
            .and_then(TsTupleTypeElementList::cast)
            .is_some_and(|tuple| tuple.len() > 1);
        // Comments before the parentheses stay outside of them.
        !is_member && !node.needs_parentheses() && !should_hug_type(&node.clone().into(), f)
    }

    /// Returns `true` if the union prints its trailing comments inside the indented group that
    /// starts with the line break before it.
    pub(crate) fn prints_own_trailing_comments(node: &TsUnionType, f: &JsFormatter) -> bool {
        Self::prints_own_leading_comments(node, f)
            && should_indent(&single_member_wrapper_top(node.syntax()))
    }
}

/// Prints the members of a union, after the union's own leading comments. The members break onto
/// `| `-prefixed lines only when they don't fit on one line, which can be the line after the one
/// that the union starts on.
struct FormatUnionMembers<'a> {
    node: &'a TsUnionType,
    leading_separator: Option<&'a JsSyntaxToken>,
    types: &'a TsUnionTypeVariantList,
}

impl Format<JsFormatContext> for FormatUnionMembers<'_> {
    fn fmt(&self, f: &mut JsFormatter) -> FormatResult<()> {
        if FormatTsUnionType::prints_own_leading_comments(self.node, f) {
            write!(f, [format_leading_comments(self.node.syntax())])?;
        }
        write!(
            f,
            [group(&format_args![
                FormatUnionLeadingSeparator {
                    leading_separator: self.leading_separator,
                },
                self.types.format()
            ])]
        )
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
