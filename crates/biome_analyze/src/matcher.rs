use crate::{
    AnalyzerOptions, AnalyzerSignal, Phases, QueryMatch, Rule, RuleCategory, RuleFilter, RuleGroup,
    ServiceBag, SuppressionAction,
};
use biome_rowan::{Language, SyntaxKindSet, SyntaxNode, TextRange};
use std::fmt::Display;
use std::{any::Any, cmp::Ordering, collections::BinaryHeap};

/// The [QueryMatcher] trait is responsible for running lint rules on
/// [QueryMatch](crate::QueryMatch) instances emitted by the various
/// [Visitor](crate::Visitor) and push signals wrapped in [SignalEntry]
/// to the signal queue
pub trait QueryMatcher<L: Language> {
    /// Execute a single query match
    fn match_query(&mut self, params: MatchQueryParams<L>);

    /// Returns the kinds of [SyntaxNode](biome_rowan::SyntaxNode) queries that
    /// can run a rule in `phase`, or `None` if the matcher can't tell. Queries
    /// for nodes of other kinds must have no effect.
    fn syntax_query_kinds(&self, phase: Phases) -> Option<SyntaxKindSet<L>> {
        let _ = phase;
        None
    }

    /// Returns whether rule matching stopped after a panic.
    fn has_panicked(&self) -> bool {
        false
    }
}

/// Parameters provided to [QueryMatcher::match_query] and require to run lint rules
pub struct MatchQueryParams<'phase, 'query, L: Language> {
    pub phase: Phases,
    pub root: &'phase L::Root,
    pub query: Query<'query, L>,
    pub services: &'phase ServiceBag,
    pub signal_queue: &'query mut BinaryHeap<SignalEntry<'phase, L>>,
    pub suppression_action: &'phase dyn SuppressionAction<Language = L>,
    pub options: &'phase AnalyzerOptions,
}

impl<'phase, L: Language + 'static> MatchQueryParams<'phase, '_, L> {
    /// Queues a signal that `rule` emitted for the current query match. Without
    /// a `text_range`, the signal covers the range of the query match.
    // Every rule calls this, so inlining it would copy the queue insertion into
    // the code of each of them.
    #[inline(never)]
    pub(crate) fn push_rule_signal(
        &mut self,
        rule: RuleKey,
        category: RuleCategory,
        signal: Box<dyn AnalyzerSignal<L> + 'phase>,
        instances: Box<[Box<str>]>,
        text_range: Option<TextRange>,
    ) {
        let text_range = text_range.unwrap_or_else(|| self.query.text_range());
        self.signal_queue.push(SignalEntry {
            signal,
            rule: rule.into(),
            instances,
            text_range,
            category,
        });
    }
}

/// A [QueryMatch] that a matcher can downcast to a reference or an owned value.
///
/// The tree walk can lend its current node to the matcher for the duration
/// of dispatch. For owned matches, [Any] supports downcasting and the
/// accompanying function preserves access to [QueryMatch::text_range].
pub enum Query<'query, L: Language> {
    Syntax(&'query SyntaxNode<L>),
    Other {
        data: Box<dyn Any>,
        read_text_range: fn(&dyn Any) -> TextRange,
    },
}

impl<L: Language> Query<'_, L> {
    /// Takes ownership of a [QueryMatch] and keeps its concrete type available
    /// for downcasting.
    pub fn new<T: QueryMatch>(data: T) -> Self {
        Self::Other {
            data: Box::new(data),
            read_text_range: |query| query.downcast_ref::<T>().unwrap().text_range(),
        }
    }
}

impl<L: Language + 'static> Query<'_, L> {
    /// Returns the owned match if its type is `T`, or `None` otherwise.
    /// This clones a borrowed syntax node. Use [Self::downcast_ref] when
    /// the match only needs to live for the current dispatch.
    pub fn downcast<T: QueryMatch>(self) -> Option<T> {
        let data: Box<dyn Any> = match self {
            Self::Syntax(node) => Box::new(node.clone()),
            Self::Other { data, .. } => data,
        };
        Some(*data.downcast::<T>().ok()?)
    }

    /// Borrows the match without cloning it, or returns `None` if its type
    /// differs from `T`.
    #[inline]
    pub fn downcast_ref<T: QueryMatch>(&self) -> Option<&T> {
        match self {
            Self::Syntax(node) => (*node as &dyn Any).downcast_ref(),
            Self::Other { data, .. } => data.downcast_ref(),
        }
    }

    /// Returns the range defined by [QueryMatch::text_range]. For a syntax
    /// node this excludes leading and trailing trivia.
    pub(crate) fn text_range(&self) -> TextRange {
        match self {
            Self::Syntax(node) => node.text_trimmed_range(),
            Self::Other {
                data,
                read_text_range,
            } => read_text_range(data.as_ref()),
        }
    }
}

/// Opaque identifier for a group of rule
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct GroupKey {
    group: &'static str,
}

impl GroupKey {
    pub(crate) fn new(group: &'static str) -> Self {
        Self { group }
    }

    pub fn group<G: RuleGroup>() -> Self {
        Self::new(G::NAME)
    }
}

impl From<GroupKey> for RuleFilter<'static> {
    fn from(key: GroupKey) -> Self {
        RuleFilter::Group(key.group)
    }
}

/// Opaque identifier for a single rule
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RuleKey {
    group: &'static str,
    rule: &'static str,
}

impl Display for RuleKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}/{}", self.group, self.rule)
    }
}

impl biome_console::fmt::Display for RuleKey {
    fn fmt(&self, fmt: &mut biome_console::fmt::Formatter) -> std::io::Result<()> {
        write!(fmt, "{}/{}", self.group, self.rule)
    }
}

impl RuleKey {
    pub fn new(group: &'static str, rule: &'static str) -> Self {
        Self { group, rule }
    }

    pub fn rule<R: Rule>() -> Self {
        Self::new(<R::Group as RuleGroup>::NAME, R::METADATA.name)
    }

    pub fn group(&self) -> &'static str {
        self.group
    }

    pub fn rule_name(&self) -> &'static str {
        self.rule
    }
}

impl From<RuleKey> for RuleFilter<'static> {
    fn from(key: RuleKey) -> Self {
        RuleFilter::Rule(key.group, key.rule)
    }
}

impl PartialEq<RuleKey> for RuleFilter<'static> {
    fn eq(&self, other: &RuleKey) -> bool {
        match *self {
            RuleFilter::Group(group) => group == other.group,
            RuleFilter::Rule(group, rule) => group == other.group && rule == other.rule,
        }
    }
}

#[derive(Clone, Debug)]
pub enum SignalRuleKey {
    Rule(RuleKey),
    Plugin(Box<str>),
    Internal,
}

impl From<RuleKey> for SignalRuleKey {
    fn from(value: RuleKey) -> Self {
        Self::Rule(value)
    }
}

/// Entry for a pending signal in the `signal_queue`
pub struct SignalEntry<'phase, L: Language> {
    /// Boxed analyzer signal to be emitted
    pub signal: Box<dyn AnalyzerSignal<L> + 'phase>,
    /// Origin of this signal, used when matching suppression comments
    pub rule: SignalRuleKey,
    /// Optional rule instances being suppressed
    pub instances: Box<[Box<str>]>,
    /// Text range in the document this signal covers
    pub text_range: TextRange,
    /// The category of the rule emitted by this signal
    pub category: RuleCategory,
}

// SignalEntry is ordered based on the starting point of its `text_range`
impl<L: Language> Ord for SignalEntry<'_, L> {
    fn cmp(&self, other: &Self) -> Ordering {
        other.text_range.start().cmp(&self.text_range.start())
    }
}

impl<L: Language> PartialOrd for SignalEntry<'_, L> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl<L: Language> Eq for SignalEntry<'_, L> {}

impl<L: Language> PartialEq for SignalEntry<'_, L> {
    fn eq(&self, other: &Self) -> bool {
        self.text_range.start() == other.text_range.start()
    }
}

/// Adapter type wrapping a [QueryMatcher] type with a function that can be
/// used to inspect the query matches emitted by the analyzer
///
/// It reports [QueryMatcher::syntax_query_kinds] of the wrapped matcher, so
/// the function doesn't see syntax node queries the wrapped matcher would
/// ignore when the analyzer skips those nodes.
pub struct InspectMatcher<F, I> {
    func: F,
    inner: I,
}

impl<F, I> InspectMatcher<F, I> {
    ///  Create a new instance of [InspectMatcher] from an existing [QueryMatcher]
    /// object and an inspection function
    pub fn new<L>(inner: I, func: F) -> Self
    where
        L: Language,
        F: FnMut(&MatchQueryParams<L>),
        I: QueryMatcher<L>,
    {
        Self { func, inner }
    }
}

impl<L, F, I> QueryMatcher<L> for InspectMatcher<F, I>
where
    L: Language,
    F: FnMut(&MatchQueryParams<L>),
    I: QueryMatcher<L>,
{
    #[inline]
    fn match_query(&mut self, params: MatchQueryParams<L>) {
        (self.func)(&params);
        self.inner.match_query(params);
    }

    fn syntax_query_kinds(&self, phase: Phases) -> Option<SyntaxKindSet<L>> {
        self.inner.syntax_query_kinds(phase)
    }

    fn has_panicked(&self) -> bool {
        self.inner.has_panicked()
    }
}

#[cfg(test)]
mod tests {

    use super::MatchQueryParams;
    use crate::{
        Analyzer, AnalyzerContext, AnalyzerSignal, ApplySuppression, ControlFlow, MetadataRegistry,
        Never, Phases, QueryMatcher, RuleCategory, RuleKey, ServiceBag, SignalEntry, Suppression,
        SuppressionAction, SyntaxVisitor, signals::DiagnosticSignal,
    };
    use crate::{AnalyzerOptions, AnalyzerSuppression};
    use crate::{EmbeddedSignalInspector, SnippetAnalyzer};
    use biome_diagnostics::{Diagnostic, Severity};
    use biome_diagnostics::{DiagnosticExt, category};
    use biome_rowan::{
        AstNode, BatchMutation, SyntaxNode, SyntaxToken, TextRange, TextSize, TriviaPiece,
        raw_language::{RawLanguage, RawLanguageKind, RawLanguageRoot, RawSyntaxTreeBuilder},
    };
    use std::convert::Infallible;
    use std::sync::LazyLock;

    struct TestAction;

    impl SuppressionAction for TestAction {
        type Language = RawLanguage;

        fn find_token_for_inline_suppression(
            &self,
            _: SyntaxToken<Self::Language>,
        ) -> Option<ApplySuppression<Self::Language>> {
            None
        }

        fn apply_inline_suppression(
            &self,
            _: &mut BatchMutation<Self::Language>,
            _: ApplySuppression<Self::Language>,
            _: &str,
            _: &str,
            _: &TextRange,
        ) {
            unreachable!("")
        }

        fn apply_top_level_suppression(
            &self,
            _: &mut BatchMutation<Self::Language>,
            _: SyntaxToken<Self::Language>,
            _: &str,
        ) {
            unreachable!("")
        }

        fn suppression_top_level_comment(&self, _suppression_text: &str) -> String {
            unreachable!("")
        }
    }

    struct SuppressionMatcher;

    #[derive(Debug, Diagnostic)]
    #[diagnostic(category = "args/fileNotFound", message = "test_suppression")]
    struct TestDiagnostic {
        #[location(span)]
        span: TextRange,
    }

    impl QueryMatcher<RawLanguage> for SuppressionMatcher {
        /// Emits a warning diagnostic for all literal expressions
        fn match_query(&mut self, params: MatchQueryParams<RawLanguage>) {
            let node = params.query.downcast::<SyntaxNode<RawLanguage>>().unwrap();

            if node.kind() != RawLanguageKind::LITERAL_EXPRESSION {
                return;
            }

            let span = node.text_trimmed_range();
            params.signal_queue.push(SignalEntry {
                signal: Box::new(DiagnosticSignal::new(move || TestDiagnostic { span })),
                rule: RuleKey::new("group", "rule").into(),
                instances: Default::default(),
                text_range: span,
                category: RuleCategory::Lint,
            });
        }
    }

    #[test]
    fn suppressions() {
        let root = {
            let mut builder = RawSyntaxTreeBuilder::new();

            builder.start_node(RawLanguageKind::ROOT);
            builder.start_node(RawLanguageKind::SEPARATED_EXPRESSION_LIST);

            builder.start_node(RawLanguageKind::LITERAL_EXPRESSION);
            builder.token_with_trivia(
                RawLanguageKind::STRING_TOKEN,
                "//group\n\"warn_here\"",
                &[TriviaPiece::single_line_comment(7), TriviaPiece::newline(1)],
                &[],
            );
            builder.finish_node();

            builder.token_with_trivia(
                RawLanguageKind::SEMICOLON_TOKEN,
                ";\n",
                &[],
                &[TriviaPiece::newline(1)],
            );

            builder.start_node(RawLanguageKind::LITERAL_EXPRESSION);
            builder.token_with_trivia(
                RawLanguageKind::STRING_TOKEN,
                "//group/rule\n\"warn_here\"",
                &[
                    TriviaPiece::single_line_comment(12),
                    TriviaPiece::newline(1),
                ],
                &[],
            );
            builder.finish_node();

            builder.token_with_trivia(
                RawLanguageKind::SEMICOLON_TOKEN,
                ";\n",
                &[],
                &[TriviaPiece::newline(1)],
            );

            builder.start_node(RawLanguageKind::LITERAL_EXPRESSION);
            builder.token_with_trivia(
                RawLanguageKind::STRING_TOKEN,
                "//unknown_group\n\"warn_here\"",
                &[
                    TriviaPiece::single_line_comment(15),
                    TriviaPiece::newline(1),
                ],
                &[],
            );
            builder.finish_node();

            builder.token_with_trivia(
                RawLanguageKind::SEMICOLON_TOKEN,
                ";\n",
                &[],
                &[TriviaPiece::newline(1)],
            );

            builder.start_node(RawLanguageKind::LITERAL_EXPRESSION);
            builder.token_with_trivia(
                RawLanguageKind::STRING_TOKEN,
                "//group/unknown_rule\n\"warn_here\"",
                &[
                    TriviaPiece::single_line_comment(20),
                    TriviaPiece::newline(1),
                ],
                &[],
            );
            builder.finish_node();

            builder.token_with_trivia(
                RawLanguageKind::SEMICOLON_TOKEN,
                ";\n",
                &[],
                &[TriviaPiece::newline(1)],
            );

            builder.token_with_trivia(
                RawLanguageKind::SEMICOLON_TOKEN,
                "//group/rule\n;\n",
                &[
                    TriviaPiece::single_line_comment(12),
                    TriviaPiece::newline(1),
                ],
                &[TriviaPiece::newline(1)],
            );

            builder.finish_node();
            builder.finish_node();

            RawLanguageRoot::unwrap_cast(builder.finish())
        };

        let mut diagnostics = Vec::new();
        let mut emit_signal = |signal: &dyn AnalyzerSignal<RawLanguage>| -> ControlFlow<Never> {
            let diag = signal.diagnostic().expect("diagnostic");
            let range = diag.get_span().expect("range");
            let error = diag.with_severity(Severity::Warning);
            let code = error.category().expect("code");

            diagnostics.push((code, range));
            ControlFlow::Continue(())
        };

        struct TestSuppression;

        impl Suppression for TestSuppression {
            type Diagnostic = Infallible;

            fn parse_comment<'a>(
                &self,
                comment: &'a str,
                _piece_range: TextRange,
            ) -> Vec<Result<AnalyzerSuppression<'a>, Infallible>> {
                comment
                    .trim_start_matches("//")
                    .split(' ')
                    .map(|rule_str| {
                        AnalyzerSuppression::rule(
                            RuleCategory::Lint,
                            rule_str,
                            (
                                "",
                                TextRange::new(TextSize::of(rule_str), TextSize::of(rule_str)),
                            ),
                        )
                    })
                    .map(Ok)
                    .collect()
            }
        }

        let mut metadata = MetadataRegistry::default();
        metadata.insert_rule("group", "rule");

        let mut analyzer = Analyzer::new(
            &metadata,
            SuppressionMatcher,
            Box::new(TestSuppression),
            Box::new(TestAction),
            &mut emit_signal,
        );

        analyzer.add_visitor(Phases::Syntax, Box::<SyntaxVisitor<RawLanguage>>::default());

        let ctx: AnalyzerContext<RawLanguage> = AnalyzerContext {
            root,
            range: None,
            services: ServiceBag::default(),
            options: &AnalyzerOptions::default(),
        };

        let result: Option<Never> = analyzer.run(ctx);
        assert!(result.is_none());

        assert_eq!(
            diagnostics.as_slice(),
            &[
                // Suppression errors first since we check suppressions before syntax rules
                (
                    category!("suppressions/unknownGroup"),
                    TextRange::new(TextSize::from(47), TextSize::from(62))
                ),
                (
                    category!("suppressions/unknownRule"),
                    TextRange::new(TextSize::from(76), TextSize::from(96))
                ),
                (
                    category!("args/fileNotFound"),
                    TextRange::new(TextSize::from(63), TextSize::from(74))
                ),
                (
                    category!("args/fileNotFound"),
                    TextRange::new(TextSize::from(97), TextSize::from(108))
                ),
                (
                    category!("suppressions/unused"),
                    TextRange::new(TextSize::from(110), TextSize::from(122))
                ),
            ]
        );
    }

    #[expect(clippy::type_complexity)]
    #[test]
    fn host_comment_suppresses_signal_from_snippet() {
        struct HostSuppression;

        impl Suppression for HostSuppression {
            type Diagnostic = Infallible;

            fn parse_comment<'a>(
                &self,
                text: &'a str,
                _range: TextRange,
            ) -> Vec<Result<AnalyzerSuppression<'a>, Self::Diagnostic>> {
                vec![Ok(AnalyzerSuppression::rule(
                    RuleCategory::Lint,
                    text.trim_start_matches("//"),
                    ("reason", TextRange::default()),
                ))]
            }
        }

        struct RawSnippet {
            root: RawLanguageRoot,
            diagnostics: Vec<TextRange>,
            ran: bool,
        }

        impl SnippetAnalyzer<Never> for RawSnippet {
            type Output = (bool, Vec<TextRange>);

            fn diagnostics_offset(&self) -> TextSize {
                TextSize::from(13)
            }

            fn metadata(&self) -> &'static MetadataRegistry {
                static METADATA: LazyLock<MetadataRegistry> = LazyLock::new(|| {
                    let mut metadata = MetadataRegistry::default();
                    metadata.insert_rule("group", "rule");
                    metadata
                });
                &METADATA
            }

            fn run(&mut self, inspector: EmbeddedSignalInspector<'_, '_>) -> ControlFlow<Never> {
                self.ran = true;
                let metadata = self.metadata();
                let mut emit_signal =
                    |signal: &dyn AnalyzerSignal<RawLanguage>| -> ControlFlow<Never> {
                        self.diagnostics
                            .push(signal.diagnostic().expect("diagnostic").get_span().unwrap());
                        ControlFlow::Continue(())
                    };
                let mut snippet_analyzer = Analyzer::new(
                    metadata,
                    SuppressionMatcher,
                    Box::new(HostSuppression),
                    Box::new(TestAction),
                    &mut emit_signal,
                );
                snippet_analyzer
                    .add_visitor(Phases::Syntax, Box::<SyntaxVisitor<RawLanguage>>::default());
                let result = snippet_analyzer.run_snippet(
                    AnalyzerContext {
                        root: self.root.clone(),
                        range: None,
                        services: ServiceBag::default(),
                        options: &AnalyzerOptions::default(),
                    },
                    inspector,
                );
                assert!(result.is_none());
                ControlFlow::Continue(())
            }

            fn into_output(self: Box<Self>) -> Self::Output {
                (self.ran, self.diagnostics)
            }
        }

        let host_root = {
            let mut builder = RawSyntaxTreeBuilder::new();
            builder.start_node(RawLanguageKind::ROOT);
            builder.start_node(RawLanguageKind::SEPARATED_EXPRESSION_LIST);
            builder.start_node(RawLanguageKind::LITERAL_EXPRESSION);
            builder.token(RawLanguageKind::STRING_TOKEN, "0000000000000");
            builder.finish_node();
            builder.start_node(RawLanguageKind::LITERAL_EXPRESSION);
            builder.token_with_trivia(
                RawLanguageKind::STRING_TOKEN,
                "//group/rule\n\"warn_here\"",
                &[
                    TriviaPiece::single_line_comment(12),
                    TriviaPiece::newline(1),
                ],
                &[],
            );
            builder.finish_node();
            builder.finish_node();
            builder.finish_node();
            RawLanguageRoot::unwrap_cast(builder.finish())
        };
        let snippet_root = {
            let mut builder = RawSyntaxTreeBuilder::new();
            builder.start_node(RawLanguageKind::ROOT);
            builder.start_node(RawLanguageKind::SEPARATED_EXPRESSION_LIST);
            builder.start_node(RawLanguageKind::LITERAL_EXPRESSION);
            builder.token_with_trivia(
                RawLanguageKind::STRING_TOKEN,
                "//group/rule\n\"warn_here\"",
                &[
                    TriviaPiece::single_line_comment(12),
                    TriviaPiece::newline(1),
                ],
                &[],
            );
            builder.finish_node();
            builder.finish_node();
            builder.finish_node();
            RawLanguageRoot::unwrap_cast(builder.finish())
        };

        let host_metadata = MetadataRegistry::default();
        let mut host_diagnostics = Vec::new();
        let mut emit_host_signal =
            |signal: &dyn AnalyzerSignal<RawLanguage>| -> ControlFlow<Never> {
                host_diagnostics.push(signal.diagnostic().expect("diagnostic"));
                ControlFlow::Continue(())
            };
        let host_analyzer = Analyzer::new(
            &host_metadata,
            SuppressionMatcher,
            Box::new(HostSuppression),
            Box::new(TestAction),
            &mut emit_host_signal,
        );
        let mut snippets: Vec<Box<dyn SnippetAnalyzer<Never, Output = (bool, Vec<TextRange>)>>> =
            vec![Box::new(RawSnippet {
                root: snippet_root,
                diagnostics: Vec::new(),
                ran: false,
            })];

        let result = host_analyzer.run_with_snippets(
            AnalyzerContext {
                root: host_root,
                range: None,
                services: ServiceBag::default(),
                options: &AnalyzerOptions::default(),
            },
            &mut snippets,
        );
        assert!(result.is_none());
        assert!(host_diagnostics.is_empty());
        let (ran, snippet_diagnostics) = snippets.pop().unwrap().into_output();
        assert!(ran);
        assert!(snippet_diagnostics.is_empty());
    }
}
