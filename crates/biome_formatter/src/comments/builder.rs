use super::{
    CommentPlacement, CommentStyle, CommentSuppressionTarget, CommentTextPosition, CommentsData,
    DecoratedComment, SourceComment, TransformSourceMap, map::CommentsMap,
};
use crate::source_map::{DeletedRangeEntry, DeletedRanges};
use crate::{TextRange, TextSize};
use biome_rowan::syntax::SyntaxElementKey;
use biome_rowan::{
    Direction, Language, SyntaxElement, SyntaxKind, SyntaxNode, SyntaxToken,
    SyntaxTriviaPieceComments, WalkEvent,
};
use biome_suppression::SuppressionKind;
use rustc_hash::FxHashSet;

/// Extracts all comments from a syntax tree.
pub(super) struct CommentsBuilderVisitor<'a, Style: CommentStyle> {
    builder: CommentsBuilder<Style::Language>,
    style: &'a Style,
    parentheses: SourceParentheses<'a>,

    // State
    pending_comments: Vec<DecoratedComment<Style::Language>>,
    preceding_node: Option<SyntaxNode<Style::Language>>,
    following_node_index: Option<usize>,
    parents: Vec<SyntaxNode<Style::Language>>,
    last_token: Option<SyntaxToken<Style::Language>>,
    /// The outermost node in removed parentheses whose `)` precedes the next comment.
    parenthesized_before: Option<SyntaxNode<Style::Language>>,
    root: Option<SyntaxNode<Style::Language>>,
    /// Whether the formatted root has a parent, which is the case when only a
    /// part of a document is formatted (range and on-type formatting).
    is_sub_tree: bool,
    /// Whether the formatted root is a list.
    is_list_root: bool,
    /// Where the text of the root's first token starts. Comments that come
    /// before this offset sit in front of the whole formatted sub-tree.
    root_content_start: TextSize,
}

impl<'a, Style> CommentsBuilderVisitor<'a, Style>
where
    Style: CommentStyle,
{
    pub(super) fn new(style: &'a Style, source_map: Option<&'a TransformSourceMap>) -> Self {
        Self {
            style,
            builder: Default::default(),
            parentheses: SourceParentheses::from_source_map(source_map),

            pending_comments: Default::default(),
            preceding_node: Default::default(),
            following_node_index: Default::default(),
            parents: Default::default(),
            last_token: Default::default(),
            parenthesized_before: None,
            root: Default::default(),
            is_sub_tree: false,
            is_list_root: false,
            root_content_start: TextSize::default(),
        }
    }

    pub(super) fn visit(
        mut self,
        root: &SyntaxNode<Style::Language>,
    ) -> CommentsData<Style::Language> {
        if !root.has_comments_descendants() && !root.has_skipped_descendants() {
            return self.builder.finish(root);
        }

        // A root with a parent means that only a part of a document is
        // formatted (range and on-type formatting). Full documents always
        // start at a parentless root and take none of the subtree paths
        // below.
        self.is_sub_tree = root.parent().is_some();
        self.is_list_root = root.kind().is_list();
        self.root = Some(root.clone());
        self.root_content_start = root.text_trimmed_range().start();

        // Lists are normally skipped because comments belong to the parent or
        // to a child. When the formatted root is itself a list, there is no
        // parent to take that role, so the list goes onto the stack: comments
        // between its children are then enclosed by the list instead of by
        // the child that follows them.
        let push_list_root = self.is_sub_tree && self.is_list_root;
        if push_list_root {
            self.parents.push(root.clone());
        }

        let mut preorder = root.preorder_with_tokens(Direction::Next);
        while let Some(event) = preorder.next() {
            match event {
                WalkEvent::Enter(SyntaxElement::Node(node)) => {
                    let skipped_last_token = self.last_token_of_skippable_subtree(&node);
                    self.visit_node(WalkEvent::Enter(node));

                    if let Some(last_token) = skipped_last_token {
                        // Comments are only queued while visiting a token,
                        // and the first node other than a list that is entered
                        // or left after that token flushes them. None of them
                        // waits for a token of the skipped subtree.
                        debug_assert!(self.pending_comments.is_empty());
                        self.last_token = Some(last_token);
                        preorder.skip_subtree();
                    }
                }

                WalkEvent::Leave(SyntaxElement::Node(node)) => {
                    self.visit_node(WalkEvent::Leave(node))
                }

                WalkEvent::Enter(SyntaxElement::Token(token)) => self.visit_token(token),
                WalkEvent::Leave(SyntaxElement::Token(_)) => {
                    // Handled as part of enter
                }
            }
        }

        if push_list_root {
            self.parents.pop();
        }

        assert!(
            self.parents.is_empty(),
            "Expected all enclosing nodes to have been processed but contains {:#?}",
            self.parents
        );

        // Process any comments attached to the last token.
        // Important for range formatting where it isn't guaranteed that the
        // last token is an EOF token.
        if let Some(last_token) = self.last_token.take() {
            self.parents.push(root.clone());
            let (comments_start, lines_before, position, trailing_end) =
                self.visit_trailing_comments(last_token, None);
            Self::update_comments(
                &mut self.pending_comments[comments_start..],
                position,
                lines_before,
                trailing_end,
            );
        }

        self.flush_comments(None);

        self.builder.finish(root)
    }

    fn visit_node(&mut self, event: WalkEvent<SyntaxNode<Style::Language>>) {
        match event {
            WalkEvent::Enter(node) => {
                // Lists cannot have comments attached. They either belong to the entire parent or to
                // the first child. So we ignore lists all together
                if node.kind().is_list() {
                    return;
                }

                let is_root = matches!(self.following_node_index, Some(0));

                // Associate comments with the most outer node
                // Set following here because it is the "following node" of the next token's leading trivia.
                if self.following_node_index.is_none() || is_root {
                    // Flush in case the node doesn't have any tokens.
                    self.flush_comments(Some(&node));
                    self.following_node_index = Some(self.parents.len());
                }

                self.parents.push(node);
            }

            WalkEvent::Leave(node) => {
                if node.kind().is_list() {
                    return;
                }

                self.parents.pop().unwrap();

                // We're passed this node, flush any pending comments for its children
                self.following_node_index = None;
                self.flush_comments(None);

                // We're passed this node, so it must precede the sibling that comes next.
                self.preceding_node = Some(node);
            }
        }
    }

    /// Returns the last token of `node` when the visitor can jump from entering
    /// `node` straight to leaving it, and `None` when it has to visit the
    /// node's descendants.
    ///
    /// Visiting the descendants only matters when it queues a comment or
    /// records a skipped token. Neither happens when no token inside of `node`
    /// has comments or skipped trivia, and the trailing trivia of the token in
    /// front of `node` has no comments either. That trivia is processed
    /// together with the first token of `node`, so its comments need the
    /// nodes that start at that token.
    ///
    /// Lists are never skipped, because leaving a list doesn't reset the
    /// visitor's state the way leaving any other node does.
    fn last_token_of_skippable_subtree(
        &self,
        node: &SyntaxNode<Style::Language>,
    ) -> Option<SyntaxToken<Style::Language>> {
        if node.kind().is_list()
            || node.has_comments_descendants()
            || node.has_skipped_descendants()
        {
            return None;
        }

        if self
            .last_token
            .as_ref()
            .is_some_and(SyntaxToken::has_trailing_comments)
        {
            return None;
        }

        node.last_token()
    }

    fn visit_token(&mut self, token: SyntaxToken<Style::Language>) {
        // Process the trailing trivia of the last token
        let (comments_start, mut lines_before, mut position, mut trailing_end) =
            if let Some(last_token) = self.last_token.take() {
                self.visit_trailing_comments(last_token, Some(&token))
            } else {
                self.parenthesized_before = None;
                (
                    self.pending_comments.len(),
                    0,
                    CommentTextPosition::SameLine,
                    None,
                )
            };

        // The innermost node in removed parentheses whose `(` precedes the next comment.
        let mut parenthesized_after = None;

        // Process the leading trivia of the current token. the trailing trivia is handled as part of the next token
        for leading in token.leading_trivia().pieces() {
            let offset = leading.text_range().start();
            if let Some(l_paren) = self.parentheses.l_paren_source_range(offset) {
                let inner_most = self
                    .parentheses
                    .inner_most_parenthesized_node(&token, l_paren);
                let outer_most = self.parentheses.outer_most_node_at_same_start(&inner_most);
                parenthesized_after = Some((offset, inner_most, outer_most));
            }

            if leading.is_newline() {
                lines_before += 1;
                // All comments following from here are own line comments
                position = CommentTextPosition::OwnLine;

                if trailing_end.is_none() {
                    trailing_end = Some(self.pending_comments.len());
                }
            } else if leading.is_skipped() {
                self.builder.mark_has_skipped(&token);

                lines_before = 0;
                break;
            } else if let Some(comment) = leading.as_comments() {
                let kind = Style::get_comment_kind(&comment);
                self.break_before_line_start_comment(
                    &comment,
                    &mut lines_before,
                    &mut position,
                    &mut trailing_end,
                );

                self.queue_comment(DecoratedComment {
                    enclosing: self.enclosing_node().clone(),
                    preceding: self.preceding_node.clone(),
                    following: None,
                    following_token: Some(token.clone()),
                    lines_before,
                    lines_after: 0,
                    text_position: position,
                    kind,
                    suppression_kind: None,
                    removed_r_paren_offset: None,
                    parenthesized_node_before: self.parenthesized_before.clone(),
                    removed_l_paren_offset: parenthesized_after
                        .as_ref()
                        .map(|(offset, ..)| *offset),
                    parenthesized_node_after: parenthesized_after
                        .as_ref()
                        .map(|(_, node, _)| node.clone()),
                    outermost_node_at_l_paren: parenthesized_after
                        .as_ref()
                        .map(|(.., node)| node.clone()),
                    comment,
                });

                lines_before = 0;
            }
        }

        self.last_token = Some(token);

        Self::update_comments(
            &mut self.pending_comments[comments_start..],
            position,
            lines_before,
            trailing_end,
        );

        // Set following node to `None` because it now becomes the enclosing node.
        if let Some(following_node) = self.following_node() {
            if !self.pending_comments.is_empty() {
                self.flush_comments(Some(&following_node.clone()));
            }
            self.following_node_index = None;

            // The following node is only set after entering a node
            // That means, following node is only set for the first token of a node.
            // Unset preceding node if this is the first token because the preceding node belongs to the parent.
            self.preceding_node = None;
        }
    }

    fn enclosing_node(&self) -> &SyntaxNode<Style::Language> {
        let element = match self.following_node_index {
            None => self.parents.last(),
            Some(0) => Some(&self.parents[0]),
            Some(index) => Some(&self.parents[index - 1]),
        };

        element.expect("Expected enclosing nodes to at least contain the root node.")
    }

    fn following_node(&self) -> Option<&SyntaxNode<Style::Language>> {
        self.following_node_index.map(|index| {
            self.parents
                .get(index)
                .expect("Expected following node index to point to a valid parent node")
        })
    }

    /// Records a line break before `comment` if it must start a line but follows other text on
    /// its line in the source.
    fn break_before_line_start_comment(
        &self,
        comment: &SyntaxTriviaPieceComments<Style::Language>,
        lines_before: &mut u32,
        position: &mut CommentTextPosition,
        trailing_end: &mut Option<usize>,
    ) {
        if *lines_before == 0 && Style::is_line_start_comment(comment) {
            *lines_before = 1;
            *position = CommentTextPosition::OwnLine;
            trailing_end.get_or_insert(self.pending_comments.len());
        }
    }

    fn queue_comment(&mut self, comment: DecoratedComment<Style::Language>) {
        self.pending_comments.push(comment);
    }

    fn update_comments(
        comments: &mut [DecoratedComment<Style::Language>],
        position: CommentTextPosition,
        lines_before: u32,
        trailing_end: Option<usize>,
    ) {
        let trailing_end = trailing_end.unwrap_or(comments.len());
        let mut comments = comments.iter_mut().enumerate().peekable();

        // Update the lines after of all comments as well as the positioning of end of line comments.
        while let Some((index, comment)) = comments.next() {
            // Update the position of all trailing comments to be end of line as we've seen a line break since.
            if index < trailing_end && position.is_own_line() {
                comment.text_position = CommentTextPosition::EndOfLine;
            }

            comment.lines_after = comments
                .peek()
                .map_or(lines_before, |(_, next)| next.lines_before);
        }
    }

    fn flush_comments(&mut self, following: Option<&SyntaxNode<Style::Language>>) {
        if self.pending_comments.is_empty() {
            return;
        }

        for comment in &mut self.pending_comments {
            comment.following = following.cloned();
            comment.suppression_kind = self.style.suppression_kind(comment);
            if let Some(kind) = &comment.suppression_kind {
                self.builder
                    .suppression_comments
                    .push((comment.piece().text_range(), kind.clone()));
            }
            self.builder.global_suppression |= comment
                .suppression_kind()
                .is_some_and(SuppressionKind::is_global);
        }

        for comment in self.pending_comments.drain(..) {
            let suppress_placement = if comment
                .suppression_kind()
                .is_some_and(SuppressionKind::is_classic)
            {
                match self.style.suppression_target(&comment) {
                    CommentSuppressionTarget::CommentPlacement => true,
                    CommentSuppressionTarget::Node(node) => {
                        self.builder.suppressed_or_skipped.insert(node.key());
                        false
                    }
                }
            } else {
                false
            };

            // A comment that comes before the formatted root itself always
            // becomes a leading comment of the root, printed before
            // everything else. The placement rules are skipped because they
            // need to see the code around the comment, and here everything
            // before the comment is outside of the formatted root.
            //
            // Lists don't print their own comments, so a comment before a
            // list root goes through the normal placement instead and ends up
            // on the list's first child.
            let placement = if (self.is_sub_tree || self.builder.global_suppression)
                && !self.is_list_root
                && comment.piece().text_range().end() <= self.root_content_start
            {
                let root = self
                    .root
                    .clone()
                    .expect("Expected the root to be set before visiting comments.");
                CommentPlacement::leading(root, comment)
            } else {
                self.style.place_comment(comment)
            };
            let placement = Self::normalize_placement_into_formatted_tree(&self.root, placement);
            let key = self.builder.add_comment(placement);
            if suppress_placement {
                self.builder.suppressed_or_skipped.insert(key);
            }
        }
    }

    /// Makes sure that every comment ends up on a node that is part of the
    /// formatted tree. The formatter only prints comments attached to nodes
    /// it visits; a comment attached to any other node is silently lost.
    ///
    /// When only a part of a document is formatted, a placement rule can pick
    /// a node that lies outside of that part. Take `for (;;) continue; /* a */`:
    /// when only the `continue` statement is formatted, the rule for the
    /// comment picks the surrounding `for` loop, and the loop is not part of
    /// what gets printed.
    ///
    /// In that case the comment is moved back onto the formatted tree itself:
    /// a comment written before the tree becomes a leading comment of it, and
    /// a comment written after it becomes a trailing comment. When the tree
    /// is a list, the comment goes on the first or last child instead,
    /// because lists don't print their own comments.
    fn normalize_placement_into_formatted_tree(
        root: &Option<SyntaxNode<Style::Language>>,
        placement: CommentPlacement<Style::Language>,
    ) -> CommentPlacement<Style::Language> {
        let Some(root) = root else {
            return placement;
        };

        match placement {
            CommentPlacement::Leading { node, comment }
            | CommentPlacement::Trailing { node, comment }
            | CommentPlacement::Dangling { node, comment }
                if !node.ancestors().any(|ancestor| &ancestor == root) =>
            {
                let root_content = root.text_trimmed_range();
                let comment_range = comment.piece().text_range();

                // Only comments before or after the whole formatted tree can
                // legitimately end up on an outside node. An inner comment
                // placed outside means a placement rule resolved a wrong node.
                debug_assert!(
                    comment_range.end() <= root_content.start()
                        || comment_range.start() >= root_content.end(),
                    "A comment inside of the formatted tree was placed on a node outside of it.\nComment: {comment:#?}\nNode: {node:#?}"
                );

                // The anchor must be a node whose format rule prints comments,
                // which excludes lists: use the closest child instead.
                if comment_range.start() >= root_content.end() {
                    let anchor = if root.kind().is_list() {
                        root.last_child()
                    } else {
                        Some(root.clone())
                    };
                    match anchor {
                        Some(anchor) => CommentPlacement::trailing(anchor, comment),
                        None => CommentPlacement::dangling(root.clone(), comment),
                    }
                } else {
                    let anchor = if root.kind().is_list() {
                        root.first_child()
                    } else {
                        Some(root.clone())
                    };
                    match anchor {
                        Some(anchor) => CommentPlacement::leading(anchor, comment),
                        None => CommentPlacement::dangling(root.clone(), comment),
                    }
                }
            }
            placement => placement,
        }
    }

    fn visit_trailing_comments(
        &mut self,
        token: SyntaxToken<Style::Language>,
        following_token: Option<&SyntaxToken<Style::Language>>,
    ) -> (usize, u32, CommentTextPosition, Option<usize>) {
        let mut comments_start = 0;

        self.parenthesized_before = self
            .parentheses
            .r_paren_source_range(token.text_trimmed_range().end())
            .map(|range| {
                self.parentheses
                    .outer_most_parenthesized_node(&token, range)
            });

        // The index of the last trailing comment in `pending_comments`.
        let mut trailing_end: Option<usize> = None;

        // Number of lines before the next comment, token, or skipped token trivia
        let mut lines_before = 0;

        // Trailing comments are all `SameLine` comments EXCEPT if any is followed by a line break,
        // a leading comment (that always have line breaks), or there's a line break before the token.
        let mut position = CommentTextPosition::SameLine;

        // Process the trailing trivia of the last token
        for piece in token.trailing_trivia().pieces() {
            if piece.is_newline() {
                lines_before += 1;
                // All comments following from here are own line comments
                position = CommentTextPosition::OwnLine;

                if trailing_end.is_none() {
                    trailing_end = Some(self.pending_comments.len());
                }
            } else if let Some(comment) = piece.as_comments() {
                self.break_before_line_start_comment(
                    &comment,
                    &mut lines_before,
                    &mut position,
                    &mut trailing_end,
                );
                self.queue_comment(DecoratedComment {
                    enclosing: self.enclosing_node().clone(),
                    preceding: self.preceding_node.clone(),
                    following: None,
                    following_token: following_token.cloned(),
                    lines_before,
                    lines_after: 0, // Will be initialized after
                    text_position: position,
                    kind: Style::get_comment_kind(&comment),
                    suppression_kind: None,
                    removed_r_paren_offset: None,
                    parenthesized_node_before: self.parenthesized_before.clone(),
                    removed_l_paren_offset: None,
                    parenthesized_node_after: None,
                    outermost_node_at_l_paren: None,
                    comment,
                });

                lines_before = 0;
            }

            if let Some(parens_source_range) = self
                .parentheses
                .r_paren_source_range(piece.text_range().end())
            {
                self.parenthesized_before = Some(
                    self.parentheses
                        .outer_most_parenthesized_node(&token, parens_source_range),
                );
                self.flush_before_r_paren_comments(
                    parens_source_range,
                    &token,
                    position,
                    lines_before,
                    comments_start,
                    trailing_end,
                );

                lines_before = 0;
                position = CommentTextPosition::SameLine;
                comments_start = 0;
                trailing_end = None;
            }
        }

        (comments_start, lines_before, position, trailing_end)
    }

    /// Processes comments appearing right before a `)` of a parenthesized expressions.
    #[cold]
    fn flush_before_r_paren_comments(
        &mut self,
        parens_source_range: TextRange,
        last_token: &SyntaxToken<Style::Language>,
        position: CommentTextPosition,
        lines_before: u32,
        start: usize,
        trailing_end: Option<usize>,
    ) {
        let enclosing = self.enclosing_node().clone();
        let r_paren_offset = self.parentheses.last_r_paren_offset(
            last_token.text_trimmed_range().end(),
            last_token.text_range().end(),
        );

        let comments = &mut self.pending_comments[start..];
        let trailing_end = trailing_end.unwrap_or(comments.len());

        let mut comments = comments.iter_mut().enumerate().peekable();

        let parenthesized_node = self
            .parentheses
            .outer_most_parenthesized_node(last_token, parens_source_range);

        let preceding = parenthesized_node;

        // Using the `enclosing` as default but it's mainly to satisfy Rust. The only case where it is used
        // is if someone formats a Parenthesized expression as the root. Something we explicitly disallow
        // in biome_js_formatter
        let enclosing = preceding.parent().unwrap_or(enclosing);

        // Update the lines after of all comments as well as the positioning of end of line comments.
        while let Some((index, comment)) = comments.next() {
            // Update the position of all trailing comments to be end of line as we've seen a line break since.
            if index < trailing_end && position.is_own_line() {
                comment.text_position = CommentTextPosition::EndOfLine;
            }

            comment.preceding = Some(preceding.clone());
            comment.enclosing = enclosing.clone();
            comment.removed_r_paren_offset = r_paren_offset;
            comment.lines_after = comments
                .peek()
                .map_or(lines_before, |(_, next)| next.lines_before);
        }

        self.flush_comments(None);
    }
}

struct CommentsBuilder<L: Language> {
    comments: CommentsMap<SyntaxElementKey, SourceComment<L>>,
    suppressed_or_skipped: FxHashSet<SyntaxElementKey>,
    suppression_comments: Vec<(TextRange, SuppressionKind)>,
    global_suppression: bool,
}

impl<L: Language> CommentsBuilder<L> {
    fn add_comment(&mut self, placement: CommentPlacement<L>) -> SyntaxElementKey {
        match placement {
            CommentPlacement::Leading { node, comment } => {
                self.push_leading_comment(&node, comment)
            }
            CommentPlacement::Trailing { node, comment } => {
                self.push_trailing_comment(&node, comment)
            }
            CommentPlacement::Dangling { node, comment } => {
                self.push_dangling_comment(&node, comment)
            }
            CommentPlacement::Default(mut comment) => {
                match comment.text_position {
                    CommentTextPosition::EndOfLine => {
                        match (comment.take_preceding_node(), comment.take_following_node()) {
                            (Some(preceding), Some(_)) => {
                                // Attach comments with both preceding and following node to the preceding
                                // because there's a line break separating it from the following node.
                                // ```javascript
                                // a; // comment
                                // b
                                // ```
                                self.push_trailing_comment(&preceding, comment)
                            }
                            (Some(preceding), None) => {
                                self.push_trailing_comment(&preceding, comment)
                            }
                            (None, Some(following)) => {
                                self.push_leading_comment(&following, comment)
                            }
                            (None, None) => self
                                .push_dangling_comment(&comment.enclosing_node().clone(), comment),
                        }
                    }
                    CommentTextPosition::OwnLine => {
                        match (comment.take_preceding_node(), comment.take_following_node()) {
                            // Following always wins for a leading comment
                            // ```javascript
                            // a;
                            // // comment
                            // b
                            // ```
                            // attach the comment to the `b` expression statement
                            (_, Some(following)) => self.push_leading_comment(&following, comment),
                            (Some(preceding), None) => {
                                self.push_trailing_comment(&preceding, comment)
                            }
                            (None, None) => self
                                .push_dangling_comment(&comment.enclosing_node().clone(), comment),
                        }
                    }
                    CommentTextPosition::SameLine => {
                        match (comment.take_preceding_node(), comment.take_following_node()) {
                            (Some(preceding), Some(following)) => {
                                // Only make it a trailing comment if it directly follows the preceding node but not if it is separated
                                // by one or more tokens
                                // ```javascript
                                // a /* comment */ b;   //  Comment is a trailing comment
                                // a, /* comment */ b;  // Comment should be a leading comment
                                // ```
                                if preceding.text_range_with_trivia().end()
                                    == comment.piece().as_piece().token().text_range().end()
                                {
                                    self.push_trailing_comment(&preceding, comment)
                                } else {
                                    self.push_leading_comment(&following, comment)
                                }
                            }
                            (Some(preceding), None) => {
                                self.push_trailing_comment(&preceding, comment)
                            }
                            (None, Some(following)) => {
                                self.push_leading_comment(&following, comment)
                            }
                            (None, None) => self
                                .push_dangling_comment(&comment.enclosing_node().clone(), comment),
                        }
                    }
                }
            }
        }
    }

    fn mark_has_skipped(&mut self, token: &SyntaxToken<L>) {
        self.suppressed_or_skipped.insert(token.key());
    }

    fn push_leading_comment(
        &mut self,
        node: &SyntaxNode<L>,
        comment: impl Into<SourceComment<L>>,
    ) -> SyntaxElementKey {
        self.comments.push_leading(node.key(), comment.into());
        node.key()
    }

    fn push_dangling_comment(
        &mut self,
        node: &SyntaxNode<L>,
        comment: impl Into<SourceComment<L>>,
    ) -> SyntaxElementKey {
        self.comments.push_dangling(node.key(), comment.into());
        node.key()
    }

    fn push_trailing_comment(
        &mut self,
        node: &SyntaxNode<L>,
        comment: impl Into<SourceComment<L>>,
    ) -> SyntaxElementKey {
        self.comments.push_trailing(node.key(), comment.into());
        node.key()
    }

    fn finish(mut self, root: &SyntaxNode<L>) -> CommentsData<L> {
        self.suppression_comments
            .sort_unstable_by_key(|(range, _)| *range);
        CommentsData {
            root: Some(root.clone()),
            comments: self.comments,
            suppressed_or_skipped: self.suppressed_or_skipped,
            suppression_comments: self.suppression_comments,
            global_suppression: self.global_suppression,
            #[cfg(debug_assertions)]
            checked_suppressions: Default::default(),
        }
    }
}

impl<L: Language> Default for CommentsBuilder<L> {
    fn default() -> Self {
        Self {
            comments: CommentsMap::new(),
            suppressed_or_skipped: FxHashSet::default(),
            suppression_comments: Vec::new(),
            global_suppression: false,
        }
    }
}

enum SourceParentheses<'a> {
    Empty,
    SourceMap {
        map: &'a TransformSourceMap,
        next: Option<DeletedRangeEntry>,
        tail: DeletedRanges<'a>,
    },
}

impl<'a> SourceParentheses<'a> {
    fn from_source_map(source_map: Option<&'a TransformSourceMap>) -> Self {
        match source_map {
            None => Self::Empty,
            Some(source_map) => {
                let mut deleted = source_map.deleted_ranges();
                SourceParentheses::SourceMap {
                    map: source_map,
                    next: deleted.next(),
                    tail: deleted,
                }
            }
        }
    }

    /// Returns where the last removed `)` after `start`, and at or before `end`, was in the
    /// transformed tree. Only considers the ranges from the cursor of
    /// [Self::r_paren_source_range] on.
    fn last_r_paren_offset(&self, start: TextSize, end: TextSize) -> Option<TextSize> {
        match self {
            SourceParentheses::Empty => None,
            SourceParentheses::SourceMap { next, tail, .. } => next
                .iter()
                .copied()
                .chain(tail.clone())
                .skip_while(|range| range.transformed <= start)
                .take_while(|range| range.transformed <= end)
                .filter(|range| range.r_paren.is_some())
                .last()
                .map(|range| range.transformed),
        }
    }

    /// Returns the range of `node` including its parentheses if any. Otherwise returns the range as is
    fn parenthesized_range<L: Language>(&self, node: &SyntaxNode<L>) -> TextRange {
        match self {
            SourceParentheses::Empty => node.text_trimmed_range(),
            SourceParentheses::SourceMap { map, .. } => map.trimmed_source_range(node),
        }
    }

    /// Tests if the next offset is at a position where the original source document used to have an `)`.
    ///
    /// Must be called with offsets in increasing order, also across calls to
    /// [Self::l_paren_source_range].
    ///
    /// Returns the source range of the `)` if there's any `)` in the deleted range at this offset. Returns `None` otherwise
    fn r_paren_source_range(&mut self, offset: TextSize) -> Option<TextRange> {
        self.deleted_range_at(offset)?.r_paren
    }

    /// Returns the source range of the last `(` in the deleted range at `offset`, if any.
    ///
    /// Must be called with offsets in increasing order, also across calls to
    /// [Self::r_paren_source_range].
    fn l_paren_source_range(&mut self, offset: TextSize) -> Option<TextRange> {
        self.deleted_range_at(offset)?.l_paren
    }

    fn deleted_range_at(&mut self, offset: TextSize) -> Option<DeletedRangeEntry> {
        match self {
            SourceParentheses::Empty => None,
            SourceParentheses::SourceMap { next, tail, .. } => {
                while let Some(range) = next {
                    #[expect(clippy::comparison_chain)]
                    if range.transformed == offset {
                        return Some(*range);
                    } else if range.transformed > offset {
                        return None;
                    } else {
                        *next = tail.next();
                    }
                }

                None
            }
        }
    }

    /// Returns the innermost ancestor of `token` that the parentheses opened by the `(` at
    /// `l_paren_source_range` enclose.
    fn inner_most_parenthesized_node<L: Language>(
        &self,
        token: &SyntaxToken<L>,
        l_paren_source_range: TextRange,
    ) -> SyntaxNode<L> {
        // A node's trimmed source range includes its own parentheses, so the first node whose
        // range covers the `(` is the node in the parentheses.
        token
            .ancestors()
            .filter(|node| !node.kind().is_list())
            .find(|node| self.parenthesized_range(node).start() <= l_paren_source_range.start())
            // SAFETY: The builder starts with a node which guarantees that every token has a parent node.
            .unwrap_or_else(|| token.parent().unwrap())
    }

    /// Returns the outermost ancestor of `node` whose source range, including parentheses, starts
    /// where the range of `node` starts.
    fn outer_most_node_at_same_start<L: Language>(&self, node: &SyntaxNode<L>) -> SyntaxNode<L> {
        let start = self.parenthesized_range(node).start();
        node.ancestors()
            .skip(1)
            .take_while(|ancestor| self.parenthesized_range(ancestor).start() == start)
            .last()
            .unwrap_or_else(|| node.clone())
    }

    /// Searches the outer most node that still is inside of the parentheses specified by the `parentheses_source_range`.
    fn outer_most_parenthesized_node<L: Language>(
        &self,
        token: &SyntaxToken<L>,
        parentheses_source_range: TextRange,
    ) -> SyntaxNode<L> {
        match self {
            SourceParentheses::Empty => token.parent().unwrap(),
            SourceParentheses::SourceMap { map, .. } => {
                debug_assert_eq!(map.source().text_slice(parentheses_source_range), ")");

                // How this works: We search the outer most node that, in the source document ends right after the `)`.
                // The issue is, it is possible that multiple nodes end right after the `)`
                //
                // ```javascript
                // !(
                //     a
                //     /* comment */
                //  )
                // ```
                // The issue is, that in the transformed document, the `ReferenceIdentifier`, `IdentifierExpression`, `UnaryExpression`, and `ExpressionStatement`
                // all end at the end position of `)`.
                // However, not all the nodes start at the same position. That's why this code also tracks the start.
                // We first find the closest node that directly ends at the position of the right paren. We then continue
                // upwards to find the most outer node that starts at the same position as that node. (In this case,
                // `ReferenceIdentifier` -> `IdentifierExpression`.
                let mut start_offset = None;
                let r_paren_source_end = parentheses_source_range.end();

                let ancestors = token.ancestors().take_while(|node| {
                    let source_range = self.parenthesized_range(node);

                    // comments cannot be attached to lists
                    if node.kind().is_list() {
                        return false;
                    }

                    if let Some(start) = start_offset {
                        TextRange::new(start, r_paren_source_end).contains_range(source_range)
                    }
                    // Greater than to guarantee that we always return at least one node AND
                    // handle the case where a node is wrapped in multiple parentheses.
                    // Take the first node that fully encloses the parentheses
                    else if source_range.end() >= r_paren_source_end {
                        start_offset = Some(source_range.start());
                        true
                    } else {
                        source_range.end() < r_paren_source_end
                    }
                });

                // SAFETY:
                // * The builder starts with a node which guarantees that every token has a parent node.
                // * The above `take_while` guarantees to return `true` for the parent of the token.
                // Thus, there's always at least one node
                ancestors.last().unwrap()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::CommentsBuilderVisitor;
    use crate::comments::{
        CommentKind, CommentPlacement, CommentStyle, CommentSuppressionTarget, CommentTextPosition,
        Comments, CommentsMap, DecoratedComment, SourceComment,
    };
    use crate::{TextSize, TransformSourceMap, TransformSourceMapBuilder};
    use biome_js_parser::{JsParserOptions, parse_module};
    use biome_js_syntax::{
        JsCallExpression, JsIdentifierExpression, JsLanguage, JsParameters,
        JsParenthesizedExpression, JsPropertyObjectMember, JsReferenceIdentifier,
        JsSequenceExpression, JsShorthandPropertyObjectMember, JsSyntaxKind, JsSyntaxNode,
        JsUnaryExpression,
    };
    use biome_rowan::syntax::SyntaxElementKey;
    use biome_rowan::{
        AstNode, BatchMutation, Direction, SyntaxNode, SyntaxNodeOptionExt, SyntaxToken,
        SyntaxTriviaPieceComments, TextRange, TriviaPiece, TriviaPieceKind, chain_trivia_pieces,
    };
    use biome_suppression::SuppressionKind;
    use std::cell::{Cell, RefCell};

    #[test]
    fn suppression_kind_is_computed_once() {
        let source = "// ordinary comment\n// biome-ignore-all format: generated\nfirst();\n// biome-ignore format: layout\nsecond();\n// biome-ignore lint: unrelated\nthird();";
        let root = parse_module(source, JsParserOptions::default()).syntax();
        let style = CountingCommentStyle::default();
        let comments = Comments::from_node(&root, &style, None);
        let ranges: Vec<_> = root
            .descendants_tokens(Direction::Next)
            .flat_map(|token| {
                token
                    .leading_trivia()
                    .pieces()
                    .chain(token.trailing_trivia().pieces())
            })
            .filter_map(|piece| piece.as_comments())
            .map(|comment| comment.text_range())
            .collect();
        let kinds = [
            None,
            Some(SuppressionKind::All),
            Some(SuppressionKind::Classic),
            None,
        ];
        assert_eq!(ranges.len(), kinds.len());

        for _ in 0..3 {
            for node in root.descendants() {
                comments.is_suppressed(&node);
                assert!(comments.is_global_suppressed(&node));
            }
            for (&range, kind) in ranges.iter().zip(&kinds).rev() {
                assert_eq!(comments.suppression_kind(range), kind.as_ref());
                assert_eq!(
                    comments.suppression_kind(TextRange::empty(range.start())),
                    None
                );
            }
        }
        assert_eq!(style.kind_calls.get(), 4);
        assert_eq!(style.targets.get(), 1);
        assert_eq!(comments.leading_comments(&root).len(), 2);
    }

    #[test]
    fn suppressed_nodes_and_skipped_tokens_remain_distinct() {
        let suppression = "// biome-ignore format: layout";
        let root = JsSyntaxNode::new_detached(
            JsSyntaxKind::JS_MODULE,
            [
                Some(
                    JsSyntaxNode::new_detached(
                        JsSyntaxKind::JS_EXPRESSION_STATEMENT,
                        [Some(
                            SyntaxToken::new_detached(
                                JsSyntaxKind::IDENT,
                                &std::format!("{suppression}\nx"),
                                [
                                    TriviaPiece::single_line_comment(TextSize::of(suppression)),
                                    TriviaPiece::newline(1),
                                ],
                                [],
                            )
                            .into(),
                        )],
                    )
                    .into(),
                ),
                Some(
                    JsSyntaxNode::new_detached(
                        JsSyntaxKind::JS_EXPRESSION_STATEMENT,
                        [Some(
                            SyntaxToken::new_detached(
                                JsSyntaxKind::IDENT,
                                "?y",
                                [TriviaPiece::new(TriviaPieceKind::Skipped, 1)],
                                [],
                            )
                            .into(),
                        )],
                    )
                    .into(),
                ),
            ],
        );
        let comments = Comments::from_node(&root, &TestCommentStyle::default(), None);
        let mut nodes = root.children();
        let suppressed = nodes.next().unwrap();
        let with_skipped = nodes.next().unwrap();

        assert!(comments.is_suppressed(&suppressed));
        assert!(!comments.has_skipped(&suppressed.first_token().unwrap()));
        assert!(!comments.is_suppressed(&with_skipped));
        assert!(comments.has_skipped(&with_skipped.first_token().unwrap()));
        assert!(!comments.has_comments(&with_skipped));
        assert!(!comments.is_suppressed(&root));
        assert!(!comments.is_global_suppressed(&root));
    }

    #[test]
    fn suppression_target_is_independent_of_placement() {
        let root = parse_module(
            "first();\n// biome-ignore format: layout\nsecond();",
            JsParserOptions::default(),
        )
        .syntax();
        let statements: Vec<_> = root
            .descendants()
            .filter(|node| node.kind() == JsSyntaxKind::JS_EXPRESSION_STATEMENT)
            .collect();
        for explicit_target in [false, true] {
            let style = CountingCommentStyle {
                explicit_target,
                ..Default::default()
            };
            let comments = Comments::from_node(&root, &style, None);
            assert!(comments.has_trailing_comments(&statements[0]));
            assert!(!comments.has_comments(&statements[1]));
            assert_eq!(comments.is_suppressed(&statements[0]), !explicit_target);
            assert_eq!(comments.is_suppressed(&statements[1]), explicit_target);
            assert!(!comments.is_global_suppressed(&root));
            assert_eq!(style.kind_calls.get(), 1);
            assert_eq!(style.targets.get(), 1);
        }
    }

    #[derive(Default)]
    struct CountingCommentStyle {
        kind_calls: Cell<usize>,
        targets: Cell<usize>,
        explicit_target: bool,
    }

    impl CommentStyle for CountingCommentStyle {
        type Language = JsLanguage;

        fn suppression_kind(
            &self,
            comment: &DecoratedComment<JsLanguage>,
        ) -> Option<SuppressionKind> {
            self.kind_calls.set(self.kind_calls.get() + 1);
            TestCommentStyle::default().suppression_kind(comment)
        }

        fn suppression_target(
            &self,
            comment: &DecoratedComment<JsLanguage>,
        ) -> CommentSuppressionTarget<JsLanguage> {
            assert_eq!(comment.suppression_kind(), Some(&SuppressionKind::Classic));
            self.targets.set(self.targets.get() + 1);
            if self.explicit_target {
                CommentSuppressionTarget::Node(comment.following_node().unwrap().clone())
            } else {
                CommentSuppressionTarget::CommentPlacement
            }
        }

        fn get_comment_kind(_: &SyntaxTriviaPieceComments<JsLanguage>) -> CommentKind {
            CommentKind::Line
        }

        fn place_comment(
            &self,
            comment: DecoratedComment<JsLanguage>,
        ) -> CommentPlacement<JsLanguage> {
            if let Some(preceding) = comment.preceding_node() {
                CommentPlacement::trailing(preceding.clone(), comment)
            } else {
                CommentPlacement::Default(comment)
            }
        }
    }

    #[test]
    fn leading_comment() {
        let (root, decorated, comments) = extract_comments(
            r#"const foo = {
  a: 'a',
  /* comment for this line */
  b
};"#,
        );

        assert_eq!(decorated.len(), 1);

        let comment = decorated.last().unwrap();

        assert_eq!(comment.text_position(), CommentTextPosition::OwnLine);
        assert_eq!(comment.lines_before(), 1);
        assert_eq!(comment.lines_after(), 1);
        assert_eq!(
            comment
                .preceding_node()
                .map(|node| node.text_trimmed().to_string())
                .as_deref(),
            Some("a: 'a'")
        );
        assert_eq!(
            comment
                .following_node()
                .map(|node| node.text_trimmed().to_string())
                .as_deref(),
            Some("b")
        );
        assert_eq!(
            comment.enclosing_node().kind(),
            JsSyntaxKind::JS_OBJECT_EXPRESSION
        );

        let b = root
            .descendants()
            .find_map(JsShorthandPropertyObjectMember::cast)
            .unwrap();

        assert!(!comments.leading(&b.syntax().key()).is_empty());
    }

    #[test]
    fn trailing_comment() {
        let (root, decorated, comments) = extract_comments(
            r#"const foo = {
  a: 'a' /* comment for this line */,
  b
};"#,
        );

        assert_eq!(decorated.len(), 1);

        let comment = decorated.last().unwrap();

        assert_eq!(comment.text_position(), CommentTextPosition::SameLine);
        assert_eq!(comment.lines_after(), 0);
        assert_eq!(comment.lines_before(), 0);
        assert_eq!(
            comment
                .preceding_node()
                .map(|node| node.text_trimmed().to_string())
                .as_deref(),
            Some("a: 'a'")
        );
        assert_eq!(
            comment
                .following_node()
                .map(|node| node.text_trimmed().to_string())
                .as_deref(),
            Some("b")
        );
        assert_eq!(
            comment.enclosing_node().kind(),
            JsSyntaxKind::JS_OBJECT_EXPRESSION
        );

        let a = root
            .descendants()
            .find_map(JsPropertyObjectMember::cast)
            .unwrap();

        assert!(!comments.trailing(&a.syntax().key()).is_empty());
    }

    #[test]
    fn end_of_line_comment() {
        let (root, decorated, comments) = extract_comments(
            r#"const foo = {
  a: 'a', /* comment for this line */
  b
};"#,
        );

        assert_eq!(decorated.len(), 1);

        let comment = decorated.last().unwrap();

        assert_eq!(comment.text_position(), CommentTextPosition::EndOfLine);
        assert_eq!(comment.lines_before(), 0);
        assert_eq!(comment.lines_after(), 1);
        assert_eq!(
            comment
                .preceding_node()
                .map(|node| node.text_trimmed().to_string())
                .as_deref(),
            Some("a: 'a'")
        );
        assert_eq!(
            comment
                .following_node()
                .map(|node| node.text_trimmed().to_string())
                .as_deref(),
            Some("b")
        );
        assert_eq!(
            comment.enclosing_node().kind(),
            JsSyntaxKind::JS_OBJECT_EXPRESSION
        );

        let a = root
            .descendants()
            .find_map(JsPropertyObjectMember::cast)
            .unwrap();

        assert!(!comments.trailing(&a.syntax().key()).is_empty());
    }

    #[test]
    fn comment_in_front_of_comment_free_node() {
        let (root, decorated, comments) = extract_comments("call(/* comment */ argument);");

        assert_eq!(decorated.len(), 1);

        let comment = decorated.last().unwrap();

        assert_eq!(comment.text_position(), CommentTextPosition::SameLine);
        assert_eq!(comment.lines_before(), 0);
        assert_eq!(comment.lines_after(), 0);
        assert_eq!(comment.preceding_node(), None);
        assert_eq!(
            comment
                .following_node()
                .map(|node| node.text_trimmed().to_string())
                .as_deref(),
            Some("argument")
        );
        assert_eq!(
            comment
                .following_token()
                .map(|token| token.text_trimmed().to_string())
                .as_deref(),
            Some("argument")
        );
        assert_eq!(
            comment.enclosing_node().kind(),
            JsSyntaxKind::JS_CALL_ARGUMENTS
        );

        let argument = root
            .descendants()
            .filter_map(JsIdentifierExpression::cast)
            .last()
            .unwrap();

        assert!(!comments.leading(&argument.syntax().key()).is_empty());
    }

    #[test]
    fn comment_behind_comment_free_node() {
        let (root, decorated, comments) = extract_comments(
            r#"call(first(1, 2)
  /* comment */
);"#,
        );

        assert_eq!(decorated.len(), 1);

        let comment = decorated.last().unwrap();

        assert_eq!(comment.text_position(), CommentTextPosition::OwnLine);
        assert_eq!(comment.lines_before(), 1);
        assert_eq!(comment.lines_after(), 1);
        assert_eq!(
            comment
                .preceding_node()
                .map(|node| node.text_trimmed().to_string())
                .as_deref(),
            Some("first(1, 2)")
        );
        assert_eq!(comment.following_node(), None);
        assert_eq!(
            comment
                .following_token()
                .map(|token| token.text_trimmed().to_string())
                .as_deref(),
            Some(")")
        );
        assert_eq!(
            comment.enclosing_node().kind(),
            JsSyntaxKind::JS_CALL_ARGUMENTS
        );

        let first = root
            .descendants()
            .filter_map(JsCallExpression::cast)
            .last()
            .unwrap();

        assert!(!comments.trailing(&first.syntax().key()).is_empty());
    }

    #[test]
    fn comment_behind_line_break_of_comment_free_node() {
        let comment = "/* comment */";
        let root = JsSyntaxNode::new_detached(
            JsSyntaxKind::JS_MODULE,
            [
                Some(
                    JsSyntaxNode::new_detached(
                        JsSyntaxKind::JS_EXPRESSION_STATEMENT,
                        [Some(
                            SyntaxToken::new_detached(
                                JsSyntaxKind::IDENT,
                                "first\n",
                                [],
                                [TriviaPiece::newline(1)],
                            )
                            .into(),
                        )],
                    )
                    .into(),
                ),
                Some(
                    JsSyntaxNode::new_detached(
                        JsSyntaxKind::JS_EXPRESSION_STATEMENT,
                        [Some(
                            SyntaxToken::new_detached(
                                JsSyntaxKind::IDENT,
                                &std::format!("{comment} second"),
                                [
                                    TriviaPiece::multi_line_comment(TextSize::of(comment)),
                                    TriviaPiece::whitespace(1),
                                ],
                                [],
                            )
                            .into(),
                        )],
                    )
                    .into(),
                ),
            ],
        );

        let (decorated, comments) = extract_comments_from_node(&root);

        assert_eq!(decorated.len(), 1);

        let comment = decorated.last().unwrap();

        assert_eq!(comment.text_position(), CommentTextPosition::OwnLine);
        assert_eq!(comment.lines_before(), 1);
        assert_eq!(comment.lines_after(), 0);
        assert_eq!(comment.preceding_node(), root.first_child().as_ref());
        assert_eq!(comment.following_node(), root.last_child().as_ref());

        let second = root.last_child().unwrap();

        assert!(!comments.leading(&second.key()).is_empty());
    }

    #[test]
    fn dangling_arrow() {
        let (root, decorated_comments, comments) = extract_comments("(/* comment */)  => true");

        assert_eq!(decorated_comments.len(), 1);

        let decorated = &decorated_comments[0];
        assert_eq!(decorated.text_position(), CommentTextPosition::SameLine);
        assert_eq!(decorated.lines_before(), 0);
        assert_eq!(decorated.lines_after(), 0);
        assert_eq!(decorated.preceding_node(), None);
        assert_eq!(decorated.following_node(), None);
        assert_eq!(
            decorated.enclosing_node().kind(),
            JsSyntaxKind::JS_PARAMETERS
        );

        let parameters = root.descendants().find_map(JsParameters::cast).unwrap();
        assert!(!comments.dangling(&parameters.syntax().key()).is_empty());
    }

    #[test]
    fn dangling_comments() {
        let (root, decorated_comments, comments) = extract_comments(
            r#"
            function (/* test */) {}
            "#,
        );

        assert_eq!(decorated_comments.len(), 1);

        let decorated = &decorated_comments[0];
        assert_eq!(decorated.text_position(), CommentTextPosition::SameLine);
        assert_eq!(decorated.lines_before(), 0);
        assert_eq!(decorated.lines_after(), 0);
        assert_eq!(decorated.preceding_node(), None);
        assert_eq!(decorated.following_node(), None);
        assert_eq!(
            decorated.enclosing_node().kind(),
            JsSyntaxKind::JS_PARAMETERS
        );

        let parameters = root.descendants().find_map(JsParameters::cast).unwrap();
        assert!(!comments.dangling(&parameters.syntax().key()).is_empty());
    }

    #[test]
    fn r_paren() {
        let source = r#"!(
    a
    /* comment */
)
/* comment */
b;"#;

        let root = parse_module(source, JsParserOptions::default()).syntax();

        let mut source_map_builder = TransformSourceMapBuilder::new(&root);
        let l_paren_range = TextRange::new(TextSize::from(1), TextSize::from(2));
        let r_paren_range = TextRange::new(TextSize::from(27), TextSize::from(28));

        assert_eq!(&source[l_paren_range], "(");
        assert_eq!(&source[r_paren_range], ")");

        source_map_builder.add_deleted_l_paren(l_paren_range);
        source_map_builder.add_deleted_r_paren(r_paren_range);
        source_map_builder.extend_trimmed_node_range(
            TextRange::new(TextSize::from(7), TextSize::from(8)),
            TextRange::new(l_paren_range.start(), r_paren_range.end()),
        );

        let source_map = source_map_builder.finish();

        // A lot of code that simply removes the parenthesized expression and moves the parens
        // trivia to the identifiers leading / trailing trivia.
        let parenthesized = root
            .descendants()
            .find_map(JsParenthesizedExpression::cast)
            .unwrap();

        let reference_identifier = root
            .descendants()
            .find_map(JsReferenceIdentifier::cast)
            .unwrap();

        let mut mutation = BatchMutation::new(root);

        let identifier_expression =
            JsIdentifierExpression::cast(parenthesized.expression().unwrap().into_syntax())
                .unwrap();
        let l_paren = parenthesized.l_paren_token().unwrap();
        let r_paren = parenthesized.r_paren_token().unwrap();

        let identifier_token = reference_identifier.value_token().unwrap();
        let new_identifier_token = identifier_token
            .prepend_trivia_pieces(chain_trivia_pieces(
                l_paren.leading_trivia().pieces(),
                l_paren.trailing_trivia().pieces(),
            ))
            .append_trivia_pieces(chain_trivia_pieces(
                r_paren.leading_trivia().pieces(),
                r_paren.trailing_trivia().pieces(),
            ));

        let new_reference_identifier = reference_identifier.with_value_token(new_identifier_token);

        let new_identifier_expression = identifier_expression.with_name(new_reference_identifier);

        mutation.replace_element_discard_trivia(
            parenthesized.into_syntax().into(),
            new_identifier_expression.into_syntax().into(),
        );

        let transformed = mutation.commit();

        let style = TestCommentStyle::default();
        let comments_builder = CommentsBuilderVisitor::new(&style, Some(&source_map));
        let comments = comments_builder.visit(&transformed).comments;

        let decorated_comments = style.finish();

        assert_eq!(decorated_comments.len(), 2);

        let argument_trailing = &decorated_comments[0];
        assert_eq!(
            argument_trailing.text_position(),
            CommentTextPosition::OwnLine
        );
        assert_eq!(argument_trailing.lines_before(), 1);
        assert_eq!(argument_trailing.lines_after(), 1);
        assert_eq!(
            argument_trailing
                .preceding_node()
                .map(|preceding| preceding.kind()),
            Some(JsSyntaxKind::JS_IDENTIFIER_EXPRESSION)
        );
        assert_eq!(argument_trailing.following_node(), None);
        assert_eq!(
            argument_trailing.enclosing_node().kind(),
            JsSyntaxKind::JS_UNARY_EXPRESSION
        );
        // The `)` follows the comment and the line break after it.
        assert_eq!(
            argument_trailing.removed_r_paren_offset(),
            Some(argument_trailing.piece().text_range().end() + TextSize::from(1))
        );
        assert_eq!(argument_trailing.parenthesized_node_before(), None);

        let identifier_leading = &decorated_comments[1];
        assert_eq!(
            identifier_leading.text_position(),
            CommentTextPosition::OwnLine
        );
        assert_eq!(identifier_leading.lines_before(), 1);
        assert_eq!(identifier_leading.lines_after(), 1);
        assert_eq!(
            identifier_leading.preceding_node().map(SyntaxNode::kind),
            Some(JsSyntaxKind::JS_EXPRESSION_STATEMENT)
        );
        assert_eq!(
            identifier_leading.following_node().map(SyntaxNode::kind),
            Some(JsSyntaxKind::JS_EXPRESSION_STATEMENT)
        );
        assert_eq!(
            identifier_leading.enclosing_node().kind(),
            JsSyntaxKind::JS_MODULE
        );
        assert!(!identifier_leading.is_before_removed_r_paren());
        assert_eq!(
            identifier_leading
                .parenthesized_node_before()
                .map(SyntaxNode::kind),
            Some(JsSyntaxKind::JS_IDENTIFIER_EXPRESSION)
        );

        let unary = transformed
            .descendants()
            .find_map(JsUnaryExpression::cast)
            .unwrap();
        assert!(
            !comments
                .trailing(&unary.argument().unwrap().syntax().key())
                .is_empty()
        );
    }

    #[test]
    fn comment_only_program() {
        let (root, decorated, comments) = extract_comments(
            r#"/* test */

/* test */"#,
        );

        assert_eq!(decorated.len(), 2);

        let first = &decorated[0];
        assert_eq!(first.text_position(), CommentTextPosition::EndOfLine);
        assert_eq!(first.lines_before(), 0);
        assert_eq!(first.lines_after(), 2);
        assert_eq!(first.preceding_node(), None);
        assert_eq!(
            first.following_node().map(SyntaxNode::kind),
            Some(JsSyntaxKind::JS_MODULE)
        );
        assert_eq!(first.enclosing_node().kind(), JsSyntaxKind::JS_MODULE);

        let second = &decorated[1];
        assert_eq!(second.text_position(), CommentTextPosition::OwnLine);
        assert_eq!(second.lines_before(), 2);
        assert_eq!(second.lines_after(), 0);
        assert_eq!(second.preceding_node(), None);
        assert_eq!(
            first.following_node().map(SyntaxNode::kind),
            Some(JsSyntaxKind::JS_MODULE)
        );
        assert_eq!(second.enclosing_node().kind(), JsSyntaxKind::JS_MODULE);

        assert!(!comments.leading(&root.key()).is_empty());
    }

    #[test]
    fn r_paren_inside_list() {
        let (root, decorated, comments) = extract_comments(r#"console.log((a,b/* comment */));"#);
        assert_eq!(decorated.len(), 1);
        let comment = &decorated[0];
        assert_eq!(comment.text_position(), CommentTextPosition::SameLine);
        assert_eq!(comment.lines_before(), 0);
        assert_eq!(comment.lines_after(), 0);
        assert_eq!(
            comment.preceding_node().kind().unwrap(),
            JsSyntaxKind::JS_SEQUENCE_EXPRESSION
        );
        assert_eq!(comment.following_node(), None);
        assert_eq!(
            comment.enclosing_node().kind(),
            JsSyntaxKind::JS_PARENTHESIZED_EXPRESSION
        );

        let sequence = root
            .descendants()
            .find_map(JsSequenceExpression::cast)
            .unwrap();

        assert!(!comments.trailing(&sequence.syntax().key()).is_empty());
    }

    /// Comments between the children of a list that is the formatted root are
    /// enclosed by the list itself, and the surrounding children are siblings.
    #[test]
    fn list_as_sub_tree_root() {
        let root = parse_module(
            "function test() {\n\tfirst();\n\n\t// comment\n\tsecond();\n}",
            JsParserOptions::default(),
        )
        .syntax();

        let list = root
            .descendants()
            .find(|node| node.kind() == JsSyntaxKind::JS_STATEMENT_LIST)
            .unwrap();

        let (decorated, _) = extract_comments_from_node(&list);

        assert_eq!(decorated.len(), 1);
        let comment = &decorated[0];
        assert_eq!(comment.enclosing_node(), &list);
        assert_eq!(
            comment.preceding_node().and_then(|node| node.parent()),
            Some(list.clone())
        );
        assert_eq!(
            comment.following_node().and_then(|node| node.parent()),
            Some(list)
        );
    }

    /// Comments before the first token of a sub-tree root become leading
    /// comments of the root without going through the placement rules.
    #[test]
    fn sub_tree_root_leading_comments() {
        let root = parse_module(
            "// comment\nif (a) {\n\tb();\n}",
            JsParserOptions::default(),
        )
        .syntax();

        let if_statement = root
            .descendants()
            .find(|node| node.kind() == JsSyntaxKind::JS_IF_STATEMENT)
            .unwrap();

        let (decorated, comments) = extract_comments_from_node(&if_statement);

        assert!(decorated.is_empty());
        assert_eq!(comments.leading(&if_statement.key()).len(), 1);
    }

    /// Comments before the first child of a list root are attached to that
    /// child, because list format rules never print their own comments.
    #[test]
    fn list_root_leading_comments() {
        let root = parse_module(
            "function test() {\n\t// comment\n\tfirst();\n\tsecond();\n}",
            JsParserOptions::default(),
        )
        .syntax();

        let list = root
            .descendants()
            .find(|node| node.kind() == JsSyntaxKind::JS_STATEMENT_LIST)
            .unwrap();
        let first_statement = list.first_child().unwrap();

        let (decorated, comments) = extract_comments_from_node(&list);

        assert_eq!(decorated.len(), 1);
        assert!(comments.leading(&list.key()).is_empty());
        assert_eq!(comments.leading(&first_statement.key()).len(), 1);
    }

    /// A parentless root keeps the full-document behavior: its leading
    /// comments still go through the placement rules.
    #[test]
    fn parentless_root_leading_comments() {
        let root = parse_module(
            "// comment\nif (a) {\n\tb();\n}",
            JsParserOptions::default(),
        )
        .syntax();

        let (decorated, comments) = extract_comments_from_node(&root);

        assert_eq!(decorated.len(), 1);
        assert!(comments.leading(&root.key()).is_empty());
    }

    #[test]
    fn skipped_trivia_without_comments_is_collected() {
        let root = JsSyntaxNode::new_detached(
            JsSyntaxKind::JS_MODULE,
            [Some(
                SyntaxToken::new_detached(
                    JsSyntaxKind::IDENT,
                    "?value",
                    [TriviaPiece::new(TriviaPieceKind::Skipped, 1)],
                    [],
                )
                .into(),
            )],
        );
        let token = root.first_token().unwrap();
        let style = TestCommentStyle::default();
        let comments = Comments::from_node(&root, &style, None);

        assert!(comments.has_skipped(&token));
        assert!(!comments.is_suppressed(&root));
    }

    fn extract_comments_from_node(
        root: &JsSyntaxNode,
    ) -> (
        Vec<DecoratedComment<JsLanguage>>,
        CommentsMap<SyntaxElementKey, SourceComment<JsLanguage>>,
    ) {
        let style = TestCommentStyle::default();
        let builder = CommentsBuilderVisitor::new(&style, None);
        let comments = builder.visit(root).comments;
        (style.finish(), comments)
    }

    fn extract_comments(
        source: &str,
    ) -> (
        JsSyntaxNode,
        Vec<DecoratedComment<JsLanguage>>,
        CommentsMap<SyntaxElementKey, SourceComment<JsLanguage>>,
    ) {
        extract_with_source_map(source, None)
    }

    fn extract_with_source_map(
        source: &str,
        source_map: Option<&TransformSourceMap>,
    ) -> (
        JsSyntaxNode,
        Vec<DecoratedComment<JsLanguage>>,
        CommentsMap<SyntaxElementKey, SourceComment<JsLanguage>>,
    ) {
        let tree = parse_module(source, JsParserOptions::default());

        let style = TestCommentStyle::default();
        let builder = CommentsBuilderVisitor::new(&style, source_map);
        let comments = builder.visit(&tree.syntax()).comments;

        (tree.syntax(), style.finish(), comments)
    }

    #[derive(Default)]
    struct TestCommentStyle {
        recorded_comments: RefCell<Vec<DecoratedComment<JsLanguage>>>,
    }

    impl CommentStyle for TestCommentStyle {
        type Language = JsLanguage;

        fn get_comment_kind(_: &SyntaxTriviaPieceComments<Self::Language>) -> CommentKind {
            CommentKind::Block
        }

        fn place_comment(
            &self,
            comment: DecoratedComment<Self::Language>,
        ) -> CommentPlacement<Self::Language> {
            self.recorded_comments.borrow_mut().push(comment.clone());

            CommentPlacement::Default(comment)
        }
    }

    impl TestCommentStyle {
        fn finish(self) -> Vec<DecoratedComment<JsLanguage>> {
            self.recorded_comments.take()
        }
    }
}
