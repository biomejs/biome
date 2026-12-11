use crate::AsFormat;
use crate::JsCommentStyle;
use crate::comments::FormatJsLeadingComment;
use crate::context::JsFormatContext;
use crate::js::expressions::assignment_expression::assignment_needs_source_parentheses;
use crate::js::expressions::sequence_expression::sequence_needs_source_parentheses;
use crate::js::expressions::unary_expression::FormatJsUnaryExpression;
use crate::js::statements::expression_statement::needs_verbatim_asi_guard;
use crate::utils::AnyJsAssignmentLike;
use biome_formatter::comments::SourceComment;
use biome_formatter::format_element::tag::VerbatimKind;
use biome_formatter::formatter::Formatter;
use biome_formatter::rowan::FormatElement;
use biome_formatter::rowan::prelude::{Tag, hard_line_break, space, text, token};
use biome_formatter::trivia::{
    format_leading_comments_from_slice, format_trailing_comments_from_slice,
};
use biome_formatter::{
    Buffer, CstFormatContext, Format, FormatContext, FormatError, FormatRefWithRule, FormatResult,
    FormatWithRule, LINE_TERMINATORS, TransformSourceMap, normalize_newlines,
};
use biome_js_syntax::parentheses::NeedsParentheses;
use biome_js_syntax::{
    AnyJsAssignment, AnyJsExpression, AnyJsModuleItem, AnyTsType, JsExpressionStatement,
    JsLanguage, JsSyntaxKind, JsSyntaxNode, JsSyntaxToken,
};
use biome_rowan::{AstNode, Direction, SyntaxElement, SyntaxNodeOptionExt};
use biome_text_size::{TextRange, TextSize};

/// "Formats" a node according to its original formatting in the source text. Being able to format
/// a node "as is" is useful if a node contains syntax errors. Formatting a node with syntax errors
/// has the risk that Biome misinterprets the structure of the code and formatting it could
/// "mess up" the developers, yet incomplete, work or accidentally introduce new syntax errors.
///
/// You may be inclined to call `node.text` directly. However, using `text` doesn't track the nodes
/// nor its children source mapping information, resulting in incorrect source maps for this subtree.
///
/// These nodes and tokens get tracked as [VerbatimKind::Verbatim], useful to understand
/// if these nodes still need to have their own implementation.
pub fn format_js_verbatim_node(node: &JsSyntaxNode) -> FormatJsVerbatimNode<'_> {
    FormatJsVerbatimNode {
        node,
        kind: VerbatimKind::Verbatim {
            length: node.text_range_with_trivia().len(),
        },
        format_comments: true,
        parentheses: None,
        leading_semicolon: false,
        attach_same_line_semicolon: true,
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct FormatJsVerbatimNode<'node> {
    node: &'node JsSyntaxNode,
    kind: VerbatimKind,
    format_comments: bool,
    /// Which parentheses to print in place of the node's source parentheses.
    parentheses: Option<SuppressedParentheses>,
    leading_semicolon: bool,
    /// Whether a `;` on the same line as the node's content is printed right after the content.
    attach_same_line_semicolon: bool,
}

impl FormatJsVerbatimNode<'_> {
    /// Prints the parentheses described by `parentheses` instead of the node's source
    /// parentheses. See [SuppressedNodeParentheses] for where the comments print.
    pub fn with_parentheses(mut self, parentheses: SuppressedParentheses) -> Self {
        self.parentheses = Some(parentheses);
        self
    }

    /// Prints a `;` between the node's leading comments and its source text if
    /// `leading_semicolon` is `true`.
    pub fn with_leading_semicolon(mut self, leading_semicolon: bool) -> Self {
        self.leading_semicolon = leading_semicolon;
        self
    }

    /// Keeps the source text between the node's content and a `;` on the same line.
    pub fn keep_same_line_semicolon(mut self) -> Self {
        self.attach_same_line_semicolon = false;
        self
    }
}

impl Format<JsFormatContext> for FormatJsVerbatimNode<'_> {
    fn fmt(&self, f: &mut Formatter<JsFormatContext>) -> FormatResult<()> {
        let preserve_outer_trivia = self.node.parent().is_none();

        for element in self.node.descendants_with_tokens(Direction::Next) {
            match element {
                SyntaxElement::Token(token) => f.state_mut().track_token(&token),
                SyntaxElement::Node(node) => {
                    let comments = f.context().comments();
                    comments.mark_suppression_checked(&node);

                    for comment in comments.leading_dangling_trailing_comments(&node) {
                        comment.mark_formatted();
                    }
                }
            }
        }

        // The trimmed range of a node is its range without any of its leading or trailing trivia.
        // Except for nodes that used to be parenthesized, the range than covers the source from the
        // `(` to the `)` (the trimmed range of the parenthesized expression, not the inner expression)
        let suppressed = self
            .parentheses
            .filter(|_| !preserve_outer_trivia && can_have_parentheses(self.node.kind()))
            .map(|parentheses| {
                SuppressedNodeComments::new(self.node, parentheses, self.format_comments, f)
            });
        let verbatim_source_range = if preserve_outer_trivia {
            source_range(f, self.node.text_range_with_trivia())
        } else if let Some(suppressed) = &suppressed {
            suppressed.parentheses.text_range
        } else {
            f.context().source_map().map_or_else(
                || self.node.text_trimmed_range(),
                |source_map| source_map.trimmed_source_range(self.node),
            )
        };

        let verbatim_text_start = if preserve_outer_trivia {
            self.node.text_range_with_trivia().start()
        } else {
            self.node.text_trimmed_range().start()
        };

        f.write_element(FormatElement::Tag(Tag::StartVerbatim(self.kind)))?;

        // Format all leading comments that are outside of the node's source range.
        if self.format_comments {
            let comments = f.context().comments().clone();
            let leading_comments = comments.leading_comments(self.node);

            // The comments that print in the node's parentheses are in `suppressed.opening`.
            let leading_end = match &suppressed {
                Some(suppressed)
                    if suppressed.parentheses.opening_comments != OpeningComments::Before =>
                {
                    suppressed.parentheses.outer_range.start()
                }
                _ => verbatim_source_range.start(),
            };
            let outside_trimmed_range = leading_comments.partition_point(|comment| {
                source_range(f, comment.piece().text_range()).end() <= leading_end
            });

            let (outside_trimmed_range, in_trimmed_range) =
                leading_comments.split_at(outside_trimmed_range);

            // A block comment on the line of the `(` that the node prints stays on that line.
            let same_line_comment = suppressed
                .as_ref()
                .filter(|_| leading_end != verbatim_source_range.start())
                .zip(outside_trimmed_range.last())
                .filter(|(suppressed, comment)| {
                    let comment_end = source_range(f, comment.piece().text_range()).end();
                    !comment.kind().is_line()
                        && !f.context().source_map().is_some_and(|source_map| {
                            source_map
                                .source()
                                .text_slice(TextRange::new(
                                    comment_end,
                                    suppressed.parentheses.outer_range.start(),
                                ))
                                .contains_char('\n')
                        })
                })
                .map(|(_, comment)| comment);

            match same_line_comment {
                Some(comment) => {
                    let (others, _) =
                        outside_trimmed_range.split_at(outside_trimmed_range.len() - 1);
                    biome_formatter::write!(
                        f,
                        [
                            format_leading_comments_from_slice(others),
                            FormatRefWithRule::new(comment, FormatJsLeadingComment),
                            space()
                        ]
                    )?;
                    comment.mark_formatted();
                }
                None => biome_formatter::write!(
                    f,
                    [format_leading_comments_from_slice(outside_trimmed_range)]
                )?,
            }

            for comment in in_trimmed_range {
                comment.mark_formatted();
            }
        }

        // Find the first skipped token trivia, if any, and include it in the verbatim range because
        // the comments only format **up to** but not including skipped token trivia.
        let start_source = self
            .node
            .first_leading_trivia()
            .into_iter()
            .flat_map(|trivia| trivia.pieces())
            .filter(|trivia| trivia.is_skipped())
            .map(|trivia| source_range(f, trivia.text_range()).start())
            .take_while(|start| *start < verbatim_source_range.start())
            .next()
            .unwrap_or_else(|| verbatim_source_range.start());

        let detached_semicolon = (self.kind == VerbatimKind::Suppressed)
            .then(|| DetachedSemicolon::new(self.node, self.attach_same_line_semicolon, f))
            .flatten();

        // The source text ends before the gap in front of a detached `;`.
        let text_end = match &detached_semicolon {
            Some(semicolon) => semicolon.text_end,
            None => verbatim_source_range.end(),
        };
        let original_range = TextRange::new(start_source, text_end);
        let original_source = match f.context().source_map() {
            Some(source_map) => source_map.source().text_slice(original_range).to_string(),
            // Without a source map, the tree is the source. Read the same range as the source map
            // branch from the tree's root, so the text includes the skipped token trivia that
            // `original_range` covers.
            None => {
                let root = self
                    .node
                    .ancestors()
                    .last()
                    .unwrap_or_else(|| self.node.clone());
                root.text_with_trivia()
                    .slice(original_range - root.text_range_with_trivia().start())
                    .to_string()
            }
        };

        let original_source = if detached_semicolon.is_some() {
            original_source.trim_end()
        } else {
            &original_source
        };

        if self.leading_semicolon {
            token(";").fmt(f)?;
        }

        let needs_parentheses = suppressed
            .as_ref()
            .is_some_and(|suppressed| suppressed.parentheses.prints_parentheses);
        let is_block = suppressed.as_ref().is_some_and(|suppressed| {
            suppressed.parentheses.opening_comments == OpeningComments::Block
        });
        let delimiter_space =
            needs_parentheses && !is_block && f.options().delimiter_spacing().value();
        if needs_parentheses {
            token("(").fmt(f)?;
            if delimiter_space {
                space().fmt(f)?;
            }
        }
        if is_block {
            f.write_element(FormatElement::Tag(Tag::StartIndent))?;
            hard_line_break().fmt(f)?;
        }

        if let Some(suppressed) = &suppressed {
            // A line comment on the line of the `(` stays separated from it.
            if needs_parentheses
                && !is_block
                && !delimiter_space
                && suppressed
                    .opening
                    .first()
                    .is_some_and(|comment| comment.kind().is_line())
            {
                space().fmt(f)?;
            }
            format_leading_comments_from_slice(&suppressed.opening).fmt(f)?;
        }

        text(
            &normalize_newlines(original_source, LINE_TERMINATORS),
            Some(verbatim_text_start),
        )
        .fmt(f)?;

        if let Some(suppressed) = &suppressed {
            format_trailing_comments_from_slice(&suppressed.closing).fmt(f)?;
            if is_block {
                f.write_element(FormatElement::Tag(Tag::EndIndent))?;
                hard_line_break().fmt(f)?;
            } else if needs_parentheses && suppressed.has_closing_line_suffix() {
                hard_line_break().fmt(f)?;
            }
        }

        // A statement without semicolons can omit the `;`, because the next statement starts
        // with a `;` where it needs one.
        if let Some(semicolon) = &detached_semicolon
            && !(f.options().semicolons().is_as_needed()
                && AnyJsModuleItem::can_cast(self.node.kind()))
        {
            text(";", Some(semicolon.token.text_trimmed_range().start())).fmt(f)?;
        }

        if needs_parentheses {
            if delimiter_space {
                space().fmt(f)?;
            }
            token(")").fmt(f)?;
        }

        for comment in f.context().comments().dangling_comments(self.node) {
            comment.mark_formatted();
        }

        // Format all trailing comments that are outside of the trimmed range.
        if self.format_comments {
            let comments = f.context().comments().clone();

            let trailing_comments = comments.trailing_comments(self.node);

            // The comments in the node's source parentheses print before its `)`.
            let text_end = suppressed.as_ref().map_or(text_end, |suppressed| {
                suppressed.parentheses.outer_range.end()
            });
            let outside_trimmed_range_start = trailing_comments.partition_point(|comment| {
                source_range(f, comment.piece().text_range()).end() <= text_end
            });

            let (in_trimmed_range, outside_trimmed_range) =
                trailing_comments.split_at(outside_trimmed_range_start);

            for comment in in_trimmed_range {
                comment.mark_formatted();
            }

            biome_formatter::write!(
                f,
                [format_trailing_comments_from_slice(outside_trimmed_range)]
            )?;
        }

        f.write_element(FormatElement::Tag(Tag::EndVerbatim))
    }
}

/// Returns `true` for expressions, assignments and types, the nodes that the syntax rewriter
/// removes parentheses from.
pub(crate) fn can_have_parentheses(kind: JsSyntaxKind) -> bool {
    AnyJsExpression::can_cast(kind) || AnyJsAssignment::can_cast(kind) || AnyTsType::can_cast(kind)
}

/// Which parentheses a suppressed node prints in place of its source parentheses.
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum SuppressedParentheses {
    /// The parentheses that [SuppressedNodeParentheses] decides.
    Source,
    /// Parentheses, because the caller knows that the node needs them.
    Needed,
    /// None, because the parent prints parentheses around the node and its comments.
    Parent,
}

/// Where a suppressed node prints the comments between its source `(` and its content.
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub(crate) enum OpeningComments {
    /// Before the node and the parentheses that it prints.
    Before,
    /// Right after the `(` that the node prints.
    Inside,
    /// Indented on their own lines, with the node, in parentheses that the node prints.
    Block,
}

/// The source parentheses of a suppressed node, which the syntax rewriter removed, and how the
/// node prints them.
///
/// The node prints parentheses if it needs them or if comments follow it before the source `)`.
/// The comments before the node print in these parentheses if the suppression comment there, or
/// else the last comment there, is on the line of the node. Positions that don't break after a
/// leading comment, like default values, keep the comments on their own lines in parentheses.
#[derive(Debug, Clone, Copy)]
pub(crate) struct SuppressedNodeParentheses {
    /// The source range of the node with its parentheses.
    outer_range: TextRange,
    /// The source range of the node without its parentheses.
    text_range: TextRange,
    prints_parentheses: bool,
    opening_comments: OpeningComments,
}

impl SuppressedNodeParentheses {
    /// `prints_own_comments` is `false` if the caller prints the node's comments outside of it,
    /// so that the comments after the node don't keep its parentheses.
    pub(crate) fn new(
        node: &JsSyntaxNode,
        parentheses: SuppressedParentheses,
        prints_own_comments: bool,
        source_map: Option<&TransformSourceMap>,
    ) -> Self {
        let prints_parentheses = match parentheses {
            SuppressedParentheses::Source => needs_parentheses_when_suppressed(node, source_map),
            SuppressedParentheses::Needed => true,
            SuppressedParentheses::Parent => false,
        };
        let Some(source_map) = source_map else {
            return Self {
                outer_range: node.text_trimmed_range(),
                text_range: node.text_trimmed_range(),
                prints_parentheses,
                opening_comments: OpeningComments::Before,
            };
        };
        let outer_range = source_map.trimmed_source_range(node);
        let text_range = source_map.trimmed_source_range_without_parentheses(node);
        let source_start = |range| source_map.source_range(range).start();

        // Whether comments follow the node before the source `)`, and whether one of them starts
        // a line.
        let mut has_closing_comments = false;
        let mut closing_comment_starts_line = false;
        let mut closing_line_break = false;
        for piece in node
            .last_token()
            .into_iter()
            .flat_map(|token| token.trailing_trivia().pieces())
            .filter(|piece| {
                let start = source_start(piece.text_range());
                start >= text_range.end() && start < outer_range.end()
            })
        {
            if piece.is_comments() {
                has_closing_comments = true;
                closing_comment_starts_line |= closing_line_break;
            } else if piece.is_newline() {
                closing_line_break = true;
            }
        }

        // Whether the last suppression comment, or else the last comment, before the node is on
        // the line of the node, and whether any comment there ends its line.
        // `(is a suppression comment, a line break follows it)`
        let mut reference: Option<(bool, bool)> = None;
        let mut comment_ends_line = false;
        for piece in node
            .first_token()
            .into_iter()
            .flat_map(|token| token.leading_trivia().pieces())
            .filter(|piece| {
                let start = source_start(piece.text_range());
                start >= outer_range.start() && start < text_range.start()
            })
        {
            if let Some(comment) = piece.as_comments() {
                let is_suppression = JsCommentStyle::is_suppression(comment.text());
                if is_suppression || !reference.is_some_and(|(suppression, _)| suppression) {
                    reference = Some((is_suppression, false));
                }
            } else if piece.is_newline()
                && let Some((_, ends_line)) = &mut reference
            {
                *ends_line = true;
                comment_ends_line = true;
            }
        }

        let prints_parentheses = prints_parentheses
            || (parentheses == SuppressedParentheses::Source
                && prints_own_comments
                && has_closing_comments);
        let opening_comments = if parentheses == SuppressedParentheses::Source
            && (comment_ends_line || closing_comment_starts_line)
            && keeps_leading_comments_in_parentheses(node)
        {
            OpeningComments::Block
        } else if prints_parentheses && reference.is_some_and(|(_, ends_line)| !ends_line) {
            OpeningComments::Inside
        } else {
            OpeningComments::Before
        };

        Self {
            outer_range,
            text_range,
            prints_parentheses: prints_parentheses || opening_comments == OpeningComments::Block,
            opening_comments,
        }
    }

    pub(crate) fn opening_comments(&self) -> OpeningComments {
        self.opening_comments
    }

    /// Returns the first character that the node prints after the comments before it.
    pub(crate) fn first_char(
        &self,
        node: &JsSyntaxNode,
        f: &Formatter<JsFormatContext>,
    ) -> Option<char> {
        if self.prints_parentheses {
            return Some('(');
        }
        match f.context().source_map() {
            Some(source_map) => source_map
                .source()
                .text_slice(self.text_range)
                .char_at(0.into()),
            None => node.text_trimmed().char_at(0.into()),
        }
    }
}

/// Returns `true` if the suppressed `node` needs parentheses in place of its source parentheses.
pub(crate) fn needs_parentheses_when_suppressed(
    node: &JsSyntaxNode,
    source_map: Option<&TransformSourceMap>,
) -> bool {
    if let Some(expression) = AnyJsExpression::cast_ref(node) {
        // The argument formatting of `return`, `throw` and `yield` adds parentheses around a
        // sequence, unless it's suppressed.
        let is_argument_sequence = matches!(expression, AnyJsExpression::JsSequenceExpression(_))
            && matches!(
                node.parent().kind(),
                Some(
                    JsSyntaxKind::JS_RETURN_STATEMENT
                        | JsSyntaxKind::JS_THROW_STATEMENT
                        | JsSyntaxKind::JS_YIELD_ARGUMENT
                )
            );
        let needs_source_parentheses = source_map.is_some_and(|source_map| match &expression {
            AnyJsExpression::JsSequenceExpression(sequence) => {
                sequence_needs_source_parentheses(sequence, source_map)
            }
            AnyJsExpression::JsAssignmentExpression(assignment) => {
                assignment_needs_source_parentheses(assignment, source_map)
            }
            _ => false,
        });
        return expression.needs_parentheses() || is_argument_sequence || needs_source_parentheses;
    }
    AnyJsAssignment::cast_ref(node).is_some_and(|assignment| assignment.needs_parentheses())
        || AnyTsType::cast_ref(node).is_some_and(|ty| ty.needs_parentheses())
}

/// Returns `true` if the parent of `node` prints the node's leading comments on the line of the
/// code before it, so that own-line comments stay in the node's parentheses.
fn keeps_leading_comments_in_parentheses(node: &JsSyntaxNode) -> bool {
    is_default_value(node)
        || matches!(
            node.parent().kind(),
            Some(
                JsSyntaxKind::JS_EXTENDS_CLAUSE
                    | JsSyntaxKind::JS_AWAIT_EXPRESSION
                    | JsSyntaxKind::TS_TYPE_ASSERTION_EXPRESSION
            )
        )
}

/// Returns `true` if `node` is the default value of a parameter, a destructuring pattern, or an
/// enum member.
fn is_default_value(node: &JsSyntaxNode) -> bool {
    node.parent()
        .filter(|parent| parent.kind() == JsSyntaxKind::JS_INITIALIZER_CLAUSE)
        .and_then(|initializer| initializer.parent())
        .is_some_and(|owner| {
            !AnyJsAssignmentLike::can_cast(owner.kind())
                || owner.kind() == JsSyntaxKind::JS_OBJECT_ASSIGNMENT_PATTERN_PROPERTY
        })
}

/// The comments that a suppressed node prints in the parentheses that it or its parent prints.
struct SuppressedNodeComments {
    parentheses: SuppressedNodeParentheses,
    /// The comments between the source `(` and the node that print after the printed `(`.
    opening: Vec<SourceComment<JsLanguage>>,
    /// The comments between the node and the source `)`.
    closing: Vec<SourceComment<JsLanguage>>,
}

impl SuppressedNodeComments {
    fn new(
        node: &JsSyntaxNode,
        parentheses: SuppressedParentheses,
        include_own_comments: bool,
        f: &Formatter<JsFormatContext>,
    ) -> Self {
        let parentheses = SuppressedNodeParentheses::new(
            node,
            parentheses,
            include_own_comments,
            f.context().source_map(),
        );
        let SuppressedNodeParentheses {
            outer_range,
            text_range,
            ..
        } = parentheses;
        let keeps_leading_inside = parentheses.opening_comments != OpeningComments::Before;

        let comments = f.context().comments();
        let mut opening = Vec::new();
        let mut closing = Vec::new();
        for descendant in node.descendants() {
            let descendant_comments: Vec<_> = if &descendant == node {
                if include_own_comments {
                    let leading = if keeps_leading_inside {
                        comments.leading_comments(node)
                    } else {
                        &[]
                    };
                    [
                        leading,
                        comments.dangling_comments(node),
                        comments.trailing_comments(node),
                    ]
                    .concat()
                } else {
                    comments.dangling_comments(node).to_vec()
                }
            } else {
                comments
                    .leading_dangling_trailing_comments(&descendant)
                    .cloned()
                    .collect()
            };

            for comment in descendant_comments {
                let start = source_range(f, comment.piece().text_range()).start();
                if start >= outer_range.start() && start < text_range.start() {
                    opening.push(comment);
                } else if start >= text_range.end() && start < outer_range.end() {
                    closing.push(comment);
                }
            }
        }
        opening.sort_by_key(|comment| comment.piece().text_range().start());
        closing.sort_by_key(|comment| comment.piece().text_range().start());

        Self {
            parentheses,
            opening,
            closing,
        }
    }

    /// Returns `true` if a comment before the source `)` prints in a line suffix, which needs a
    /// line break before the `)`.
    fn has_closing_line_suffix(&self) -> bool {
        self.closing
            .iter()
            .any(|comment| comment.kind().is_line() || comment.lines_before() > 0)
    }
}

/// Maps `range` in the formatted tree to the range in the source document.
fn source_range(f: &Formatter<JsFormatContext>, range: TextRange) -> TextRange {
    f.context()
        .source_map()
        .map_or_else(|| range, |source_map| source_map.source_range(range))
}

/// The `;` that ends a suppressed node and is separated from the node's content by only
/// whitespace and comments that the node doesn't print. The node prints that `;` right after its
/// content.
struct DetachedSemicolon {
    token: JsSyntaxToken,
    /// Where the node's source text ends: before the first comment in the gap, or before the `;`.
    text_end: TextSize,
}

impl DetachedSemicolon {
    fn new(
        node: &JsSyntaxNode,
        attach_same_line: bool,
        f: &Formatter<JsFormatContext>,
    ) -> Option<Self> {
        let token = node
            .last_token()
            .filter(|token| token.kind() == JsSyntaxKind::SEMICOLON)?;
        if !attach_same_line && !token.has_leading_newline() {
            return None;
        }
        if token
            .prev_token()
            .is_some_and(|prev| prev.trailing_trivia().has_skipped())
            || token.leading_trivia().has_skipped()
        {
            return None;
        }

        let source_map = f.context().source_map();

        // The content's range includes the parentheses that the transform removed around it.
        let content_end = std::iter::successors(token.prev_sibling_or_token(), |element| {
            element.prev_sibling_or_token()
        })
        .find(|element| !element.text_trimmed_range().is_empty())
        .map(|element| match element {
            SyntaxElement::Node(content) => source_map.map_or_else(
                || content.text_trimmed_range(),
                |source_map| source_map.trimmed_source_range(&content),
            ),
            SyntaxElement::Token(content) => source_range(f, content.text_trimmed_range()),
        })?
        .end();
        let gap = TextRange::new(
            content_end,
            source_range(f, token.text_trimmed_range()).start(),
        );
        let gap_comments: Vec<_> = token
            .prev_token()
            .into_iter()
            .flat_map(|prev| prev.trailing_trivia().pieces())
            .chain(token.leading_trivia().pieces())
            .filter(|piece| {
                piece.is_comments() && gap.contains(source_range(f, piece.text_range()).start())
            })
            .map(|piece| piece.text_range())
            .collect();

        // The source text of `node` includes the comments of its descendants and its dangling
        // comments, so the `;` stays where it is when one of them is in the gap.
        let comments = f.context().comments();
        if comments
            .dangling_comments(node)
            .iter()
            .any(|comment| gap_comments.contains(&comment.piece().text_range()))
            || node.descendants().skip(1).any(|descendant| {
                comments
                    .leading_dangling_trailing_comments(&descendant)
                    .any(|comment| gap_comments.contains(&comment.piece().text_range()))
            })
        {
            return None;
        }

        let text_end = gap_comments
            .first()
            .map_or(gap.end(), |comment| source_range(f, *comment).start());

        Some(Self { token, text_end })
    }
}

/// Formats bogus nodes. The difference between this method  and `format_verbatim` is that this method
/// doesn't track nodes/tokens as [VerbatimKind::Verbatim]. They are just printed as they are.
pub fn format_bogus_node(node: &JsSyntaxNode) -> FormatJsVerbatimNode<'_> {
    FormatJsVerbatimNode {
        node,
        kind: VerbatimKind::Bogus,
        format_comments: true,
        parentheses: None,
        leading_semicolon: false,
        attach_same_line_semicolon: true,
    }
}

/// Formats `expression` in parentheses that the caller prints. A suppressed expression prints its
/// own parentheses inside them only if it needs them there.
pub(crate) struct FormatInParentParentheses<'a> {
    expression: &'a AnyJsExpression,
    replaces_own_parentheses: bool,
}

impl<'a> FormatInParentParentheses<'a> {
    pub(crate) fn new(expression: &'a AnyJsExpression) -> Self {
        Self {
            expression,
            replaces_own_parentheses: false,
        }
    }

    /// Never prints the expression's own parentheses, because the caller's parentheses replace
    /// them.
    pub(crate) fn replacing_own_parentheses(mut self) -> Self {
        self.replaces_own_parentheses = true;
        self
    }
}

impl Format<JsFormatContext> for FormatInParentParentheses<'_> {
    fn fmt(&self, f: &mut Formatter<JsFormatContext>) -> FormatResult<()> {
        let node = self.expression.syntax();
        if !f.context().comments().is_suppressed(node) {
            return self.expression.format().fmt(f);
        }
        // The parentheses of a unary expression also satisfy the precedence of a binary argument.
        let parentheses = if !self.replaces_own_parentheses
            && needs_parentheses_when_suppressed(node, f.context().source_map())
            && !FormatJsUnaryExpression::can_omit_argument_parentheses(node, f)
        {
            SuppressedParentheses::Needed
        } else {
            SuppressedParentheses::Parent
        };
        format_suppressed_node(node)
            .with_parentheses(parentheses)
            .fmt(f)
    }
}

/// Format a node having formatter suppression comment applied to it
pub fn format_suppressed_node(node: &JsSyntaxNode) -> FormatJsVerbatimNode<'_> {
    FormatJsVerbatimNode {
        node,
        kind: VerbatimKind::Suppressed,
        format_comments: true,
        parentheses: None,
        leading_semicolon: false,
        attach_same_line_semicolon: true,
    }
}

/// Format a node having formatter suppression comment applied to it
pub fn format_suppressed_node_skip_comments(node: &JsSyntaxNode) -> FormatJsVerbatimNode<'_> {
    FormatJsVerbatimNode {
        node,
        kind: VerbatimKind::Suppressed,
        format_comments: false,
        parentheses: None,
        leading_semicolon: false,
        attach_same_line_semicolon: true,
    }
}

/// Formats an object using its [`Format`] implementation but falls back to printing the object as
/// it is in the source document if formatting it returns an [`FormatError::SyntaxError`].
pub const fn format_or_verbatim<F>(inner: F) -> FormatNodeOrVerbatim<F> {
    FormatNodeOrVerbatim { inner }
}

/// Formats a node or falls back to verbatim printing if formatting this node fails.
#[derive(Copy, Clone)]
pub struct FormatNodeOrVerbatim<F> {
    inner: F,
}

impl<F, Item> Format<JsFormatContext> for FormatNodeOrVerbatim<F>
where
    F: FormatWithRule<JsFormatContext, Item = Item>,
    Item: AstNode<Language = JsLanguage>,
{
    fn fmt(&self, f: &mut Formatter<JsFormatContext>) -> FormatResult<()> {
        let snapshot = Formatter::state_snapshot(f);

        match self.inner.fmt(f) {
            Ok(result) => Ok(result),

            Err(FormatError::SyntaxError) => {
                f.restore_state_snapshot(snapshot);

                // Lists that yield errors are formatted as they were suppressed nodes.
                // Doing so, the formatter formats the nodes/tokens as is.
                let node = self.inner.item().syntax();
                let needs_semicolon = JsExpressionStatement::cast_ref(node)
                    .is_some_and(|statement| needs_verbatim_asi_guard(&statement, f));
                format_suppressed_node(node)
                    .with_leading_semicolon(needs_semicolon)
                    .keep_same_line_semicolon()
                    .fmt(f)
            }
            Err(err) => Err(err),
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::{JsFormatOptions, format_node};
    use biome_js_parser::{JsParserOptions, parse_module};
    use biome_js_syntax::JsSyntaxKind;
    use biome_languages::JsFileSource;
    use biome_rowan::{BatchMutation, Direction, TriviaPieceKind};

    #[test]
    fn keeps_leading_skipped_trivia_without_source_map() {
        // The file has no parentheses or logical expressions, so the transform changes nothing
        // and the formatter has no source map.
        let root = parse_module(
            "// biome-ignore format: test\na;",
            JsParserOptions::default(),
        )
        .syntax();
        let identifier = root
            .descendants_tokens(Direction::Next)
            .find(|token| token.kind() == JsSyntaxKind::IDENT)
            .unwrap();
        let with_skipped = identifier.with_leading_trivia([
            (
                TriviaPieceKind::SingleLineComment,
                "// biome-ignore format: test",
            ),
            (TriviaPieceKind::Newline, "\n"),
            (TriviaPieceKind::Skipped, "@"),
        ]);
        let mut mutation = BatchMutation::new(root);
        mutation.replace_token_discard_trivia(identifier, with_skipped);
        let root = mutation.commit();
        assert_eq!(
            root.text_with_trivia().to_string(),
            "// biome-ignore format: test\n@a;"
        );

        let formatted = format_node(
            JsFormatOptions::new(JsFileSource::js_module()),
            &root,
            Vec::new(),
        )
        .unwrap();

        assert_eq!(
            formatted.print().unwrap().as_code(),
            "// biome-ignore format: test\n@a;\n"
        );
    }
}
