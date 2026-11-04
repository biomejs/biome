use crate::{
    GreenNode, Language, NodeOrToken, ParsedChildren, SyntaxFactory, SyntaxKind, SyntaxNode,
    cow_mut::CowMut,
    green::{CacheChild, CurrentArena, NodeCache, NodeCacheNodeEntryMut},
    syntax::TriviaPiece,
};
use std::{marker::PhantomData, num::NonZeroUsize};

/// A checkpoint for maybe wrapping a node. See `GreenNodeBuilder::checkpoint` for details.
#[derive(Clone, Copy, Debug)]
pub struct Checkpoint(NonZeroUsize);

impl Checkpoint {
    fn new(inner: usize) -> Self {
        Self(NonZeroUsize::new(inner + 1).unwrap())
    }

    fn into_inner(self) -> usize {
        self.0.get() - 1
    }
}

/// A builder for a syntax tree.
///
/// The builder allocates the elements of the tree in an arena of its own, which the tree keeps
/// alive. See `green/arena.rs`.
#[derive(Debug)]
pub struct TreeBuilder<'cache, L: Language, S: SyntaxFactory<Kind = L::Kind>> {
    /// Declared before `cache` so that the children drop before an owned cache, which
    /// keeps the borrowed children from outliving it.
    children: Vec<CacheChild>,
    cache: CowMut<'cache, NodeCache>,
    parents: Vec<(L::Kind, usize)>,
    ph: PhantomData<S>,
}

impl<L: Language, S: SyntaxFactory<Kind = L::Kind>> Default for TreeBuilder<'_, L, S> {
    fn default() -> Self {
        let mut cache: CowMut<'_, NodeCache> = CowMut::default();
        cache.begin_build();
        Self {
            cache,
            parents: Vec::default(),
            children: Vec::default(),
            ph: PhantomData,
        }
    }
}

impl<L: Language, S: SyntaxFactory<Kind = L::Kind>> TreeBuilder<'_, L, S> {
    /// Creates new builder.
    pub fn new() -> TreeBuilder<'static, L, S> {
        TreeBuilder::default()
    }

    /// Reusing a `NodeCache` between different [TreeBuilder]s reuses the memory of its tables.
    /// Elements are only shared within a tree.
    pub fn with_cache(cache: &mut NodeCache) -> TreeBuilder<'_, L, S> {
        cache.begin_build();
        TreeBuilder {
            cache: CowMut::Borrowed(cache),
            parents: Vec::new(),
            children: Vec::new(),
            ph: PhantomData,
        }
    }

    /// Method to quickly wrap a tree with a node.
    ///
    /// ```ignore
    /// TreeBuilder::<RawLanguage>::wrap_with_node(RawSyntaxKind(0), |builder| {
    ///     builder.token(RawSyntaxKind(1), "let");
    /// });
    /// ```
    pub fn wrap_with_node<F>(kind: L::Kind, build: F) -> SyntaxNode<L>
    where
        F: Fn(&mut Self),
    {
        let mut builder = TreeBuilder::<L, S>::new();
        builder.start_node(kind);
        build(&mut builder);
        builder.finish_node();
        builder.finish()
    }

    /// Adds new token to the current branch.
    #[inline]
    pub fn token(&mut self, kind: L::Kind, text: &str) -> &mut Self {
        let token = self.cache.token(kind.to_raw(), text);
        self.children.push(token);
        self
    }

    /// Adds new token to the current branch.
    // TODO: This should return &mut Self for consistency with `token`
    #[inline]
    pub fn token_with_trivia(
        &mut self,
        kind: L::Kind,
        text: &str,
        leading: &[TriviaPiece],
        trailing: &[TriviaPiece],
    ) {
        let token = self
            .cache
            .token_with_trivia(kind.to_raw(), text, leading, trailing);
        self.children.push(token);
    }

    /// Start new node and make it current.
    #[inline]
    pub fn start_node(&mut self, kind: L::Kind) -> &mut Self {
        let len = self.children.len();
        self.parents.push((kind, len));
        self
    }

    /// Finish current branch and restore previous
    /// branch as current.
    #[inline]
    pub fn finish_node(&mut self) -> &mut Self {
        let (kind, first_child) = self.parents.pop().unwrap();
        let raw_kind = kind.to_raw();

        let slots = &self.children[first_child..];
        let (node_entry, arena) = self.cache.node(raw_kind, slots);

        let mut build_node = || {
            let children = ParsedChildren::new(&mut self.children, first_child);

            let _current = CurrentArena::enter(arena);
            S::make_syntax(kind, children).into_green()
        };

        let node = match node_entry {
            NodeCacheNodeEntryMut::NoCache => CacheChild::owned(build_node().into()),
            NodeCacheNodeEntryMut::Vacant(entry) => entry.cache(build_node()),
            NodeCacheNodeEntryMut::Cached(cached) => {
                // SAFETY: The cache only returns a cached node if no child has the uncached
                // hash. None of the children owns its element, so skipping their `Drop` leaks
                // nothing.
                #[expect(unsafe_code)]
                unsafe {
                    self.children.set_len(first_child)
                };
                cached.into_child()
            }
        };

        self.children.push(node);
        self
    }

    /// Prepare for maybe wrapping the next node.
    /// The way wrapping works is that you first of all get a checkpoint,
    /// then you place all tokens you want to wrap, and then *maybe* call
    /// `start_node_at`.
    /// Example:
    /// ```rust
    /// # use biome_rowan::raw_language::{RawLanguage, RawLanguageKind, RawSyntaxTreeBuilder};
    /// # const PLUS: RawLanguageKind = RawLanguageKind::PLUS_TOKEN;
    /// # const OPERATION: RawLanguageKind = RawLanguageKind::ROOT;
    /// # struct Parser;
    /// # impl Parser {
    /// #     fn peek(&self) -> Option<RawLanguageKind> { None }
    /// #     fn parse_expr(&mut self) {}
    /// # }
    /// # let mut builder = RawSyntaxTreeBuilder::new();
    /// # let mut parser = Parser;
    /// let checkpoint = builder.checkpoint();
    /// parser.parse_expr();
    /// if parser.peek() == Some(PLUS) {
    ///     // 1 + 2 = Add(1, 2)
    ///     builder.start_node_at(checkpoint, OPERATION);
    ///     parser.parse_expr();
    ///     builder.finish_node();
    /// }
    /// ```
    #[inline]
    pub fn checkpoint(&self) -> Checkpoint {
        Checkpoint::new(self.children.len())
    }

    /// Wrap the previous branch marked by `checkpoint` in a new branch and
    /// make it current.
    #[inline]
    pub fn start_node_at(&mut self, checkpoint: Checkpoint, kind: L::Kind) {
        let checkpoint = checkpoint.into_inner();
        assert!(
            checkpoint <= self.children.len(),
            "checkpoint no longer valid, was finish_node called early?"
        );

        if let Some(&(_, first_child)) = self.parents.last() {
            assert!(
                checkpoint >= first_child,
                "checkpoint no longer valid, was an unmatched start_node_at called?"
            );
        }

        self.parents.push((kind, checkpoint));
    }

    /// Complete tree building. Make sure that
    /// `start_node_at` and `finish_node` calls
    /// are paired!
    #[inline]
    #[must_use]
    pub fn finish(mut self) -> SyntaxNode<L> {
        SyntaxNode::new_root(self.finish_green())
    }

    /// Ends the build and returns the root, which keeps the arena of the build alive.
    #[must_use]
    pub(crate) fn finish_green(&mut self) -> GreenNode {
        assert_eq!(self.children.len(), 1);
        let root = match self.children.pop().unwrap().into_element() {
            NodeOrToken::Node(node) => node,
            _ => panic!(),
        };
        let arena = self.cache.end_build().expect("the build already ended");
        // The handles to the elements of the build weren't counted while it was open; the root
        // is the only one left outside them.
        if root.count_field() == arena.arena().tag() {
            arena.arena().retain();
        }
        root
    }
}

impl<L: Language, S: SyntaxFactory<Kind = L::Kind>> Drop for TreeBuilder<'_, L, S> {
    fn drop(&mut self) {
        // An unfinished build: discard the uncounted handles before the arena closes.
        self.children.clear();
        drop(self.cache.end_build());
    }
}

#[cfg(test)]
mod tests {
    use crate::green::GreenElementRef;
    use crate::raw_language::{RawLanguageKind, RawSyntaxTreeBuilder};
    use crate::{NodeCache, NodeOrToken};

    // Builds a "Condition" like structure where the closing ) is missing
    fn build_condition_with_missing_closing_parenthesis(builder: &mut RawSyntaxTreeBuilder) {
        builder.start_node(RawLanguageKind::CONDITION);

        builder.token(RawLanguageKind::L_PAREN_TOKEN, "(");

        builder.start_node(RawLanguageKind::LITERAL_EXPRESSION);
        builder.token(RawLanguageKind::STRING_TOKEN, "a");
        builder.finish_node();

        // missing )

        builder.finish_node();
    }

    #[test]
    fn caches_identical_nodes_with_empty_slots() {
        let mut builder = RawSyntaxTreeBuilder::new();

        builder.start_node(RawLanguageKind::ROOT); // Root
        build_condition_with_missing_closing_parenthesis(&mut builder);
        build_condition_with_missing_closing_parenthesis(&mut builder);
        builder.finish_node();

        let root = builder.finish_green();
        let root = root.as_ref();

        let first = root.children().next().unwrap();
        let last = root.children().next_back().unwrap();

        assert_eq!(first.element(), last.element());
        assert_same_elements(first.element(), last.element());
    }

    #[test]
    fn doesnt_cache_node_if_empty_slots_differ() {
        let mut builder = RawSyntaxTreeBuilder::new();

        builder.start_node(RawLanguageKind::ROOT); // Root
        build_condition_with_missing_closing_parenthesis(&mut builder); // misses the ')'

        // Create a well formed condition
        builder.start_node(RawLanguageKind::CONDITION);

        builder.token(RawLanguageKind::L_PAREN_TOKEN, "(");

        builder.start_node(RawLanguageKind::LITERAL_EXPRESSION);
        builder.token(RawLanguageKind::STRING_TOKEN, "a");
        builder.finish_node();

        // missing )
        builder.token(RawLanguageKind::R_PAREN_TOKEN, ")");

        builder.finish_node();

        // finish root
        builder.finish_node();

        let root = builder.finish_green();
        let root = root.as_ref();
        let first_condition = root.children().next().unwrap();
        let last_condition = root.children().next_back().unwrap();

        assert_ne!(first_condition.element(), last_condition.element());
    }

    fn build_literal_list(builder: &mut RawSyntaxTreeBuilder, literals: &[&str]) {
        builder.start_node(RawLanguageKind::ROOT);
        for literal in literals {
            builder.start_node(RawLanguageKind::LITERAL_EXPRESSION);
            builder.token(RawLanguageKind::STRING_TOKEN, literal);
            builder.finish_node();
        }
        builder.finish_node();
    }

    #[test]
    fn trees_outlive_entries_evicted_from_a_reused_cache() {
        let mut cache = NodeCache::default();

        let mut builder = RawSyntaxTreeBuilder::with_cache(&mut cache);
        build_literal_list(&mut builder, &["a", "b"]);
        let first = builder.finish();

        // Doesn't use `a`, so the cache evicts it when the builder finishes.
        let mut builder = RawSyntaxTreeBuilder::with_cache(&mut cache);
        build_literal_list(&mut builder, &["b", "c"]);
        let second = builder.finish();

        drop(cache);

        assert_eq!(first.to_string(), "ab");
        assert_eq!(second.to_string(), "bc");
    }

    #[test]
    fn drops_unfinished_builder_with_owned_and_cached_children() {
        let mut cache = NodeCache::default();

        let mut builder = RawSyntaxTreeBuilder::with_cache(&mut cache);
        builder.start_node(RawLanguageKind::ROOT);
        // A node with more than three children isn't cached, so the builder owns it.
        build_literal_list(&mut builder, &["a", "b", "c", "d"]);
        builder.start_node(RawLanguageKind::LITERAL_EXPRESSION);
        builder.token(RawLanguageKind::STRING_TOKEN, "a");
        builder.finish_node();
        drop(builder);

        let mut builder = RawSyntaxTreeBuilder::with_cache(&mut cache);
        build_literal_list(&mut builder, &["a", "b", "c", "d"]);
        assert_eq!(builder.finish().to_string(), "abcd");

        let mut builder = RawSyntaxTreeBuilder::new();
        builder.start_node(RawLanguageKind::ROOT);
        build_literal_list(&mut builder, &["a", "b", "c", "d"]);
        builder.token(RawLanguageKind::STRING_TOKEN, "a");
        drop(builder);
    }

    #[test]
    fn handles_taken_from_a_tree_outlive_it() {
        let mut builder = RawSyntaxTreeBuilder::new();
        build_literal_list(&mut builder, &["a", "b"]);
        // Drops the cache that the builder owns, so the tree is the only owner
        // of its green elements.
        let root = builder.finish();
        assert_eq!(root.text_with_trivia().to_string(), "ab");

        let first = root.first_child().unwrap();
        let detached = first.clone().detach();
        let subtree = root.last_child().unwrap().clone_subtree();
        let token_text = first.first_token().unwrap().token_text();

        // The remaining handles are now the last owners of their green
        // elements and release them when they drop.
        drop(first);
        drop(root);
        assert_eq!(detached.to_string(), "a");
        assert_eq!(subtree.to_string(), "b");
        // Leaves `token_text` as the only owner of its token.
        drop(detached);
        assert_eq!(token_text.text(), "a");
    }

    fn assert_same_elements(left: GreenElementRef<'_>, right: GreenElementRef<'_>) {
        fn element_id(element: GreenElementRef<'_>) -> std::ptr::NonNull<()> {
            match element {
                NodeOrToken::Node(node) => node.as_ptr(),
                NodeOrToken::Token(token) => token.as_ptr(),
            }
        }

        assert_eq!(element_id(left), element_id(right),);
    }
}
