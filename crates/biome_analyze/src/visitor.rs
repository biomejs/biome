use crate::{
    AnalyzerOptions, LanguageRoot, QueryMatch, QueryMatcher, ServiceBag, SignalEntry,
    SuppressionAction,
    matcher::{MatchQueryParams, Query},
    registry::{NodeLanguage, Phases},
};
use biome_rowan::{AstNode, Language, SyntaxKindSet, SyntaxNode, TextRange, WalkEvent};
use std::collections::BinaryHeap;

/// Mutable context objects shared by all visitors
pub struct VisitorContext<'phase, 'query, L: Language> {
    pub phase: Phases,
    pub root: &'phase LanguageRoot<L>,
    pub services: &'phase ServiceBag,
    pub suppression_action: &'phase dyn SuppressionAction<Language = L>,
    pub range: Option<TextRange>,
    pub(crate) query_matcher: &'query mut dyn QueryMatcher<L>,
    pub(crate) signal_queue: &'query mut BinaryHeap<SignalEntry<'phase, L>>,
    pub options: &'phase AnalyzerOptions,
}

impl<'phase, L: Language> VisitorContext<'phase, '_, L> {
    pub fn match_query<T: QueryMatch>(&mut self, query: T) {
        self.query_matcher.match_query(MatchQueryParams {
            phase: self.phase,
            root: self.root,
            query: Query::new(query),
            services: self.services,
            signal_queue: self.signal_queue,
            suppression_action: self.suppression_action,
            options: self.options,
        })
    }

    pub fn push_signal(&mut self, signal: SignalEntry<'phase, L>) {
        self.signal_queue.push(signal);
    }
}

/// Mutable services available before a phase starts traversing its syntax tree.
pub struct VisitorStartContext<'a, L: Language> {
    pub root: &'a LanguageRoot<L>,
    pub services: &'a mut ServiceBag,
    tree: AnalyzedTree<'a, L>,
}

impl<'a, L: Language> VisitorStartContext<'a, L> {
    pub(crate) fn new(root: &'a LanguageRoot<L>, services: &'a mut ServiceBag) -> Self {
        Self {
            root,
            services,
            tree: AnalyzedTree { root },
        }
    }

    /// The tree the analyzer is running on.
    pub fn tree(&self) -> AnalyzedTree<'a, L> {
        self.tree
    }
}

/// The tree an analyzer is running on.
///
/// Only the analyzer creates a value of this type, for the tree it analyzes,
/// and hands it to its visitors through [`VisitorStartContext::tree`]. Holding
/// one proves that the holder runs inside an analysis of that tree, not just
/// that it holds its root. A service shared between the analyzers of several
/// languages can therefore require it before giving out syntax nodes of `L`,
/// so that holding a root of another language's tree is not enough to reach
/// them.
///
/// It does not prove which analyzer runs: code that starts an [`Analyzer`] of
/// its own on a root receives a value for that root.
///
/// [`Analyzer`]: crate::Analyzer
///
/// A value can't be created from a root obtained elsewhere:
///
/// ```compile_fail
/// # use biome_analyze::AnalyzedTree;
/// # use biome_rowan::raw_language::{RawLanguage, RawLanguageRoot};
/// fn forge(root: &RawLanguageRoot) -> AnalyzedTree<'_, RawLanguage> {
///     AnalyzedTree { root }
/// }
/// ```
#[derive(Clone, Copy)]
pub struct AnalyzedTree<'a, L: Language> {
    root: &'a LanguageRoot<L>,
}

impl<'a, L: Language> AnalyzedTree<'a, L> {
    pub fn root(&self) -> &'a LanguageRoot<L> {
        self.root
    }
}

/// Mutable context objects provided to the finish hook of visitors
pub struct VisitorFinishContext<'a, L: Language> {
    pub root: &'a LanguageRoot<L>,
    pub services: &'a mut ServiceBag,
}

/// Visitors are the main building blocks of the analyzer: they receive syntax
/// [WalkEvent]s, process these events to build secondary data structures from
/// the syntax tree, and emit rule query matches through the [crate::RuleRegistry]
pub trait Visitor {
    type Language: Language;

    /// Initializes services before any visitor in this phase receives walk events.
    fn start(&mut self, ctx: VisitorStartContext<Self::Language>) {
        let _ = ctx;
    }

    fn visit(
        &mut self,
        event: &WalkEvent<SyntaxNode<Self::Language>>,
        ctx: VisitorContext<Self::Language>,
    );

    /// Whether the runner can replace calls to `visit` with a syntax query
    /// on every enter event and no operation on leave.
    fn is_syntax_visitor(&self) -> bool {
        false
    }

    /// Returns the kinds of the nodes whose [WalkEvent]s this visitor reads, or
    /// `None` if it reads every event.
    ///
    /// When every visitor of a phase returns a set, the phase walks only the
    /// nodes whose kind is in the union of these sets. A visitor may receive
    /// the events of the other kinds in that union, so returning a set promises
    /// that events for nodes outside it leave the visitor and its output
    /// unchanged. The tree root is reached only if its kind is in the union.
    ///
    /// `syntax_query_kinds` holds the kinds of [SyntaxNode] queries that the
    /// query matcher can match in this phase, or `None` if the matcher can't
    /// tell. Visitors that emit every node as a query return it.
    fn visited_kinds(
        &self,
        syntax_query_kinds: Option<SyntaxKindSet<Self::Language>>,
    ) -> Option<SyntaxKindSet<Self::Language>> {
        let _ = syntax_query_kinds;
        None
    }

    fn finish(self: Box<Self>, ctx: VisitorFinishContext<Self::Language>) {
        let _ = ctx;
    }
}

/// A node visitor is a special kind of visitor that does not have a persistent
/// state for the entire run of the analyzer. Instead these visitors are
/// transient, they get instantiated when the traversal enters the
/// corresponding node type and destroyed when the corresponding node exits
///
/// Due to these specificities node visitors do not implement [Visitor]
/// directly, instead one or more of these must the merged into a single
/// visitor type using the [crate::merge_node_visitors] macro
pub trait NodeVisitor<V>: Sized {
    type Node: AstNode;

    fn enter(
        node: Self::Node,
        ctx: &mut VisitorContext<NodeLanguage<Self::Node>>,
        stack: &mut V,
    ) -> Self;

    fn exit(
        self,
        node: Self::Node,
        ctx: &mut VisitorContext<NodeLanguage<Self::Node>>,
        stack: &mut V,
    );
}

/// Creates a single struct implementing [Visitor] over a collection of type
/// implementing the [NodeVisitor] helper trait. Unlike the global [Visitor],
/// node visitors are transient: they get instantiated when the traversal
/// enters the corresponding node and destroyed when the node is exited. They
/// are intended as a building blocks for creating and managing the state of
/// complex visitors by allowing the implementation to be split over multiple
/// smaller components.
///
/// # Example
///
/// ```ignore
/// struct BinaryVisitor;
///
/// impl NodeVisitor for BinaryVisitor {
///     type Node = BinaryExpression;
/// }
///
/// struct UnaryVisitor;
///
/// impl NodeVisitor for UnaryVisitor {
///     type Node = UnaryExpression;
/// }
///
/// merge_node_visitors! {
///     // This declares a new `ExpressionVisitor` struct that implements
///     // `Visitor` and manages instances of `BinaryVisitor` and
///     // `UnaryVisitor`
///     pub(crate) ExpressionVisitor {
///         binary: BinaryVisitor,
///         unary: UnaryVisitor,
///     }
/// }
/// ```
#[macro_export]
macro_rules! merge_node_visitors {
    ( $vis:vis $name:ident { $( $id:ident: $visitor:ty, )+ } ) => {
        $vis struct $name {
            stack: Vec<(::std::any::TypeId, usize)>,
            $( $vis $id: Vec<(usize, $visitor)>, )*
        }

        impl $name {
            $vis fn new() -> Self {
                Self {
                    stack: Vec::new(),
                    $( $id: Vec::new(), )*
                }
            }
        }

        impl $crate::Visitor for $name {
            type Language = <( $( <$visitor as $crate::NodeVisitor<$name>>::Node, )* ) as ::biome_rowan::macros::UnionLanguage>::Language;

            fn visit(
                &mut self,
                event: &::biome_rowan::WalkEvent<::biome_rowan::SyntaxNode<Self::Language>>,
                mut ctx: $crate::VisitorContext<Self::Language>,
            ) {
                match event {
                    ::biome_rowan::WalkEvent::Enter(node) => {
                        let kind = node.kind();

                        $(
                            if <<$visitor as $crate::NodeVisitor<$name>>::Node as ::biome_rowan::AstNode>::can_cast(kind) {
                                let node = <<$visitor as $crate::NodeVisitor<$name>>::Node as ::biome_rowan::AstNode>::unwrap_cast(node.clone());
                                let state = <$visitor as $crate::NodeVisitor<$name>>::enter(node, &mut ctx, self);

                                let stack_index = self.stack.len();
                                let ty_index = self.$id.len();

                                self.$id.push((stack_index, state));
                                self.stack.push((::std::any::TypeId::of::<$visitor>(), ty_index));
                                return;
                            }
                        )*
                    }
                    ::biome_rowan::WalkEvent::Leave(node) => {
                        let kind = node.kind();

                        $(
                            if <<$visitor as $crate::NodeVisitor<$name>>::Node as ::biome_rowan::AstNode>::can_cast(kind) {
                                self.stack.pop().unwrap();
                                let (_, state) = self.$id.pop().unwrap();

                                let node = <<$visitor as $crate::NodeVisitor<$name>>::Node as ::biome_rowan::AstNode>::unwrap_cast(node.clone());
                                <$visitor as $crate::NodeVisitor<$name>>::exit(state, node, &mut ctx, self);
                                return;
                            }
                        )*
                    }
                }
            }
        }
    };
}
