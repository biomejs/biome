use crate::context::JsFormatContext;
use crate::js::statements::expression_statement::needs_verbatim_asi_guard;
use biome_formatter::comments::SourceComment;
use biome_formatter::format_element::tag::VerbatimKind;
use biome_formatter::formatter::Formatter;
use biome_formatter::rowan::FormatElement;
use biome_formatter::rowan::prelude::{Tag, hard_line_break, space, text, token};
use biome_formatter::trivia::{
    format_leading_comments_from_slice, format_trailing_comments_from_slice,
};
use biome_formatter::{
    Buffer, CstFormatContext, Format, FormatContext, FormatError, FormatResult, FormatWithRule,
    LINE_TERMINATORS, normalize_newlines,
};
use biome_js_syntax::{
    AnyJsAssignment, AnyJsExpression, AnyJsModuleItem, AnyTsType, JsExpressionStatement,
    JsLanguage, JsSyntaxKind, JsSyntaxNode, JsSyntaxToken,
};
use biome_rowan::{AstNode, Direction, SyntaxElement};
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
}

impl FormatJsVerbatimNode<'_> {
    /// Prints the parentheses described by `parentheses` instead of the node's source
    /// parentheses. See [SuppressedNodeText] for where the comments print.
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
        let suppressed_text = self
            .parentheses
            .filter(|_| !preserve_outer_trivia && can_have_parentheses(self.node.kind()))
            .map(|parentheses| {
                SuppressedNodeText::new(self.node, parentheses, self.format_comments, f)
            });
        let verbatim_source_range = if preserve_outer_trivia {
            source_range(f, self.node.text_range_with_trivia())
        } else if let Some(suppressed_text) = &suppressed_text {
            suppressed_text.text_range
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

            let outside_trimmed_range = leading_comments.partition_point(|comment| {
                source_range(f, comment.piece().text_range()).end() <= verbatim_source_range.start()
            });

            let (outside_trimmed_range, in_trimmed_range) =
                leading_comments.split_at(outside_trimmed_range);

            biome_formatter::write!(
                f,
                [format_leading_comments_from_slice(outside_trimmed_range)]
            )?;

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
            .then(|| DetachedSemicolon::new(self.node, f))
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

        let needs_parentheses = suppressed_text
            .as_ref()
            .is_some_and(|suppressed_text| suppressed_text.prints_parentheses);
        let delimiter_space = needs_parentheses && f.options().delimiter_spacing().value();
        if needs_parentheses {
            token("(").fmt(f)?;
            if delimiter_space {
                space().fmt(f)?;
            }
        }

        if let Some(suppressed_text) = &suppressed_text {
            format_leading_comments_from_slice(&suppressed_text.opening_comments).fmt(f)?;
        }

        text(
            &normalize_newlines(original_source, LINE_TERMINATORS),
            Some(verbatim_text_start),
        )
        .fmt(f)?;

        if let Some(suppressed_text) = &suppressed_text {
            format_trailing_comments_from_slice(&suppressed_text.closing_comments).fmt(f)?;
            if needs_parentheses && suppressed_text.has_closing_line_suffix() {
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
            let text_end = suppressed_text
                .as_ref()
                .map_or(text_end, |suppressed_text| suppressed_text.parentheses_end);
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
    /// The node needs parentheses.
    Needed,
    /// The node doesn't need parentheses. It prints them anyway when its source parentheses
    /// contain comments after it, so that these comments stay before the `)`.
    NotNeeded,
    /// The parent prints parentheses around the node and its comments.
    Parent,
}

impl SuppressedParentheses {
    pub fn new(needs_parentheses: bool) -> Self {
        if needs_parentheses {
            Self::Needed
        } else {
            Self::NotNeeded
        }
    }
}

/// The source text that a suppressed node prints in place of its source parentheses.
///
/// The text excludes the node's source parentheses. The node's leading comments print before the
/// parentheses that the node prints. The other comments that were in the source parentheses print
/// in the parentheses that the node or its parent prints, where they were.
pub(crate) struct SuppressedNodeText {
    /// The source range of the node without its parentheses.
    text_range: TextRange,
    /// Where the node's source parentheses end.
    parentheses_end: TextSize,
    /// The comments of descendants between the source `(` and the node.
    opening_comments: Vec<SourceComment<JsLanguage>>,
    /// The comments between the node and the source `)`. Includes the node's own trailing
    /// comments if `include_trailing` is `true`.
    closing_comments: Vec<SourceComment<JsLanguage>>,
    prints_parentheses: bool,
}

impl SuppressedNodeText {
    pub(crate) fn new(
        node: &JsSyntaxNode,
        parentheses: SuppressedParentheses,
        include_trailing: bool,
        f: &Formatter<JsFormatContext>,
    ) -> Self {
        let (outer_range, text_range) = match f.context().source_map() {
            Some(source_map) => (
                source_map.trimmed_source_range(node),
                source_map.trimmed_source_range_without_parentheses(node),
            ),
            None => (node.text_trimmed_range(), node.text_trimmed_range()),
        };

        let comments = f.context().comments();
        let mut opening_comments = Vec::new();
        let mut closing_comments = Vec::new();
        for descendant in node.descendants() {
            let descendant_comments = if &descendant == node {
                let trailing = if include_trailing {
                    comments.trailing_comments(node)
                } else {
                    &[]
                };
                [comments.dangling_comments(node), trailing].concat()
            } else {
                comments
                    .leading_dangling_trailing_comments(&descendant)
                    .cloned()
                    .collect()
            };

            for comment in descendant_comments {
                let start = source_range(f, comment.piece().text_range()).start();
                if start >= outer_range.start() && start < text_range.start() {
                    opening_comments.push(comment);
                } else if start >= text_range.end() && start < outer_range.end() {
                    closing_comments.push(comment);
                }
            }
        }
        opening_comments.sort_by_key(|comment| comment.piece().text_range().start());
        closing_comments.sort_by_key(|comment| comment.piece().text_range().start());

        let mut suppressed_text = Self {
            text_range,
            parentheses_end: outer_range.end(),
            opening_comments,
            closing_comments,
            prints_parentheses: false,
        };
        suppressed_text.prints_parentheses = match parentheses {
            SuppressedParentheses::Needed => true,
            SuppressedParentheses::NotNeeded => !suppressed_text.closing_comments.is_empty(),
            SuppressedParentheses::Parent => false,
        };
        suppressed_text
    }

    /// Returns `true` if a comment before the source `)` prints in a line suffix, which needs a
    /// line break before the `)`.
    fn has_closing_line_suffix(&self) -> bool {
        self.closing_comments
            .iter()
            .any(|comment| comment.kind().is_line() || comment.lines_before() > 0)
    }

    /// Returns the first character that `node` prints after its leading comments.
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
    fn new(node: &JsSyntaxNode, f: &Formatter<JsFormatContext>) -> Option<Self> {
        let token = node
            .last_token()
            .filter(|token| token.kind() == JsSyntaxKind::SEMICOLON)?;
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
