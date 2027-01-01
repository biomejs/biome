use crate::comments::{has_classic_suppression, is_type_comment};
use biome_diagnostics_categories::category;
use biome_formatter::{TransformSourceMap, TransformSourceMapBuilder};
use biome_js_syntax::{
    AnyJsAssignment, AnyJsExpression, AnyJsOptionalChainExpression, AnyTsType,
    JsComputedMemberAssignment, JsLanguage, JsLogicalExpression, JsNewExpression,
    JsStaticMemberAssignment, JsSyntaxKind, JsSyntaxNode, JsSyntaxToken, JsSyntaxTrivia,
    JsTemplateExpression, misc_ext::AnyJsParenthesized,
};
use biome_rowan::{
    AstNode, RewriteSignal, SyntaxKind, TextSize, chain_trivia_pieces, declare_node_union,
};
use std::collections::BTreeSet;
use std::iter;

/// Removes parentheses and re-balances logical expressions in the tree rooted at `root`.
///
/// Returns the rewritten tree with a source map from its positions to the positions in `root`, or
/// `None` when the rewrite changes nothing. The formatter then formats `root` without a source
/// map.
pub(super) fn transform(root: &JsSyntaxNode) -> Option<(JsSyntaxNode, TransformSourceMap)> {
    let mut rewriter = JsFormatSyntaxRewriter::new(root);
    let transformed = rewriter.transform(root)?;
    Some((transformed, rewriter.finish()))
}

declare_node_union! {
    /// The nodes that [JsFormatSyntaxRewriter] rewrites. The rewriter keeps nodes of other kinds
    /// and continues with their descendants.
    AnyJsRewrittenNode = AnyJsParenthesized | JsLogicalExpression
}

struct JsFormatSyntaxRewriter {
    source_map: TransformSourceMapBuilder,

    /// Stores a map of the positions at which a `(` paren has been removed.
    /// This is necessary for correctly computing the source offsets for nested parenthesized expressions with whitespace:
    ///
    /// ```javascript
    /// function f() {
    ///     return (
    ///         (
    ///             // prettier-ignore
    ///             /* $FlowFixMe(>=0.53.0) */
    ///             <JSX />
    ///         )
    ///     );
    /// }
    /// ```
    /// The rewriter first removes any leading whitespace from the `JsxTagExpression`'s leading trivia.
    /// However, it then removes the leading/trailing whitespace of the inner `(` as well when handling the outer
    /// parenthesized expressions but the ranges of the `(` trailing trivia pieces no longer match the source ranges because
    /// they are now off by 1 because of the removed `(`.
    l_paren_source_position: BTreeSet<TextSize>,
}

impl JsFormatSyntaxRewriter {
    pub fn new(root: &JsSyntaxNode) -> Self {
        Self {
            source_map: TransformSourceMapBuilder::new(root),
            l_paren_source_position: BTreeSet::new(),
        }
    }

    /// Rewrites the subtree rooted at `node`. Returns the rewritten subtree as a new tree without
    /// a parent, or `None` when the rewrite changes nothing.
    pub fn transform(&mut self, node: &JsSyntaxNode) -> Option<JsSyntaxNode> {
        node.rewrite_of_kinds(AnyJsRewrittenNode::KIND_SET, |node| self.rewrite_node(node))
    }

    /// Rewrites `operand`, a descendant of the node being rewritten. Returns `operand` itself when
    /// the rewrite changes nothing.
    fn transform_operand(&mut self, operand: JsSyntaxNode) -> JsSyntaxNode {
        self.transform(&operand).unwrap_or(operand)
    }

    fn rewrite_node(&mut self, node: JsSyntaxNode) -> RewriteSignal<JsLanguage> {
        match AnyJsRewrittenNode::cast(node) {
            Some(AnyJsRewrittenNode::AnyJsParenthesized(parenthesized)) => {
                self.visit_parenthesized(parenthesized)
            }
            Some(AnyJsRewrittenNode::JsLogicalExpression(logical)) => {
                self.visit_logical_expression(logical)
            }
            // `rewrite_of_kinds` offers only the kinds of `AnyJsRewrittenNode`.
            None => RewriteSignal::Descend,
        }
    }
}

impl JsFormatSyntaxRewriter {
    /// Replaces parenthesized expression that:
    /// * have no syntax error: has no missing required child or no skipped token trivia attached to the left or right paren
    /// * inner expression isn't an bogus node
    /// * no closure or type cast comment
    ///
    /// with the inner expression.
    ///
    /// ## Trivia Overview
    ///
    /// We have to spend extra attention on the handling of the trivia attached to the left and right parentheses:
    ///
    /// ```javascript
    /// statement;
    /// /* leading l-paren */ ( /* trailing l-paren */
    ///   /* leading a */ a + b /* trailing b */
    ///   /* leading r-paren */ ) /* trailing r-paren */
    /// ```
    ///
    /// The implementation pre-appends the left parenthesis's trivia to the leading trivia of the expression's first token,
    /// and appends the right parenthesis's trivia to the trailing trivia of the expression's last token. So the trivia (ignoring whitespace)
    /// after the transform for the above example is:
    ///
    /// * `a`: `/* leading l-paren */ /* trailing l-paren */ /* leading a */`
    /// * `b`: `/* trailing b */ /* leading r-paren */ /* trailing r-paren */`
    ///
    /// The fact that the implementation appends the right parenthesis's leading trivia to the last token's trailing
    /// trivia is slightly inconsistent with our [biome_rowan::SyntaxToken::trailing_trivia] definition as it can now happen that the
    /// trailing trivia contains line breaks. In practice, this isn't a problem for the formatter.
    ///
    /// ## Leading Whitespace Trivia
    ///
    /// The formatter counts the new lines in a node's leading trivia to determine if it should e.g. insert an
    /// empty new line between two statements. This is why it is necessary to remove any whitespace
    /// between the left parentheses and the token to avoid the insertion of additional new lines if there was a line break
    /// after the left parentheses or
    ///
    /// ```javascript
    /// a
    /// (
    ///   Long &&
    ///   Longer &&
    /// )
    /// ```
    ///
    /// would become
    ///
    /// ```javascript
    /// a
    ///
    /// (
    ///   Long &&
    ///   Longer &&
    /// )
    /// ```
    ///
    /// because the `Long` has two leading new lines after removing parentheses, the one after `a` and the one after the opening `(`.
    ///
    /// However, it is important to leave at least one leading new line in front of the token's leading trivia if there's a comment in the leading trivia
    /// because we want that leading comments that are preceded by a line break to be formatted on their own line.
    ///
    /// ```javascript
    /// (
    ///   // comment
    ///   a
    /// )
    /// ```
    ///
    /// Keep the line break before the `// comment` or the formatter will format the comment on the same line as the `(` token
    ///
    /// ```javascript
    /// ( // comment
    /// a
    /// )
    /// ```
    ///
    /// Which may turn `//comment` into a trailing comment that then gets formatted differently on the next formatting pass, resulting in instability issues.
    fn visit_parenthesized(
        &mut self,
        parenthesized: AnyJsParenthesized,
    ) -> RewriteSignal<JsLanguage> {
        let (l_paren, inner, r_paren) = match (
            parenthesized.l_paren_token(),
            parenthesized.inner(),
            parenthesized.r_paren_token(),
        ) {
            (Ok(l_paren), Ok(inner), Ok(r_paren)) => {
                let prev_token = l_paren.prev_token();
                // Keep parentheses around unknown expressions. Biome can't know the precedence.
                if inner.kind().is_bogus()
                    // Don't remove parentheses if the expression in js template element
                    || inner.grand_parent().is_some_and(|parent|
                        parent.grand_parent().is_some_and(|node|
                            node.kind() == JsSyntaxKind::JS_TEMPLATE_ELEMENT
                        )
                    )
                    // Don't remove parentheses if the expression is a decorator
                    || inner.grand_parent().is_some_and(|node| node.kind() == JsSyntaxKind::JS_DECORATOR && decorator_expression_needs_parens(&inner))
                    // Don't remove parentheses if they have skipped trivia. We don't know for certain what the intended syntax is.
                    // Nor if there's a leading type cast comment
                    || has_type_cast_comment_or_skipped(&l_paren.leading_trivia())
                    || prev_token.is_some_and(|prev_token| has_type_cast_comment_or_skipped(&prev_token.trailing_trivia()))
                    || r_paren.leading_trivia().has_skipped()
                    || is_suppression_after_l_paren(&l_paren, &inner)
                    || optional_chain_needs_parens(&parenthesized, &inner)
                {
                    return RewriteSignal::Descend;
                } else {
                    (l_paren, inner, r_paren)
                }
            }
            _ => {
                // At least one missing child, handle as a regular node
                return RewriteSignal::Descend;
            }
        };

        let inner_trimmed_range = inner.text_trimmed_range();
        // Store away the inner offset because the new returned inner might be a detached node
        let original_inner_offset = inner.text_range_with_trivia().start();
        let inner = self.transform_operand(inner);
        let inner_offset = original_inner_offset - inner.text_range_with_trivia().start();

        match inner.first_token() {
            // This can only happen if we have `()` which is highly unlikely to ever be the case.
            // Return the parenthesized expression as is. This will be formatted as verbatim
            None => {
                let updated = match parenthesized {
                    AnyJsParenthesized::JsParenthesizedExpression(expression) => {
                        // SAFETY: Safe because the rewriter never rewrites an expression to a non expression.
                        expression
                            .with_expression(AnyJsExpression::unwrap_cast(inner))
                            .into_syntax()
                    }
                    AnyJsParenthesized::JsParenthesizedAssignment(assignment) => {
                        // SAFETY: Safe because the rewriter never rewrites an assignment to a non assignment.
                        assignment
                            .with_assignment(AnyJsAssignment::unwrap_cast(inner))
                            .into_syntax()
                    }
                    AnyJsParenthesized::TsParenthesizedType(ty) => {
                        ty.with_ty(AnyTsType::unwrap_cast(inner)).into_syntax()
                    }
                };

                RewriteSignal::Replace(updated)
            }

            Some(first_token) => {
                self.source_map.extend_trimmed_node_range(
                    inner_trimmed_range,
                    parenthesized.syntax().text_trimmed_range(),
                );

                let l_paren_trimmed_range = l_paren.text_trimmed_range();
                self.source_map.add_deleted_range(l_paren_trimmed_range);
                self.l_paren_source_position
                    .insert(l_paren_trimmed_range.start());

                let mut l_paren_trailing = l_paren.trailing_trivia().pieces().peekable();

                // Skip over leading whitespace
                while let Some(piece) = l_paren_trailing.peek() {
                    if piece.is_whitespace() {
                        self.source_map.add_deleted_range(piece.text_range());
                        l_paren_trailing.next();
                    } else {
                        break;
                    }
                }

                let l_paren_trailing_non_whitespace_trivia = l_paren_trailing
                    .peek()
                    .is_some_and(|piece| piece.is_skipped() || piece.is_comments());

                let l_paren_trivia =
                    chain_trivia_pieces(l_paren.leading_trivia().pieces(), l_paren_trailing);

                let mut leading_trivia = first_token.leading_trivia().pieces().peekable();
                let mut first_new_line = None;

                let mut inner_offset = inner_offset;

                // if !is_parent_parenthesized {
                // The leading whitespace before the opening parens replaces the whitespace before the node.
                while let Some(trivia) = leading_trivia.peek() {
                    if self
                        .l_paren_source_position
                        .contains(&(trivia.text_range().start() + inner_offset))
                    {
                        inner_offset += TextSize::from(1);
                    }

                    if trivia.is_newline() && first_new_line.is_none() {
                        first_new_line = Some((
                            trivia.text_range() + inner_offset,
                            leading_trivia.next().unwrap(),
                        ));
                    } else if trivia.is_whitespace() || trivia.is_newline() {
                        self.source_map
                            .add_deleted_range(trivia.text_range() + inner_offset);
                        leading_trivia.next();
                    } else {
                        break;
                    }
                }

                // Remove all leading new lines directly in front of the token but keep the leading new-line if it precedes a skipped token trivia or a comment.
                if !l_paren_trailing_non_whitespace_trivia
                    && leading_trivia.peek().is_none()
                    && first_new_line.is_some()
                {
                    let (inner_offset, _) = first_new_line.take().unwrap();

                    self.source_map.add_deleted_range(inner_offset);
                }
                // }

                let leading_trivia = chain_trivia_pieces(
                    first_new_line.map(|(_, trivia)| trivia).into_iter(),
                    leading_trivia,
                );

                let new_leading = chain_trivia_pieces(l_paren_trivia, leading_trivia);
                let new_first = first_token.with_leading_trivia_pieces(new_leading);

                // SAFETY: Calling `unwrap` is safe because we know that `inner_first` is part of the `inner` subtree.
                let updated = inner
                    .replace_child(first_token.into(), new_first.into())
                    .unwrap();

                let r_paren_trivia = chain_trivia_pieces(
                    r_paren.leading_trivia().pieces(),
                    r_paren.trailing_trivia().pieces(),
                );

                // SAFETY: Calling `unwrap` is safe because `last_token` only returns `None` if a node's subtree
                // doesn't contain ANY token, but we know that the subtree contains at least the first token.
                let last_token = updated.last_token().unwrap();

                let new_last = last_token.append_trivia_pieces(r_paren_trivia);

                self.source_map
                    .add_deleted_r_paren(r_paren.text_trimmed_range());

                // SAFETY: Calling `unwrap` is safe because we know that `last_token` is part of the `updated` subtree.
                RewriteSignal::Replace(
                    updated
                        .replace_child(last_token.into(), new_last.into())
                        .unwrap(),
                )
            }
        }
    }

    /// Re-balances right-recursive logical expressions with the same operator to be left recursive (relies on the parentheses removal)
    ///
    /// ```javascript
    /// a && (b && c)
    /// ```
    ///
    /// has the tree (parentheses omitted)
    ///
    /// ```text
    ///   &&
    /// a    &&
    ///    b    c
    /// ```
    ///
    /// This transform re-balances the tree so that it becomes left-recursive
    ///
    /// ```text
    ///     &&
    ///  &&    c
    /// a  b
    /// ```
    ///
    /// This is required so that the binary like expression formatting only has to resolve left recursive expressions.
    fn visit_logical_expression(
        &mut self,
        logical: JsLogicalExpression,
    ) -> RewriteSignal<JsLanguage> {
        match (logical.left(), logical.operator_token(), logical.right()) {
            (Ok(left), Ok(operator), Ok(right)) => {
                let left_key = left.syntax().key();
                let right_key = right.syntax().key();

                // SAFETY: Safe because the rewriter never rewrites an expression to a non expression.
                let left = AnyJsExpression::unwrap_cast(self.transform_operand(left.into_syntax()));
                // SAFETY: Safe because the rewriter never rewrites an expression to a non expression.
                let right =
                    AnyJsExpression::unwrap_cast(self.transform_operand(right.into_syntax()));

                // Rebuilding a node with unchanged children gives it a new identity, so
                // `rewrite_of_kinds` would copy every ancestor up to the root. Comparing the
                // operands is enough because the rewriter never changes the operator token.
                let unchanged =
                    left.syntax().key() == left_key && right.syntax().key() == right_key;

                let updated = match right {
                    AnyJsExpression::JsLogicalExpression(right_logical) => {
                        match (
                            right_logical.left(),
                            right_logical.operator_token(),
                            right_logical.right(),
                        ) {
                            (Ok(right_left), Ok(right_operator), Ok(right_right))
                                if right_operator.kind() == operator.kind() =>
                            {
                                logical
                                    .with_left(
                                        make_left_recursive_logical_expression(
                                            left, operator, right_left,
                                        )
                                        .into(),
                                    )
                                    .with_operator_token_token(right_operator)
                                    .with_right(right_right)
                            }

                            // Don't re-balance a right operand with a different operator or with
                            // syntax errors
                            _ if unchanged => logical,
                            _ => logical
                                .with_left(left)
                                .with_operator_token_token(operator)
                                .with_right(right_logical.into()),
                        }
                    }

                    _ if unchanged => logical,
                    right => logical
                        .with_left(left)
                        .with_operator_token_token(operator)
                        .with_right(right),
                };

                RewriteSignal::Replace(updated.into_syntax())
            }
            _ => RewriteSignal::Descend,
        }
    }

    pub(crate) fn finish(self) -> TransformSourceMap {
        self.source_map.finish()
    }
}

/// Creates the logical expression `left operator right`, keeping it left-recursive when `right` is
/// itself a logical expression with the same operator.
///
/// This happens when re-balancing a right operand with more than two operands: for
/// `a && (b && c && d)`, `right` is `b && c`, which must become `(a && b) && c` rather than
/// `a && (b && c)`.
fn make_left_recursive_logical_expression(
    left: AnyJsExpression,
    operator: JsSyntaxToken,
    right: AnyJsExpression,
) -> JsLogicalExpression {
    // The operators and right operands along the left spine of `right`, from the outermost to the
    // innermost expression.
    let mut tail = Vec::new();
    let mut innermost = right;

    while let AnyJsExpression::JsLogicalExpression(logical) = &innermost
        && let (Ok(logical_left), Ok(logical_operator), Ok(logical_right)) =
            (logical.left(), logical.operator_token(), logical.right())
        && logical_operator.kind() == operator.kind()
    {
        tail.push((logical_operator, logical_right));
        innermost = logical_left;
    }

    let mut result = biome_js_factory::make::js_logical_expression(left, operator, innermost);
    for (operator, right) in tail.into_iter().rev() {
        result = biome_js_factory::make::js_logical_expression(result.into(), operator, right);
    }

    result
}

// TODO: This should be handled with a `NeedsParentheses` impl.
fn decorator_expression_needs_parens(inner: &JsSyntaxNode) -> bool {
    match AnyJsExpression::cast_ref(inner) {
        Some(AnyJsExpression::JsCallExpression(call)) => call.callee().map_or(true, |callee| {
            call.is_optional() || decorator_expression_needs_parens(callee.syntax())
        }),
        Some(AnyJsExpression::JsStaticMemberExpression(static_expr)) => {
            static_expr.is_optional()
                || static_expr.object().map_or(true, |object| {
                    object.syntax().kind() != JsSyntaxKind::JS_IDENTIFIER_EXPRESSION
                })
        }
        Some(AnyJsExpression::JsIdentifierExpression(_)) => false,
        _ => true,
    }
}

/// Returns `true` if `inner` is an optional chain and removing the parentheses around it would
/// join it to the expression that continues it. Neither a non-null assertion nor type arguments
/// end an optional chain, so this looks through `!` on both sides of the parentheses, and through
/// type arguments and other parentheses (which may be removed too) after them.
///
/// The joined chain either short-circuits more than the original, or doesn't parse:
///
/// ```js
/// (a?.b).c;         // `a?.b.c` returns `undefined` instead of throwing when `a` is nullish
/// (a?.b)!.c;        // same for `a?.b!.c`, and for `a?.b!()`
/// ((a?.b)).c;       // same once both parentheses are removed
/// new (a?.b)!();    // `new a?.b!()` doesn't parse
/// new (a?.b)!<T>(); // `new a?.b!<T>()` doesn't parse
/// (a?.b)`t`;        // `a?.b`t`` doesn't parse
/// (a?.b).c = 1;     // `a?.b.c = 1` doesn't parse
/// ```
fn optional_chain_needs_parens(parenthesized: &AnyJsParenthesized, inner: &JsSyntaxNode) -> bool {
    if !AnyJsExpression::cast_ref(inner).is_some_and(is_optional_chain_through_non_null) {
        return false;
    }

    let mut chain_element = parenthesized.syntax().clone();
    for ancestor in parenthesized.syntax().ancestors().skip(1) {
        if !matches!(
            ancestor.kind(),
            JsSyntaxKind::TS_NON_NULL_ASSERTION_EXPRESSION
                | JsSyntaxKind::TS_INSTANTIATION_EXPRESSION
                | JsSyntaxKind::JS_PARENTHESIZED_EXPRESSION
        ) {
            return continues_optional_chain(&ancestor, &chain_element);
        }
        chain_element = ancestor;
    }
    false
}

/// Returns `true` if `parent` continues an optional chain from its child `chain_element`: as the
/// object of a member or call expression without its own `?.`, a `new` callee, a template tag, or
/// the object of a member assignment.
fn continues_optional_chain(parent: &JsSyntaxNode, chain_element: &JsSyntaxNode) -> bool {
    let object = if let Some(chain) = AnyJsOptionalChainExpression::cast_ref(parent) {
        if chain.optional_chain_token().is_some() {
            return false;
        }
        chain.object().ok()
    } else if let Some(new_expression) = JsNewExpression::cast_ref(parent) {
        new_expression.callee().ok()
    } else if let Some(template) = JsTemplateExpression::cast_ref(parent) {
        template.tag()
    } else if let Some(assignment) = JsStaticMemberAssignment::cast_ref(parent) {
        assignment.object().ok()
    } else if let Some(assignment) = JsComputedMemberAssignment::cast_ref(parent) {
        assignment.object().ok()
    } else {
        None
    };
    object.is_some_and(|object| object.syntax() == chain_element)
}

/// Returns `true` if `expression` is an optional chain, including one that a non-null assertion
/// wraps or interrupts, such as `a?.b!` or `a?.b!.c`.
fn is_optional_chain_through_non_null(expression: AnyJsExpression) -> bool {
    iter::successors(Some(expression), |expression| match expression {
        AnyJsExpression::TsNonNullAssertionExpression(non_null) => non_null.expression().ok(),
        expression => AnyJsOptionalChainExpression::cast_ref(expression.syntax())?
            .object()
            .ok(),
    })
    .filter_map(|expression| AnyJsOptionalChainExpression::cast(expression.into_syntax()))
    .any(|chain| chain.is_optional())
}

fn has_type_cast_comment_or_skipped(trivia: &JsSyntaxTrivia) -> bool {
    trivia.pieces().any(|piece| {
        if let Some(comment) = piece.as_comments() {
            is_type_comment(&comment)
        } else {
            piece.is_skipped()
        }
    })
}

/// Returns `true` if a non-format suppression comment follows `l_paren`, either in its trailing
/// trivia or before the first token of `inner`.
///
/// The rewriter keeps such parentheses. Removing them would attach the comment to the enclosing
/// node, which moves it in front of the `(` and away from the node that it suppresses.
fn is_suppression_after_l_paren(l_paren: &JsSyntaxToken, inner: &JsSyntaxNode) -> bool {
    has_suppression_comment(&l_paren.trailing_trivia())
        || inner
            .first_token()
            .is_some_and(|token| has_suppression_comment(&token.leading_trivia()))
}

/// Returns `true` if `trivia` contains a `biome-ignore` comment with a category other than
/// `format`, such as a lint rule.
///
/// Format suppressions are excluded because the formatter resolves them after placing comments,
/// so it applies them to the same node that their placement implies.
fn has_suppression_comment(trivia: &JsSyntaxTrivia) -> bool {
    trivia
        .pieces()
        .filter_map(|piece| piece.as_comments())
        .any(|comment| {
            has_classic_suppression(comment.text(), |category| category != category!("format"))
        })
}

#[cfg(test)]
mod tests {
    use super::JsFormatSyntaxRewriter;
    use crate::JsFormatLanguage;
    use crate::{JsFormatOptions, TextRange};
    use biome_formatter::rowan::SourceMarker;
    use biome_formatter::{SourceMapGeneration, TransformSourceMap};
    use biome_js_parser::{JsParserOptions, parse, parse_module};
    use biome_js_syntax::{
        JsArrayExpression, JsBinaryExpression, JsExpressionStatement, JsIdentifierExpression,
        JsLogicalExpression, JsParenthesizedExpression, JsSequenceExpression,
        JsStringLiteralExpression, JsSyntaxNode, JsUnaryExpression, JsxTagExpression,
    };
    use biome_languages::JsFileSource;
    use biome_rowan::{AstNode, TextSize};

    #[test]
    fn rebalances_logical_expressions() {
        let root = parse_module("a && (b && c)", JsParserOptions::default()).syntax();

        let transformed = JsFormatSyntaxRewriter::new(&root).transform(&root).unwrap();

        // Changed the root tree
        assert_ne!(&transformed, &root);

        // Removes parentheses
        assert_eq!(&transformed.text_with_trivia().to_string(), "a && b && c");

        let mut logical_expressions: Vec<_> = transformed
            .descendants()
            .filter_map(JsLogicalExpression::cast)
            .collect();

        assert_eq!(logical_expressions.len(), 2);

        let left = logical_expressions.pop().unwrap();
        let top = logical_expressions.pop().unwrap();

        assert_eq!(top.left().unwrap().syntax(), left.syntax());
        assert_eq!(&top.right().unwrap().to_trimmed_string(), "c");

        assert_eq!(left.left().unwrap().to_trimmed_string(), "a");
        assert_eq!(left.right().unwrap().to_trimmed_string(), "b");
    }

    #[test]
    fn only_rebalances_logical_expressions_with_same_operator() {
        let root = parse_module("a && (b || c)", JsParserOptions::default()).syntax();
        let transformed = JsFormatSyntaxRewriter::new(&root).transform(&root).unwrap();

        // Removes parentheses
        assert_eq!(&transformed.text_with_trivia().to_string(), "a && b || c");

        let logical_expressions: Vec<_> = transformed
            .descendants()
            .filter_map(JsLogicalExpression::cast)
            .collect();

        assert_eq!(logical_expressions.len(), 2);

        let top = logical_expressions.first().unwrap();
        let right = logical_expressions.last().unwrap();

        assert_eq!(top.left().unwrap().to_trimmed_string(), "a");
        assert_eq!(top.right().unwrap().syntax(), right.syntax());
        assert_eq!(right.left().unwrap().to_trimmed_string(), "b");
        assert_eq!(right.right().unwrap().to_trimmed_string(), "c");
    }

    #[test]
    fn keeps_unchanged_logical_expression_that_is_not_rebalanced() {
        // Neither input re-balances the right operand of `||`. `b && c` has a different operator,
        // and `b &&` has no right operand.
        for input in ["a || b && c", "a || b &&"] {
            let root = parse_module(input, JsParserOptions::default()).syntax();

            let transformed = JsFormatSyntaxRewriter::new(&root).transform(&root);

            assert_eq!(transformed, None, "{input}");
        }
    }

    #[test]
    fn rewrites_logical_expression_with_different_operator_when_an_operand_changes() {
        for (input, expected) in [
            ("(a) || b && c", "a || b && c"),
            ("a || (b) && c", "a || b && c"),
        ] {
            let root = parse_module(input, JsParserOptions::default()).syntax();

            let transformed = JsFormatSyntaxRewriter::new(&root).transform(&root).unwrap();

            assert_ne!(&transformed, &root, "{input}");
            assert_eq!(
                &transformed.text_with_trivia().to_string(),
                expected,
                "{input}"
            );
        }
    }

    #[test]
    fn single_parentheses() {
        let (transformed, source_map) = source_map_test("(a)");

        assert_eq!(&transformed.text_with_trivia(), "a");

        let identifier = transformed
            .descendants()
            .find_map(JsIdentifierExpression::cast)
            .unwrap();

        assert_eq!(source_map.trimmed_source_text(identifier.syntax()), "(a)");
    }

    #[test]
    fn nested_parentheses() {
        let (transformed, source_map) = source_map_test("((a))");

        assert_eq!(&transformed.text_with_trivia(), "a");

        let identifier = transformed
            .descendants()
            .find_map(JsIdentifierExpression::cast)
            .unwrap();

        assert_eq!(source_map.trimmed_source_text(identifier.syntax()), "((a))");
    }

    #[test]
    fn test_logical_expression_source_map() {
        let (transformed, source_map) = source_map_test("(a && (b && c))");

        let logical_expressions: Vec<_> = transformed
            .descendants()
            .filter_map(JsLogicalExpression::cast)
            .collect();

        assert_eq!(2, logical_expressions.len());

        assert_eq!(
            source_map.trimmed_source_text(logical_expressions[0].syntax()),
            "(a && (b && c))"
        );

        assert_eq!(
            source_map.trimmed_source_text(logical_expressions[1].syntax()),
            "a && (b"
        );
    }

    #[test]
    fn adjacent_nodes() {
        let (transformed, source_map) = source_map_test("(a + b)");

        assert_eq!(&transformed.text_with_trivia(), "a + b");

        let identifiers: Vec<_> = transformed
            .descendants()
            .filter_map(JsIdentifierExpression::cast)
            .collect();

        assert_eq!(2, identifiers.len());
        // Parentheses should be associated with the binary expression
        assert_eq!(source_map.trimmed_source_text(identifiers[0].syntax()), "a");
        assert_eq!(source_map.trimmed_source_text(identifiers[1].syntax()), "b");

        let binary = transformed
            .descendants()
            .find_map(JsBinaryExpression::cast)
            .unwrap();
        assert_eq!(source_map.trimmed_source_text(binary.syntax()), "(a + b)")
    }

    #[test]
    fn intersecting_ranges() {
        let (transformed, source_map) = source_map_test("(interface, \"foo\");");

        assert_eq!(&transformed.text_with_trivia(), "interface, \"foo\";");

        let string_literal = transformed
            .descendants()
            .find_map(JsStringLiteralExpression::cast)
            .unwrap();

        assert_eq!(
            source_map.trimmed_source_text(string_literal.syntax()),
            "\"foo\""
        );

        let sequence = transformed
            .descendants()
            .find_map(JsSequenceExpression::cast)
            .unwrap();
        assert_eq!(
            source_map.trimmed_source_text(sequence.syntax()),
            "(interface, \"foo\")"
        );
    }

    #[test]
    fn deep() {
        let src = r#"[
    (2*n)/(r-l), 0,            (r+l)/(r-l),  0,
    0,           (2*n)/(t-b),  (t+b)/(t-b),  0,
    0,           0,           -(f+n)/(f-n), -(2*f*n)/(f-n),
    0,           0,           -1,            0,
];"#;

        let (transformed, source_map) = source_map_test(src);

        let array = transformed
            .descendants()
            .find_map(JsArrayExpression::cast)
            .unwrap();

        assert_eq!(
            source_map.trimmed_source_text(array.syntax()),
            r#"[
    (2*n)/(r-l), 0,            (r+l)/(r-l),  0,
    0,           (2*n)/(t-b),  (t+b)/(t-b),  0,
    0,           0,           -(f+n)/(f-n), -(2*f*n)/(f-n),
    0,           0,           -1,            0,
]"#
        );
    }

    #[test]
    fn enclosing_node() {
        let (transformed, source_map) = source_map_test("(a + b);");

        assert_eq!(&transformed.text_with_trivia(), "a + b;");

        let expression_statement = transformed
            .descendants()
            .find_map(JsExpressionStatement::cast)
            .unwrap();

        assert_eq!(
            source_map.trimmed_source_text(expression_statement.syntax()),
            "(a + b);"
        );
    }

    #[test]
    fn trailing_whitespace() {
        let (transformed, source_map) = source_map_test("(a + b   );");

        assert_eq!(&transformed.text_with_trivia(), "a + b   ;");

        let binary = transformed
            .descendants()
            .find_map(JsBinaryExpression::cast)
            .unwrap();

        assert_eq!(
            source_map.trimmed_source_text(binary.syntax()),
            "(a + b   )"
        );
    }

    #[test]
    fn first_token_leading_whitespace() {
        let (transformed, _) = source_map_test("a;\n(\n a + b);");

        // Trims the leading whitespace in front of the expression's first token.
        assert_eq!(&transformed.text_with_trivia(), "a;\na + b;");
    }

    #[test]
    fn first_token_leading_whitespace_before_comment() {
        let (transformed, _) = source_map_test("a;(\n\n/* comment */\n a + b);");

        // Keeps at least one new line before a leading comment.
        assert_eq!(
            &transformed.text_with_trivia(),
            "a;\n/* comment */\n a + b;"
        );
    }

    #[test]
    fn comments() {
        let (transformed, source_map) =
            source_map_test("/* outer */ (/* left */ a + b /* right */) /* outer end */;");

        assert_eq!(
            &transformed.text_with_trivia(),
            "/* outer */ /* left */ a + b /* right */ /* outer end */;"
        );

        let binary = transformed
            .descendants()
            .find_map(JsBinaryExpression::cast)
            .unwrap();

        assert_eq!(
            source_map.trimmed_source_text(binary.syntax()),
            "(/* left */ a + b /* right */)"
        );
    }

    #[test]
    fn parentheses() {
        let (transformed, source_map) = source_map_test(
            r#"!(
  /* foo */
  x
);
!(
  x // foo
);
!(
  /* foo */
  x + y
);
!(
  x + y
  /* foo */
);
!(
  x + y // foo
);"#,
        );

        let unary_expressions = transformed
            .descendants()
            .filter_map(JsUnaryExpression::cast)
            .collect::<Vec<_>>();
        assert_eq!(unary_expressions.len(), 5);

        assert_eq!(
            source_map.trimmed_source_text(unary_expressions[0].syntax()),
            r#"!(
  /* foo */
  x
)"#
        );

        assert_eq!(
            source_map.source_range(unary_expressions[1].syntax().text_range_with_trivia()),
            TextRange::new(TextSize::from(21), TextSize::from(36))
        );

        assert_eq!(
            source_map.trimmed_source_text(unary_expressions[1].syntax()),
            r#"!(
  x // foo
)"#
        );

        assert_eq!(
            source_map.trimmed_source_text(unary_expressions[2].syntax()),
            r#"!(
  /* foo */
  x + y
)"#
        );

        assert_eq!(
            source_map.trimmed_source_text(unary_expressions[3].syntax()),
            r#"!(
  x + y
  /* foo */
)"#
        );

        assert_eq!(
            source_map.trimmed_source_text(unary_expressions[4].syntax()),
            r#"!(
  x + y // foo
)"#
        );
    }

    #[test]
    fn nested_parentheses_with_whitespace() {
        let (transformed, source_map) = source_map_test(
            r#"function f() {
	return (
		(
			// prettier-ignore
			/* $FlowFixMe(>=0.53.0) */
			<JSX />
		)
	);
}"#,
        );

        let tag_expression = transformed
            .descendants()
            .find_map(JsxTagExpression::cast)
            .unwrap();

        assert_eq!(
            source_map.trimmed_source_text(tag_expression.syntax()),
            r#"(
		(
			// prettier-ignore
			/* $FlowFixMe(>=0.53.0) */
			<JSX />
		)
	)"#
        );
    }

    #[test]
    fn keeps_parentheses_with_suppression_comment() {
        let source = "(\n  // biome-ignore lint/suspicious/noAssignInExpressions: test\n  await (a ??= b)\n).map(c);";
        let (transformed, source_map) = source_map_test(source);

        // Only the inner parentheses are removed.
        assert_eq!(
            &transformed.text_with_trivia(),
            "(\n  // biome-ignore lint/suspicious/noAssignInExpressions: test\n  await a ??= b\n).map(c);"
        );

        let parenthesized = transformed
            .descendants()
            .find_map(JsParenthesizedExpression::cast)
            .unwrap();
        assert_eq!(
            source_map.trimmed_source_text(parenthesized.syntax()),
            "(\n  // biome-ignore lint/suspicious/noAssignInExpressions: test\n  await (a ??= b)\n)"
        );
    }

    #[test]
    fn keeps_parentheses_with_suppression_comment_after_l_paren() {
        let (transformed, _) =
            source_map_test("( // biome-ignore lint/style/noNonNullAssertion: test\n  a!\n).b;");

        assert!(
            transformed
                .descendants()
                .any(|node| JsParenthesizedExpression::can_cast(node.kind()))
        );
    }

    #[test]
    fn removes_parentheses_with_other_comments() {
        for source in [
            "(\n  // not a suppression comment\n  a\n).b;",
            "(\n  // biome-ignore format: test\n  a\n).b;",
            "(\n  // biome-ignore-start lint/style/noNonNullAssertion: test\n  a\n).b;",
            "(\n  // biome-ignore-all lint/style/noNonNullAssertion: test\n  a\n).b;",
        ] {
            let (transformed, _) = source_map_test(source);

            assert!(
                !transformed
                    .descendants()
                    .any(|node| JsParenthesizedExpression::can_cast(node.kind())),
                "{source}"
            );
        }
    }

    fn source_map_test(input: &str) -> (JsSyntaxNode, TransformSourceMap) {
        let tree = parse(input, JsFileSource::jsx(), JsParserOptions::default()).syntax();

        let mut rewriter = JsFormatSyntaxRewriter::new(&tree);
        let transformed = rewriter.transform(&tree).unwrap_or(tree);
        let source_map = rewriter.finish();

        (transformed, source_map)
    }

    #[test]
    fn mappings() {
        let (transformed, source_map) = source_map_test("(((a * b) * c)) / 3");

        let formatted = biome_formatter::format_node_with_source_map_generation(
            &transformed,
            JsFormatLanguage::new(JsFormatOptions::default()),
            false,
            SourceMapGeneration::Enabled,
        )
        .unwrap();
        let printed = formatted
            .print_with_indent(0, SourceMapGeneration::Enabled)
            .unwrap();

        assert_eq!(printed.as_code(), "(a * b * c) / 3;\n");

        let mapped = source_map.map_printed(printed);
        let markers = mapped.into_sourcemap();

        assert_eq!(
            markers,
            vec![
                // `(`
                SourceMarker {
                    source: TextSize::from(3),
                    dest: TextSize::from(0)
                },
                // `a`
                SourceMarker {
                    source: TextSize::from(3),
                    dest: TextSize::from(1)
                },
                // ` `
                SourceMarker {
                    source: TextSize::from(4),
                    dest: TextSize::from(2)
                },
                // `*`
                SourceMarker {
                    source: TextSize::from(5),
                    dest: TextSize::from(3)
                },
                // ` `
                SourceMarker {
                    source: TextSize::from(6),
                    dest: TextSize::from(4)
                },
                // `b`
                SourceMarker {
                    source: TextSize::from(7),
                    dest: TextSize::from(5)
                },
                // ` `
                SourceMarker {
                    source: TextSize::from(9),
                    dest: TextSize::from(6)
                },
                // `*`
                SourceMarker {
                    source: TextSize::from(10),
                    dest: TextSize::from(7)
                },
                // ` `
                SourceMarker {
                    source: TextSize::from(11),
                    dest: TextSize::from(8)
                },
                // `c`
                SourceMarker {
                    source: TextSize::from(12),
                    dest: TextSize::from(9)
                },
                // `)`
                SourceMarker {
                    source: TextSize::from(15),
                    dest: TextSize::from(10),
                },
                // ` `
                SourceMarker {
                    source: TextSize::from(15),
                    dest: TextSize::from(11),
                },
                // `/`
                SourceMarker {
                    source: TextSize::from(16),
                    dest: TextSize::from(12),
                },
                // ` `
                SourceMarker {
                    source: TextSize::from(17),
                    dest: TextSize::from(13),
                },
                // `3`
                SourceMarker {
                    source: TextSize::from(18),
                    dest: TextSize::from(14),
                },
                // `;`
                SourceMarker {
                    source: TextSize::from(19),
                    dest: TextSize::from(15),
                },
                // `\n`
                SourceMarker {
                    source: TextSize::from(19),
                    dest: TextSize::from(16),
                },
            ]
        );
    }
}
