#![deny(clippy::use_self, rustdoc::broken_intra_doc_links)]

use biome_console::markup;
use rustc_hash::FxHashSet;
use std::borrow::Cow;
use std::collections::{BTreeMap, BinaryHeap};
use std::fmt::{Debug, Display, Formatter};
use std::ops;
use std::str::FromStr;

mod analyzer_plugin;
mod categories;
pub mod context;
mod diagnostics;
mod matcher;
pub mod options;
pub mod profiling;
mod query;
mod registry;
mod rule;
mod services;
pub mod shared;
mod signals;
mod snippet;
mod suppression;
mod suppression_action;
mod suppressions;
mod syntax;
mod unsupported_rules;
pub mod utils;
mod visitor;

// Re-exported for use in the `declare_group` macro
pub use biome_diagnostics::category_concat;

pub use crate::analyzer_plugin::{
    AnalyzerPlugin, AnalyzerPluginSlice, AnalyzerPluginVec, BatchPluginVisitor, PluginActionData,
    PluginDiagnosticEntry, PluginEvalResult, PluginTargetLanguage, PluginVisitor,
};
pub use crate::categories::{
    ActionCategory, OtherActionCategory, RefactorKind, RuleCategories, RuleCategoriesBuilder,
    RuleCategory, SUPPRESSION_INLINE_ACTION_CATEGORY, SUPPRESSION_TOP_LEVEL_ACTION_CATEGORY,
    SourceActionKind,
};
pub use crate::diagnostics::{AnalyzerDiagnostic, AnalyzerSuppressionDiagnostic, RuleError};
pub use crate::matcher::{
    InspectMatcher, MatchQueryParams, QueryMatcher, RuleKey, SignalEntry, SignalRuleKey,
};
pub use crate::options::{AnalyzerConfiguration, AnalyzerOptions, AnalyzerRules};
pub use crate::query::{AddVisitor, QueryKey, QueryMatch, Queryable};
pub use crate::registry::{
    LanguageRoot, MetadataRegistry, Phase, Phases, RegistryRuleMetadata, RegistryVisitor,
    RuleRegistry, RuleRegistryBuilder, RuleSuppressions,
};
pub use crate::rule::{
    FixKind, GroupCategory, Rule, RuleAction, RuleDiagnostic, RuleDomain, RuleExecutionContext,
    RuleExecutionScope, RuleGroup, RuleMeta, RuleMetadata, RulePreset, RuleSource, RuleSourceKind,
    RuleSourceWithKind, SuppressAction,
};
pub use crate::services::{
    ExtendedConfigurationProvider, FromServices, ServiceBag, ServicesDiagnostic,
};
pub use crate::signals::{
    ActionFilter, ActionMetadata, AnalyzerAction, AnalyzerSignal, AnalyzerTransformation,
    DiagnosticSignal, PluginSignal,
};
pub use crate::snippet::{EmbeddedSignalInspector, SnippetAnalyzer};
use crate::suppressions::Suppressions;
pub use crate::syntax::{Ast, SyntaxVisitor};
pub use crate::unsupported_rules::{UNSUPPORTED_RULES, UnsupportedRule, UnsupportedRuleReason};
pub use crate::visitor::{
    AnalyzedTree, NodeVisitor, Visitor, VisitorContext, VisitorFinishContext, VisitorStartContext,
};
use biome_diagnostics::{Applicability, Diagnostic, DiagnosticExt, category};
use biome_rowan::{
    AstNode, BatchMutation, BorrowedToken, Direction, Language, SyntaxKind as _, SyntaxKindSet,
    SyntaxNode, SyntaxToken, TextRange, TextSize, TokenAtOffset, TriviaPieceKind, WalkEvent,
};
use biome_suppression::{Suppression as ParsedSuppression, SuppressionKind};
pub use suppression::{Suppression, SuppressionComment};
pub use suppression_action::{ApplySuppression, SuppressionAction};

/// The analyzer is the main entry point into the `biome_analyze` infrastructure.
/// Its role is to run a collection of [Visitor]s over a syntax tree, with each
/// visitor implementing various analysis over this syntax tree to generate
/// auxiliary data structures as well as emit "query match" events to be
/// processed by lint rules and in turn emit "analyzer signals" in the form of
/// diagnostics, code actions or both.
/// The analyzer also has support for plugins, although do not (as of yet)
/// support the same visitor pattern. This makes them slower to execute, but
/// otherwise they act the same for consumers of the analyzer. They respect the
/// same suppression comments, and report signals in the same format.
pub struct Analyzer<'analyzer, L: Language, Matcher, Break, Diag> {
    /// List of visitors being run by this instance of the analyzer for each phase
    phases: BTreeMap<Phases, Vec<Box<dyn Visitor<Language = L> + 'analyzer>>>,
    /// Holds the metadata for all the rules statically known to the analyzer
    metadata: &'analyzer MetadataRegistry,
    /// Executor for the query matches emitted by the visitors
    query_matcher: Matcher,
    /// Parses native comments and any supplied embedded snippets.
    suppression: Box<dyn Suppression<Diagnostic = Diag> + 'analyzer>,
    /// Language-specific suppression comment emitter
    suppression_action: Box<dyn SuppressionAction<Language = L>>,
    /// Handles analyzer signals emitted by individual rules
    emit_signal: SignalHandler<'analyzer, L, Break>,
}

pub struct AnalyzerContext<'a, L: Language> {
    pub root: LanguageRoot<L>,
    pub services: ServiceBag,
    pub range: Option<TextRange>,
    pub options: &'a AnalyzerOptions,
}

impl<'analyzer, L, Matcher, Break, Diag> Analyzer<'analyzer, L, Matcher, Break, Diag>
where
    L: Language + 'static,
    Matcher: QueryMatcher<L>,
    Diag: Diagnostic + Clone + Send + Sync + 'static,
{
    /// Construct a new instance of the analyzer with the given rule registry
    /// and suppression comment parser
    pub fn new(
        metadata: &'analyzer MetadataRegistry,
        query_matcher: Matcher,
        suppression: Box<dyn Suppression<Diagnostic = Diag> + 'analyzer>,
        suppression_action: Box<dyn SuppressionAction<Language = L>>,
        emit_signal: SignalHandler<'analyzer, L, Break>,
    ) -> Self {
        Self {
            phases: BTreeMap::new(),
            metadata,
            query_matcher,
            suppression,
            suppression_action,
            emit_signal,
        }
    }

    /// Registers a [Visitor] to be executed as part of a given `phase` of the analyzer run
    pub fn add_visitor(
        &mut self,
        phase: Phases,
        visitor: Box<dyn Visitor<Language = L> + 'analyzer>,
    ) {
        self.phases.entry(phase).or_default().push(visitor);
    }

    pub fn run(self, ctx: AnalyzerContext<L>) -> Option<Break> {
        self.run_with_optional_inspector::<()>(ctx, None, &mut [])
    }

    /// Analyzes `ctx.root`, an embedded snippet. It checks ignore comments in
    /// the snippet; `inspector` checks comments in the file containing it.
    pub fn run_snippet(
        self,
        ctx: AnalyzerContext<L>,
        inspector: EmbeddedSignalInspector<'_, '_>,
    ) -> Option<Break> {
        self.run_with_optional_inspector::<()>(ctx, Some(inspector), &mut [])
    }

    /// Analyzes `ctx.root` and its embedded snippets. Ignore comments in `ctx.root`
    /// can also apply to findings in those snippets.
    pub fn run_with_snippets<Output>(
        self,
        ctx: AnalyzerContext<L>,
        snippets: &mut [Box<dyn SnippetAnalyzer<Break, Output = Output> + '_>],
    ) -> Option<Break> {
        self.run_with_optional_inspector(ctx, None, snippets)
    }

    fn run_with_optional_inspector<Output>(
        self,
        mut ctx: AnalyzerContext<L>,
        mut inspector: Option<EmbeddedSignalInspector<'_, '_>>,
        snippets: &mut [Box<dyn SnippetAnalyzer<Break, Output = Output> + '_>],
    ) -> Option<Break> {
        let Self {
            phases,
            mut query_matcher,
            suppression,
            mut emit_signal,
            suppression_action,
            metadata: _,
        } = self;

        let mut metadata = MetadataRegistry::default();
        let suppression_metadata = if snippets.is_empty() {
            self.metadata
        } else {
            metadata.extend(self.metadata);
            let mut seen = FxHashSet::default();
            for snippet in snippets.iter() {
                let registry = snippet.metadata();
                if seen.insert(std::ptr::from_ref(registry)) {
                    metadata.extend(registry);
                }
            }
            &metadata
        };

        let root = ctx.root.syntax().clone();
        let mut line_index = 0;
        let mut suppressions = Suppressions::new(suppression_metadata);

        let mut phases = phases;
        // Read host comments even when only a snippet has active rules.
        if !snippets.is_empty() {
            phases.entry(Phases::Syntax).or_default();
        }

        for (index, (phase, mut visitors)) in phases.into_iter().enumerate() {
            for visitor in &mut visitors {
                visitor.start(VisitorStartContext::new(&ctx.root, &mut ctx.services));
            }
            let runner = PhaseRunner {
                phase,
                visitors: &mut visitors,
                query_matcher: &mut query_matcher,
                signal_queue: BinaryHeap::new(),
                suppression: suppression.as_ref(),
                line_index: &mut line_index,
                emit_signal: &mut emit_signal,
                root: &ctx.root,
                services: &ctx.services,
                range: ctx.range,
                suppression_action: suppression_action.as_ref(),
                options: ctx.options,
                suppressions: &mut suppressions,
                inspector: inspector.as_mut(),
                deny_top_level_suppressions: false,
            };

            // The first phase being run will inspect the tokens and parse the
            // suppression comments, then subsequent phases only needs to read
            // this data again since it's already cached in `line_suppressions`
            let result = if index == 0 {
                runner.run_first_phase()
            } else {
                runner.run_remaining_phases()
            };

            if let ControlFlow::Break(br) = result {
                return Some(br);
            }
            if query_matcher.has_panicked() {
                return None;
            }

            // Finish all the active visitors, this is executed outside of the
            // phase runner as it needs mutable access to the service bag (the
            // runner borrows the services for the entire phase)
            for visitor in visitors {
                visitor.finish(VisitorFinishContext {
                    root: &ctx.root,
                    services: &mut ctx.services,
                });
            }
        }

        for snippet in snippets.iter_mut() {
            let inspector =
                EmbeddedSignalInspector::new(&mut suppressions, snippet.diagnostics_offset());
            if let ControlFlow::Break(br) = snippet.run(inspector) {
                return Some(br);
            }
        }

        for range_suppression in suppressions.range_suppressions.suppressions {
            if range_suppression.did_suppress_signal {
                continue;
            }
            if let Some(range) = range_suppression.already_suppressed {
                let signal = DiagnosticSignal::new(|| {
                    AnalyzerSuppressionDiagnostic::new(
                        category!("suppressions/unused"),
                        range_suppression.start_comment_range,
                        "Suppression comment has no effect because another suppression comment suppresses the same rule.",
                    ).note(
                        markup! {"This is the suppression comment that was used."}.to_owned(),
                        range,
                    )
                });
                if let ControlFlow::Break(br) = (emit_signal)(&signal) {
                    return Some(br);
                }
            }
        }

        let is_inactive_suppression = |suppression: &crate::suppressions::LineSuppression| {
            if let Some((category, filter)) = suppression.suppressed_rule.as_ref() {
                return !query_matcher.is_rule_enabled(*category, filter)
                    && !query_matcher.is_rule_disabled(*category, filter);
            }

            let categories = [
                RuleCategory::Syntax,
                RuleCategory::Lint,
                RuleCategory::Action,
                RuleCategory::Transformation,
            ];
            let has_category = categories
                .iter()
                .any(|category| suppression.suppressed_categories.contains(*category));
            has_category
                && !categories.iter().any(|category| {
                    suppression.suppressed_categories.contains(*category)
                        && query_matcher.is_category_enabled(*category)
                })
        };

        let comment_is_protected = |comment_span| {
            suppressions
                .invalid_suppression_comments
                .contains(&comment_span)
                || suppressions.line_suppressions.iter().any(|other| {
                    other.comment_span == comment_span
                        && (other.did_suppress_signal
                            || other.already_suppressed.is_some()
                            || other.suppress_all_plugins
                            || !other.suppressed_plugins.is_empty()
                            || is_inactive_suppression(other))
                })
        };
        let removable_comment_spans: FxHashSet<_> = suppressions
            .line_suppressions
            .iter()
            .map(|suppression| suppression.comment_span)
            .filter(|comment_span| !comment_is_protected(*comment_span))
            .collect();

        for suppression in &suppressions.line_suppressions {
            if is_inactive_suppression(suppression) {
                continue;
            }

            if suppression.did_suppress_signal {
                continue;
            }

            let comment_span = suppression.comment_span;
            let already_suppressed = suppression.already_suppressed;
            let has_protected_suppression = comment_is_protected(comment_span);
            let comment_spans = if has_protected_suppression {
                Vec::new()
            } else {
                root.preorder_tokens(Direction::Next)
                    .find_map(|token| {
                        let comment_spans = token
                            .leading_trivia()
                            .pieces()
                            .chain(token.trailing_trivia().pieces())
                            .filter(|piece| piece.kind() != TriviaPieceKind::MultiLineComment)
                            .map(|piece| piece.text_range())
                            .filter(|span| removable_comment_spans.contains(span))
                            .collect::<Vec<_>>();
                        comment_spans
                            .contains(&comment_span)
                            .then_some(comment_spans)
                    })
                    .unwrap_or_else(|| vec![comment_span])
            };
            let signal = DiagnosticSignal::new(move || {
                if let Some(range) = already_suppressed {
                    AnalyzerSuppressionDiagnostic::new(
                        category!("suppressions/unused"),
                        comment_span,
                        "Suppression comment has no effect because another suppression comment suppresses the same rule.",
                    ).note(
                        markup! {"This is the suppression comment that was used."}.to_owned(),
                        range,
                    )
                } else {
                    AnalyzerSuppressionDiagnostic::new(
                        category!("suppressions/unused"),
                        comment_span,
                        "Suppression comment has no effect. Remove the suppression or make sure you are suppressing the correct rule.",
                    )
                }
            })
            .with_action({
                let root = root.clone();
                let suppression_action = suppression_action.as_ref();
                let comment_spans = comment_spans.clone();
                move || {
                    if already_suppressed.is_some() || has_protected_suppression {
                        return None;
                    }

                    let mut mutation = BatchMutation::new(root.clone());
                    let removed = if comment_spans.len() == 1 {
                        suppression_action.remove_unused_suppression(&mut mutation, comment_span)
                    } else {
                        suppression_action
                            .remove_unused_suppressions(&mut mutation, &comment_spans)
                    };
                    if !removed {
                        return None;
                    }

                    Some(AnalyzerAction {
                        rule_name: None,
                        category: ActionCategory::QuickFix(Cow::Borrowed("suppressions.unused")),
                        applicability: Applicability::MaybeIncorrect,
                        message: markup!("Remove this suppression.").to_owned(),
                        mutation,
                        text_edit: None,
                    })
                }
            });

            if let ControlFlow::Break(br) = (emit_signal)(&signal) {
                return Some(br);
            }
        }

        None
    }
}

/// Holds all the state required to run a single analysis phase to completion
struct PhaseRunner<
    'analyzer,
    'phase,
    'local_registry,
    'guest,
    'host_registry,
    L: Language,
    Matcher,
    Break,
    Diag,
> {
    /// Identifier of the phase this runner is executing
    phase: Phases,
    /// List of visitors being run by this instance of the analyzer for each phase
    visitors: &'phase mut [Box<dyn Visitor<Language = L> + 'analyzer>],
    /// Executor for the query matches emitted by the visitors
    query_matcher: &'phase mut Matcher,
    /// Queue for pending analyzer signals
    signal_queue: BinaryHeap<SignalEntry<'phase, L>>,
    suppression: &'phase dyn Suppression<Diagnostic = Diag>,
    /// Language-specific suppression comment emitter
    suppression_action: &'phase dyn SuppressionAction<Language = L>,
    /// Line index at the current position of the traversal
    line_index: &'phase mut usize,
    /// Handles analyzer signals emitted by individual rules
    emit_signal: &'phase mut SignalHandler<'analyzer, L, Break>,
    /// Root node of the file being analyzed
    root: &'phase L::Root,
    /// Service bag handle for this phase
    services: &'phase ServiceBag,
    /// Optional text range to restrict the analysis to
    range: Option<TextRange>,
    /// Analyzer options
    options: &'phase AnalyzerOptions,
    /// Tracks all suppressions during the analyzer phase
    suppressions: &'phase mut Suppressions<'local_registry>,
    /// When analyzing a snippet, also checks ignore comments in the file containing it.
    inspector: Option<&'phase mut EmbeddedSignalInspector<'guest, 'host_registry>>,
    /// Whether we have already encountered a token that can't precede top level suppressions
    deny_top_level_suppressions: bool,
}

impl<L, Matcher, Break, Diag> PhaseRunner<'_, '_, '_, '_, '_, L, Matcher, Break, Diag>
where
    L: Language,
    Matcher: QueryMatcher<L>,
    Diag: Diagnostic + Clone + Send + Sync + 'static,
{
    /// Runs phase 0 over nodes and tokens to process line breaks and
    /// suppression comments
    fn run_first_phase(mut self) -> ControlFlow<Break> {
        if self.has_suppression_comments() {
            // Iterate to evaluate suppressions
            for token in self.root.syntax().borrowed_tokens() {
                self.handle_token(token)?;
            }
            // Emit any validation diagnostics from finalizing
            if let Err(error_diagnostics) = self.suppressions.finalize() {
                for diagnostic in error_diagnostics {
                    let signal = DiagnosticSignal::new(|| diagnostic.clone());
                    (self.emit_signal)(&signal)?;
                }
            }
        } else {
            debug_assert!(
                self.root.syntax().borrowed_tokens().all(|token| self
                    .suppression
                    .parse_snippet(token.text_trimmed_range())
                    .is_empty()),
                "`Suppression::parse_snippet` returned comments, but `Suppression::has_snippet_comments` returned false"
            );
        }
        // Iterate for syntax rules after we've established suppressions
        self.walk_nodes(|_| ControlFlow::Continue(()))?;

        // Flush all remaining pending events
        self.flush_matches(None)
    }

    /// Returns whether a comment of the file or of its snippets yields a
    /// suppression or a suppression diagnostic.
    ///
    /// Without one, the token pass of [Self::run_first_phase] registers
    /// nothing: the line index it maintains is only read when a suppression
    /// is registered. This check only reads the tokens that carry comments,
    /// which is much cheaper than the token pass over every token and trivia
    /// piece.
    fn has_suppression_comments(&self) -> bool {
        self.suppression.has_snippet_comments()
            || self
                .root
                .syntax()
                .borrowed_tokens_with_comments()
                .any(|token| {
                    token
                        .leading_trivia_pieces()
                        .chain(token.trailing_trivia_pieces())
                        .any(|piece| {
                            piece.kind().is_comment()
                                && !self
                                    .suppression
                                    .parse_comment(piece.text(), piece.text_range())
                                    .is_empty()
                        })
                })
    }

    /// Runs phases 1..N over nodes, since suppression comments were already
    /// processed and cached in `run_initial_phase`
    fn run_remaining_phases(mut self) -> ControlFlow<Break> {
        // Flush all pending query signals after each event
        self.walk_nodes(|runner| runner.flush_matches(None))
    }

    /// Passes the walk events of the phase to its visitors, calling
    /// `after_event` after each event.
    ///
    /// The walk skips the nodes that no visitor of the phase reads, as
    /// reported by [Visitor::visited_kinds]. Skipped nodes have no effect on
    /// the visitors, so the queries and signals are those of a full walk.
    fn walk_nodes(
        &mut self,
        after_event: impl FnMut(&mut Self) -> ControlFlow<Break>,
    ) -> ControlFlow<Break> {
        let root = self.root.syntax();
        match self.visited_kinds() {
            None => self.visit_events(root.preorder(), after_event),
            Some(kinds) if kinds == SyntaxKindSet::EMPTY => ControlFlow::Continue(()),
            Some(kinds) => self.visit_events(root.preorder_of_kinds(kinds), after_event),
        }
    }

    /// Returns the union of the kinds the visitors of this phase read, or
    /// `None` if one of them reads every node.
    fn visited_kinds(&self) -> Option<SyntaxKindSet<L>> {
        let query_kinds = self.query_matcher.syntax_query_kinds(self.phase);
        self.visitors
            .iter()
            .try_fold(SyntaxKindSet::EMPTY, |kinds, visitor| {
                Some(kinds.union(visitor.visited_kinds(query_kinds)?))
            })
    }

    fn visit_events(
        &mut self,
        events: impl Iterator<Item = WalkEvent<SyntaxNode<L>>>,
        mut after_event: impl FnMut(&mut Self) -> ControlFlow<Break>,
    ) -> ControlFlow<Break> {
        for event in events {
            for visitor in self.visitors.iter_mut() {
                let ctx = VisitorContext {
                    phase: self.phase,
                    root: self.root,
                    services: self.services,
                    range: self.range,
                    query_matcher: self.query_matcher,
                    signal_queue: &mut self.signal_queue,
                    suppression_action: self.suppression_action,
                    options: self.options,
                };

                visitor.visit(&event, ctx);
                if self.query_matcher.has_panicked() {
                    break;
                }
            }

            if self.query_matcher.has_panicked() {
                return self.flush_matches(None);
            }

            after_event(self)?;
        }

        ControlFlow::Continue(())
    }

    /// Registers native and embedded suppression comments in source order while
    /// tracking line breaks in the original token and trivia.
    fn handle_token(&mut self, token: BorrowedToken<'_, L>) -> ControlFlow<Break> {
        // Process the content of the token for comments and newline
        for piece in token.leading_trivia_pieces() {
            if matches!(
                piece.kind(),
                TriviaPieceKind::Newline
                    | TriviaPieceKind::MultiLineComment
                    | TriviaPieceKind::Skipped
            ) {
                self.bump_line_index(piece.text(), piece.text_range());
            }

            if piece.kind().is_comment() {
                let range = piece.text_range();
                let suppressions = self.suppression.parse_comment(piece.text(), range);
                self.handle_comment(SuppressionComment {
                    range,
                    suppressions,
                })?;
            }
        }

        let token_range = token.text_trimmed_range();
        let mut position = token_range.start();
        for comment in self.suppression.parse_snippet(token_range) {
            debug_assert!(token_range.contains_range(comment.range));
            debug_assert!(position <= comment.range.start());
            // Advance through each comment before registration, as for native
            // multiline trivia, without counting the token's newlines twice.
            let gap = TextRange::new(position, comment.range.start());
            self.bump_line_index(&token.text()[gap - token.text_range().start()], gap);
            self.bump_line_index(
                &token.text()[comment.range - token.text_range().start()],
                comment.range,
            );
            position = comment.range.end();
            self.handle_comment(comment)?;
        }
        let remaining = TextRange::new(position, token_range.end());
        self.bump_line_index(
            &token.text()[remaining - token.text_range().start()],
            remaining,
        );
        if !self.deny_top_level_suppressions && !token_range.is_empty() {
            self.deny_top_level_suppressions = !token.kind().is_allowed_before_suppressions()
                && !self.suppression.is_comment_snippet(token_range);
        }

        for piece in token.trailing_trivia_pieces() {
            if matches!(
                piece.kind(),
                TriviaPieceKind::Newline
                    | TriviaPieceKind::MultiLineComment
                    | TriviaPieceKind::Skipped
            ) {
                self.bump_line_index(piece.text(), piece.text_range());
            }

            if piece.kind().is_comment() {
                let range = piece.text_range();
                let suppressions = self.suppression.parse_comment(piece.text(), range);
                self.handle_comment(SuppressionComment {
                    range,
                    suppressions,
                })?;
            }
        }

        ControlFlow::Continue(())
    }

    /// Flush all pending query signals in the queue.  If `cutoff` is specified,
    /// signals that start after this position in the file will be skipped
    fn flush_matches(&mut self, cutoff: Option<TextSize>) -> ControlFlow<Break> {
        while let Some(entry) = self.signal_queue.peek() {
            let start = entry.text_range.start();
            if let Some(cutoff) = cutoff
                && start >= cutoff
            {
                break;
            }

            // Match before filtering by range so suppressions still record
            // signals outside the requested range.
            let is_suppressed_by_host = self.inspector.as_mut().is_some_and(|inspector| {
                inspector.suppresses(
                    entry.category,
                    &entry.rule,
                    &entry.instances,
                    entry.text_range,
                )
            });
            let is_suppressed_by_snippet = self.suppressions.suppresses(
                entry.category,
                &entry.rule,
                &entry.instances,
                entry.text_range,
            );
            if is_suppressed_by_host || is_suppressed_by_snippet {
                self.signal_queue.pop();
                continue;
            }

            if matches!(&entry.rule, SignalRuleKey::Internal)
                || range_match(self.range, entry.text_range)
            {
                // TODO: would be nice to remove suppressed instances, if any, before emitting
                (self.emit_signal)(&*entry.signal)?;
            }

            // Remove signal from the queue.
            self.signal_queue.pop();
        }

        ControlFlow::Continue(())
    }

    /// Reports parser diagnostics and registers parsed suppressions from a comment.
    fn handle_comment(&mut self, comment: SuppressionComment<'_, Diag>) -> ControlFlow<Break> {
        let SuppressionComment {
            range,
            suppressions,
        } = comment;
        for result in suppressions {
            let suppression: AnalyzerSuppression = match result {
                Ok(kind) => kind,
                Err(diag) => {
                    self.suppressions.invalid_suppression_comments.insert(range);

                    // Emit the suppression parser diagnostic
                    let signal = DiagnosticSignal::new(move || {
                        let location = diag.location();
                        let span = location.span.map_or(range, |span| span + range.start());
                        diag.clone().with_file_span(span)
                    });

                    (self.emit_signal)(&signal)?;
                    continue;
                }
            };

            let (reason_text, reason_range) = suppression.reason;
            if reason_text == "<explanation>" {
                self.suppressions.invalid_suppression_comments.insert(range);

                let signal = DiagnosticSignal::new(|| {
                    AnalyzerSuppressionDiagnostic::new(
                        category!("suppressions/incorrect"),
                        reason_range,
                        "A suppression shouldn't have an <explanation> placeholder. Example of suppression: // biome-ignore lint: false positive",
                    )
                });
                (self.emit_signal)(&signal)?;
            }

            if let Err(diagnostic) = self.suppressions.push_suppression(
                &suppression,
                range,
                !self.deny_top_level_suppressions,
            ) {
                self.suppressions.invalid_suppression_comments.insert(range);

                let signal = DiagnosticSignal::new(|| diagnostic.clone());
                (self.emit_signal)(&signal)?;
                continue;
            }

            if let AnalyzerSuppressionVariant::Line = suppression.variant {
                // Expand scope of preceding line comments
                self.suppressions
                    .overlap_last_suppression(*self.line_index + 1, range);
            }
        }

        ControlFlow::Continue(())
    }

    /// Check a piece of source text (token or trivia) for line breaks and
    /// increment the line index accordingly, extending the range of the
    /// current suppression as required
    fn bump_line_index(&mut self, text: &str, range: TextRange) {
        let mut did_match = false;
        for (index, _) in text.match_indices(['\n']) {
            let index = TextSize::try_from(index)
                .expect("integer overflow while converting a suppression line to `TextSize`");
            let range = TextRange::at(range.start(), index);
            did_match = self.suppressions.expand_range(range, *self.line_index);

            *self.line_index += 1;
            self.suppressions.bump_line_index(*self.line_index);
        }

        if !did_match {
            self.suppressions.expand_range(range, *self.line_index);
        }
    }
}

fn range_match(filter: Option<TextRange>, range: TextRange) -> bool {
    filter.is_none_or(|filter| filter.intersect(range).is_some())
}

#[derive(Debug, Clone)]
/// This enum is used to categorize what is disabled by a suppression comment and with what syntax
pub struct AnalyzerSuppression<'a> {
    /// The kind of suppression
    pub(crate) kind: AnalyzerSuppressionKind<'a>,

    /// The range where the `biome-ignore` comment is placed inside the whole text
    pub(crate) ignore_range: Option<TextRange>,

    /// The kind of `biome-ignore` comment used for this suppression
    pub(crate) variant: AnalyzerSuppressionVariant,

    /// The category that this suppression applies to
    pub(crate) category: RuleCategory,

    /// The reason contained in the diagnostic
    pub(crate) reason: (&'a str, TextRange),
}

#[derive(Debug, Clone)]
pub enum AnalyzerSuppressionVariant {
    /// biome-ignore
    Line,
    /// biome-ignore-all
    TopLevel,
    /// biome-ignore-start
    RangeStart,
    /// biome-ignore-end
    RangeEnd,
}

impl From<&SuppressionKind> for AnalyzerSuppressionVariant {
    fn from(value: &SuppressionKind) -> Self {
        match value {
            SuppressionKind::Classic => Self::Line,
            SuppressionKind::All => Self::TopLevel,
            SuppressionKind::RangeStart => Self::RangeStart,
            SuppressionKind::RangeEnd => Self::RangeEnd,
        }
    }
}

impl<'a> AnalyzerSuppression<'a> {
    pub fn everything(category: RuleCategory, reason: (&'a str, TextRange)) -> Self {
        Self {
            kind: AnalyzerSuppressionKind::Everything(category),
            ignore_range: None,
            variant: AnalyzerSuppressionVariant::Line,
            category,
            reason,
        }
    }

    pub fn rule_instance(
        category: RuleCategory,
        rule: &'a str,
        instance: &'a str,
        reason: (&'a str, TextRange),
    ) -> Self {
        Self {
            kind: AnalyzerSuppressionKind::RuleInstance(rule, instance),
            ignore_range: None,
            variant: AnalyzerSuppressionVariant::Line,
            category,
            reason,
        }
    }
    pub fn rule(category: RuleCategory, rule: &'a str, reason: (&'a str, TextRange)) -> Self {
        Self {
            kind: AnalyzerSuppressionKind::Rule(rule),
            ignore_range: None,
            variant: AnalyzerSuppressionVariant::Line,
            category,
            reason,
        }
    }

    pub fn plugin(plugin_name: Option<&'a str>, reason: (&'a str, TextRange)) -> Self {
        Self {
            kind: AnalyzerSuppressionKind::Plugin(plugin_name),
            ignore_range: None,
            variant: AnalyzerSuppressionVariant::Line,
            category: RuleCategory::Lint,
            reason,
        }
    }

    #[must_use]
    pub fn with_ignore_range(mut self, ignore_range: TextRange) -> Self {
        self.ignore_range = Some(ignore_range);
        self
    }

    #[must_use]
    pub fn with_variant(mut self, variant: impl Into<AnalyzerSuppressionVariant>) -> Self {
        self.variant = variant.into();
        self
    }
}
#[derive(Debug, Clone, Eq, PartialEq)]
pub enum AnalyzerSuppressionKind<'a> {
    /// A suppression disabling all lints eg. `// biome-ignore lint`
    Everything(RuleCategory),
    /// A suppression disabling a specific rule eg. `// biome-ignore lint/complexity/useWhile`
    Rule(&'a str),
    /// A suppression to be evaluated by a specific rule eg. `// biome-ignore lint/correctness/useExhaustiveDependencies(foo)`
    RuleInstance(&'a str, &'a str),
    /// A suppression disabling a plugin eg. `// lint/biome-ignore plugin/my-plugin`
    Plugin(Option<&'a str>),
}

/// Takes a [ParsedSuppression] and returns an [AnalyzerSuppression]
pub fn to_analyzer_suppressions(
    suppression: ParsedSuppression,
    piece_range: TextRange,
) -> Vec<AnalyzerSuppression> {
    let mut result = Vec::with_capacity(suppression.categories.len());
    let ignore_range = TextRange::new(
        piece_range.add_start(suppression.range().start()).start(),
        piece_range.add_start(suppression.range().end()).start(),
    );
    let reason_range_rel = suppression.reason_range();
    let reason = (
        suppression.reason,
        TextRange::new(
            piece_range.add_start(reason_range_rel.start()).start(),
            piece_range.add_start(reason_range_rel.end()).start(),
        ),
    );
    for (key, subcategory, value) in suppression.categories {
        // Don't allow skipping of syntax since we want explicit bypasses as an escape hatch only
        if key == category!("lint") || key == category!("assist") {
            if let Ok(category) = RuleCategory::from_str(key.name()) {
                result.push(
                    AnalyzerSuppression::everything(category, reason)
                        .with_variant(&suppression.kind),
                );
            }
        } else if key == category!("lint/plugin") {
            let suppression = AnalyzerSuppression::plugin(subcategory, reason)
                .with_ignore_range(ignore_range)
                .with_variant(&suppression.kind);
            result.push(suppression);
        } else {
            let category = key.name();
            if let Some(rule) = category.strip_prefix("lint/") {
                let suppression = if let Some(instance) = value {
                    AnalyzerSuppression::rule_instance(RuleCategory::Lint, rule, instance, reason)
                        .with_ignore_range(ignore_range)
                } else {
                    AnalyzerSuppression::rule(RuleCategory::Lint, rule, reason)
                        .with_ignore_range(ignore_range)
                }
                .with_variant(&suppression.kind);
                result.push(suppression);
            } else if let Some(action) = category.strip_prefix("assist/") {
                // action instances aren't supported yet
                let suppression = AnalyzerSuppression::rule(RuleCategory::Action, action, reason)
                    .with_ignore_range(ignore_range)
                    .with_variant(&suppression.kind);
                result.push(suppression);
            } else if let Some(rule) = category.strip_prefix("syntax/") {
                let suppression = AnalyzerSuppression::rule(RuleCategory::Syntax, rule, reason)
                    .with_ignore_range(ignore_range)
                    .with_variant(&suppression.kind);
                result.push(suppression);
            }
        }
    }

    result
}

impl AnalyzerSuppression<'_> {
    pub const fn is_top_level(&self) -> bool {
        matches!(self.variant, AnalyzerSuppressionVariant::TopLevel)
    }
    pub const fn is_range_start(&self) -> bool {
        matches!(self.variant, AnalyzerSuppressionVariant::RangeStart)
    }
    pub const fn is_range_end(&self) -> bool {
        matches!(self.variant, AnalyzerSuppressionVariant::RangeEnd)
    }
    pub const fn is_line(&self) -> bool {
        matches!(self.variant, AnalyzerSuppressionVariant::Line)
    }
}

/// Payload received by the function responsible to mark a suppression comment
pub struct SuppressionCommentEmitterPayload<'a, L: Language> {
    /// The possible offset found in the [TextRange] of the emitted diagnostic
    pub token_offset: TokenAtOffset<SyntaxToken<L>>,
    /// A [BatchMutation] where the consumer can apply the suppression comment
    pub mutation: &'a mut BatchMutation<L>,
    /// A string equals to "biome-ignore: lint(<RULE_GROUP>/<RULE_NAME>)"
    pub suppression_text: &'a str,
    /// The original range of the diagnostic where the rule was triggered
    pub diagnostic_text_range: &'a TextRange,
    /// Explanation for the suppression to be used with `--suppress` and `--reason`
    pub suppression_reason: &'a str,
}

type SignalHandler<'a, L, Break> = &'a mut dyn FnMut(&dyn AnalyzerSignal<L>) -> ControlFlow<Break>;

/// Reserved group name used to select analyzer plugins through [RuleFilter::Group].
pub const PLUGIN_GROUP: &str = "plugin";

/// Allow filtering a single rule or group of rules by their names
#[derive(Clone, Copy, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum RuleFilter<'a> {
    Group(&'a str),
    Rule(&'a str, &'a str),
}

impl<'a> RuleFilter<'a> {
    // Returns the group name of this filter.
    pub fn group(self) -> &'a str {
        match self {
            RuleFilter::Group(group) => group,
            RuleFilter::Rule(group, _) => group,
        }
    }
    /// Return `true` if the group `G` matches this filter
    pub fn match_group<G: RuleGroup>(self) -> bool {
        self.match_group_name(G::NAME)
    }

    #[inline]
    pub fn match_group_name(self, group_name: &str) -> bool {
        match self {
            RuleFilter::Group(group) => group == group_name,
            RuleFilter::Rule(group, _) => group == group_name,
        }
    }

    /// Return `true` if the rule `R` matches this filter
    pub fn match_rule<R>(self) -> bool
    where
        R: Rule,
    {
        self.match_rule_name(<R::Group as RuleGroup>::NAME, R::METADATA.name)
    }

    #[inline]
    pub fn match_rule_name(self, group_name: &str, rule_name: &str) -> bool {
        match self {
            RuleFilter::Group(group) => group == group_name,
            RuleFilter::Rule(group, rule) => group == group_name && rule == rule_name,
        }
    }
}

impl Debug for RuleFilter<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        Display::fmt(self, f)
    }
}

impl Display for RuleFilter<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            RuleFilter::Group(group) => {
                write!(f, "{group}")
            }
            RuleFilter::Rule(group, rule) => {
                write!(f, "{group}/{rule}")
            }
        }
    }
}

impl biome_console::fmt::Display for RuleFilter<'_> {
    fn fmt(&self, fmt: &mut biome_console::fmt::Formatter) -> std::io::Result<()> {
        match self {
            RuleFilter::Group(group) => {
                write!(fmt, "{group}")
            }
            RuleFilter::Rule(group, rule) => {
                write!(fmt, "{group}/{rule}")
            }
        }
    }
}

/// Allows filtering the list of rules that will be executed in a run of the analyzer,
/// and at what source code range signals (diagnostics or actions) may be raised
#[derive(Debug, Default, Clone, Copy)]
pub struct AnalysisFilter<'a> {
    /// Only allow rules with these categories to emit signals
    pub categories: RuleCategories,
    /// Only allow rules matching these names to emit signals
    /// If `enabled_rules` is set to `None`, then all rules are enabled.
    pub enabled_rules: Option<&'a [RuleFilter<'a>]>,
    /// Do not allow rules matching these names to emit signals
    pub disabled_rules: &'a [RuleFilter<'a>],
    /// Only emit signals matching this text range
    pub range: Option<TextRange>,
}

impl<'analysis> AnalysisFilter<'analysis> {
    /// It creates a new filter with the set of [enabled rules](RuleFilter) passed as argument
    pub fn from_enabled_rules(enabled_rules: &'analysis [RuleFilter<'analysis>]) -> Self {
        Self {
            enabled_rules: Some(enabled_rules),
            ..AnalysisFilter::default()
        }
    }

    /// Return `true` if the category `C` matches this filter
    pub fn match_category<C: GroupCategory>(&self) -> bool {
        self.categories.contains(C::CATEGORY)
    }

    /// Return `true` if the group `G` matches this filter
    pub fn match_group<G: RuleGroup>(&self) -> bool {
        self.match_category::<G::Category>() && self.match_group_name(G::NAME)
    }

    fn match_group_name(&self, group_name: &'static str) -> bool {
        self.enabled_rules.is_none_or(|enabled_rules| {
            enabled_rules
                .iter()
                .any(|filter| filter.match_group_name(group_name))
        }) && !self.disabled_rules.iter().any(|filter| {
            matches!(filter, RuleFilter::Group(_)) && filter.match_group_name(group_name)
        })
    }

    /// Return `true` if the rule `R` matches this filter
    pub fn match_rule<R: Rule>(&self) -> bool {
        self.match_category::<<R::Group as RuleGroup>::Category>()
            && self.match_rule_name(<R::Group as RuleGroup>::NAME, R::METADATA.name)
    }

    fn match_rule_name(&self, group_name: &'static str, rule_name: &'static str) -> bool {
        self.enabled_rules.is_none_or(|enabled_rules| {
            enabled_rules
                .iter()
                .any(|filter| filter.match_rule_name(group_name, rule_name))
        }) && !self
            .disabled_rules
            .iter()
            .any(|filter| filter.match_rule_name(group_name, rule_name))
    }

    /// Return `true` if analyzer plugins match this filter.
    pub fn match_plugins(&self) -> bool {
        self.categories.is_lint()
            && !self
                .disabled_rules
                .iter()
                .any(|filter| matches!(filter, RuleFilter::Group(group) if *group == PLUGIN_GROUP))
    }
}

/// Utility type to be used as a default value for the `B` generic type on
/// `analyze` when the provided callback never breaks
///
/// This should eventually get replaced with the `!` type when it gets stabilized
pub enum Never {}

/// Type alias of [ops::ControlFlow] with the `B` generic type defaulting to [Never]
///
/// By default, the analysis loop never breaks, so it behaves mostly like
/// `let b = loop {};` and has a "break type" of `!` (the `!` type isn't stable
/// yet, so I'm using an empty enum instead, but they're identical for this
/// purpose)
///
/// In practice, it's not really a `loop` but a `for` because it's iterating on
/// all nodes in the syntax tree, so when it reaches the end of the iterator
/// the loop will exit but without producing a value of type `B`: for this
/// reason the `analyze` function returns an `Option<B>` that's set to
/// `Some(B)` if the callback did break, and `None` if the analysis reached the
/// end of the file.
///
/// Most consumers of the analyzer will want to analyze the entire file at once
/// and never break, so using [Never] as the type of `B` in this case lets the
/// compiler know the `ControlFlow::Break` branch will never be taken and can
/// be optimized out, as well as completely remove the `return Some` case
/// (`Option<Never>` has a size of 0 and can be elided, while `Option<()>` has
/// a size of 1 as it still need to store a discriminant)
pub type ControlFlow<B = Never> = ops::ControlFlow<B>;

#[cfg(test)]
mod tests {
    use crate::{AnalysisFilter, PLUGIN_GROUP, RuleCategories, RuleCategory, RuleFilter};

    fn lint_filter<'a>(
        enabled: Option<&'a [RuleFilter<'a>]>,
        disabled: &'a [RuleFilter<'a>],
    ) -> AnalysisFilter<'a> {
        AnalysisFilter {
            categories: RuleCategories::all(),
            enabled_rules: enabled,
            disabled_rules: disabled,
            range: None,
        }
    }

    #[test]
    fn plugins_match_by_default() {
        // Normal run: rules are enabled by config, plugins are not in `disabled_rules`.
        let enabled = [RuleFilter::Rule("suspicious", "noDebugger")];
        assert!(lint_filter(Some(&enabled), &[]).match_plugins());
        assert!(lint_filter(None, &[]).match_plugins());
    }

    #[test]
    fn plugins_do_not_match_when_group_is_disabled() {
        // The caller adds the reserved `plugin` group to `disabled_rules` when `--only`
        // excludes plugins or `--skip=plugin` is used.
        let disabled = [RuleFilter::Group(PLUGIN_GROUP)];
        assert!(!lint_filter(None, &disabled).match_plugins());

        // Disabling wins even if the group also appears in `enabled_rules`.
        let enabled = [RuleFilter::Group(PLUGIN_GROUP)];
        assert!(!lint_filter(Some(&enabled), &disabled).match_plugins());
    }

    #[test]
    fn plugins_do_not_match_outside_lint() {
        // Plugins are lint diagnostics; an assist-only pass must not run them.
        let filter = AnalysisFilter {
            categories: RuleCategories::from(RuleCategory::Action),
            ..AnalysisFilter::default()
        };
        assert!(!filter.match_plugins());
    }
}
