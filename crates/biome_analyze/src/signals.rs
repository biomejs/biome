use crate::categories::{
    SUPPRESSION_INLINE_ACTION_CATEGORY, SUPPRESSION_TOP_LEVEL_ACTION_CATEGORY,
};
use crate::{
    AnalyzerDiagnostic, AnalyzerOptions, FixKind, GroupCategory, OtherActionCategory, PLUGIN_GROUP,
    PluginActionData, Queryable, RuleCategory, RuleDiagnostic, RuleGroup, ServiceBag,
    SuppressionAction,
    categories::ActionCategory,
    context::RuleContext,
    registry::{LanguageRoot, RuleLanguage, RuleRoot},
    rule::{
        Rule, RuleAction, RuleMetadata, SuppressAction, build_inline_suppression,
        build_top_level_suppression,
    },
};
use biome_console::{MarkupBuf, markup};
use biome_diagnostics::{
    Applicability, CodeSuggestion, DiagnosticTags, Error, advice::CodeSuggestionAdvice,
};
use biome_rowan::{BatchMutation, Language, SyntaxNode, TextRange};
use biome_text_edit::TextEdit;
use enumflags2::{BitFlag, BitFlags, bitflags};
use std::borrow::Cow;
use std::iter::FusedIterator;
use std::marker::PhantomData;
use std::vec::IntoIter;

/// Select which action categories should be computed by the analyzer.
#[derive(Debug, Copy, Clone, Eq, PartialEq)]
pub struct ActionFilter(pub BitFlags<ActionKind>);

#[derive(Debug, Copy, Clone, Eq, PartialEq)]
#[bitflags]
#[repr(u8)]
pub enum ActionKind {
    RuleFix = 1 << 0,
    InlineSuppression = 1 << 1,
    ToplevelSuppression = 1 << 2,
}

impl ActionFilter {
    pub fn all() -> Self {
        let all: BitFlags<ActionKind> = ActionKind::all();
        Self(all)
    }

    pub fn rule_fix() -> Self {
        let mut filter = ActionKind::empty();
        filter.insert(ActionKind::RuleFix);
        Self(filter)
    }

    pub fn inline_suppression() -> Self {
        let mut filter = ActionKind::empty();
        filter.insert(ActionKind::InlineSuppression);
        Self(filter)
    }

    pub fn toplevel_suppression() -> Self {
        let mut filter = ActionKind::empty();
        filter.insert(ActionKind::ToplevelSuppression);
        Self(filter)
    }

    pub fn has_actions(&self) -> bool {
        !self.0.is_empty()
    }

    pub fn is_rule_fix(&self) -> bool {
        self.0.contains(ActionKind::RuleFix)
    }

    pub fn is_inline_suppression(&self) -> bool {
        self.0.contains(ActionKind::InlineSuppression)
    }
    pub fn is_toplevel_suppression(&self) -> bool {
        self.0.contains(ActionKind::ToplevelSuppression)
    }
}

/// Lightweight description of an available action, without the expensive
/// [`BatchMutation`]. Used by `codeAction/resolve` to defer edit computation.
#[derive(Debug, Clone)]
pub struct ActionMetadata {
    pub rule_name: Option<(&'static str, &'static str)>,
    pub category: ActionCategory,
    pub applicability: Applicability,
}

/// Event raised by the analyzer when a [Rule](crate::Rule)
/// emits a diagnostic, a code action, or both
pub trait AnalyzerSignal<L: Language> {
    fn diagnostic(&self) -> Option<AnalyzerDiagnostic>;
    fn actions(&self, filter: ActionFilter) -> AnalyzerActionIter<L>;
    /// Returns lightweight metadata about available actions without computing
    /// mutations. This is cheap — no [`BatchMutation`] or tree clones.
    fn actions_metadata(&self) -> Vec<ActionMetadata>;
    fn transformations(&self) -> AnalyzerTransformationIter<L>;
}

/// Simple implementation of [AnalyzerSignal] generating a [AnalyzerDiagnostic]
/// from a provided factory function. Optionally, this signal can be configured
/// to also emit a code action, by calling `.with_action` with a secondary
/// factory function for said action.
pub struct DiagnosticSignal<D, A, L, T, Tr> {
    diagnostic: D,
    action: A,
    transformation: Tr,
    _diag: PhantomData<(L, T)>,
}

impl<L: Language, D, T>
    DiagnosticSignal<
        D,
        fn() -> Option<AnalyzerAction<L>>,
        L,
        T,
        fn() -> Option<AnalyzerTransformation<L>>,
    >
where
    D: Fn() -> T,
    Error: From<T>,
{
    pub fn new(factory: D) -> Self {
        Self {
            diagnostic: factory,
            action: || None,
            transformation: || None,
            _diag: PhantomData,
        }
    }
}

impl<L: Language, D, A, T, Tr> DiagnosticSignal<D, A, L, T, Tr> {
    pub fn with_action<B>(self, factory: B) -> DiagnosticSignal<D, B, L, T, Tr>
    where
        B: Fn() -> Option<AnalyzerAction<L>>,
    {
        DiagnosticSignal {
            diagnostic: self.diagnostic,
            action: factory,
            transformation: self.transformation,
            _diag: PhantomData,
        }
    }
}

impl<L: Language, D, A, T, Tr> AnalyzerSignal<L> for DiagnosticSignal<D, A, L, T, Tr>
where
    D: Fn() -> T,
    Error: From<T>,
    A: Fn() -> Option<AnalyzerAction<L>>,
    Tr: Fn() -> Option<AnalyzerTransformation<L>>,
{
    fn diagnostic(&self) -> Option<AnalyzerDiagnostic> {
        let diag = (self.diagnostic)();
        let error = Error::from(diag);
        Some(AnalyzerDiagnostic::from_error(error))
    }

    fn actions(&self, filter: ActionFilter) -> AnalyzerActionIter<L> {
        if filter.is_rule_fix()
            && let Some(action) = (self.action)()
        {
            return AnalyzerActionIter::new([action]);
        }
        AnalyzerActionIter::new(vec![])
    }

    fn actions_metadata(&self) -> Vec<ActionMetadata> {
        Vec::new()
    }

    fn transformations(&self) -> AnalyzerTransformationIter<L> {
        if let Some(transformation) = (self.transformation)() {
            AnalyzerTransformationIter::new([transformation])
        } else {
            AnalyzerTransformationIter::new(vec![])
        }
    }
}

/// Signal backed by a lazily built diagnostic that also exposes inline and
/// top-level suppression actions for the rule identified by `rule_name`.
pub struct SuppressibleDiagnosticSignal<'phase, D, L: Language, T> {
    diagnostic: D,
    rule_name: (&'static str, &'static str),
    category: RuleCategory,
    text_range: TextRange,
    file_root: &'phase LanguageRoot<L>,
    suppression_action: &'phase dyn SuppressionAction<Language = L>,
    options: &'phase AnalyzerOptions,
    _diag: PhantomData<T>,
}

impl<'phase, D, L: Language, T> SuppressibleDiagnosticSignal<'phase, D, L, T>
where
    D: Fn() -> T,
    Error: From<T>,
{
    pub fn new(
        diagnostic: D,
        rule_name: (&'static str, &'static str),
        category: RuleCategory,
        text_range: TextRange,
        file_root: &'phase LanguageRoot<L>,
        suppression_action: &'phase dyn SuppressionAction<Language = L>,
        options: &'phase AnalyzerOptions,
    ) -> Self {
        Self {
            diagnostic,
            rule_name,
            category,
            text_range,
            file_root,
            suppression_action,
            options,
            _diag: PhantomData,
        }
    }
}

impl<D, L: Language, T> AnalyzerSignal<L> for SuppressibleDiagnosticSignal<'_, D, L, T>
where
    D: Fn() -> T,
    Error: From<T>,
{
    fn diagnostic(&self) -> Option<AnalyzerDiagnostic> {
        let diag = (self.diagnostic)();
        let error = Error::from(diag);
        Some(AnalyzerDiagnostic::from_error(error))
    }

    fn actions(&self, filter: ActionFilter) -> AnalyzerActionIter<L> {
        let mut actions = Vec::new();
        let (group_name, rule_name) = self.rule_name;

        if filter.is_inline_suppression()
            && let Some(action) = build_inline_suppression(
                self.file_root.clone(),
                &self.text_range,
                self.category,
                group_name,
                rule_name,
                self.suppression_action,
                self.options.suppression_reason.as_deref(),
            )
        {
            actions.push(suppress_action_to_analyzer_action(
                self.rule_name,
                ActionCategory::Other(OtherActionCategory::InlineSuppression),
                action,
            ));
        }

        if filter.is_toplevel_suppression()
            && let Some(action) = build_top_level_suppression(
                self.file_root.clone(),
                self.category,
                group_name,
                rule_name,
                self.suppression_action,
            )
        {
            actions.push(suppress_action_to_analyzer_action(
                self.rule_name,
                ActionCategory::Other(OtherActionCategory::ToplevelSuppression),
                action,
            ));
        }

        AnalyzerActionIter::new(actions)
    }

    fn actions_metadata(&self) -> Vec<ActionMetadata> {
        if !matches!(
            self.category,
            RuleCategory::Lint | RuleCategory::Action | RuleCategory::Syntax
        ) {
            return Vec::new();
        }
        let rule_name = Some(self.rule_name);
        vec![
            ActionMetadata {
                rule_name,
                category: ActionCategory::Other(OtherActionCategory::InlineSuppression),
                applicability: Applicability::Always,
            },
            ActionMetadata {
                rule_name,
                category: ActionCategory::Other(OtherActionCategory::ToplevelSuppression),
                applicability: Applicability::Always,
            },
        ]
    }

    fn transformations(&self) -> AnalyzerTransformationIter<L> {
        AnalyzerTransformationIter::new(vec![])
    }
}

/// Implementation of [AnalyzerSignal] for plugin diagnostics that preserves
/// the [RuleDiagnostic] as [DiagnosticKind::Rule](crate::diagnostics::DiagnosticKind::Rule),
/// ensuring diagnostic offset adjustments are correctly applied for embedded
/// languages (Vue, Svelte, Astro).
///
/// Unlike [DiagnosticSignal] which converts through [Error] into
/// [DiagnosticKind::Raw](crate::diagnostics::DiagnosticKind::Raw), this type
/// directly converts via `AnalyzerDiagnostic::from(RuleDiagnostic)`.
pub struct PluginSignal<'phase, L: Language> {
    diagnostic: RuleDiagnostic,
    plugin_action: Option<PluginActionData>,
    root: Option<SyntaxNode<L>>,
    suppression: Option<PluginSuppression<'phase, L>>,
}

/// Context required to build suppression comments for a plugin diagnostic.
struct PluginSuppression<'phase, L: Language> {
    /// Name used in `lint/plugin/<name>` suppression comments.
    plugin_name: Box<str>,
    file_root: &'phase LanguageRoot<L>,
    suppression_action: &'phase dyn SuppressionAction<Language = L>,
    options: &'phase AnalyzerOptions,
}

impl<'phase, L: Language> PluginSignal<'phase, L> {
    pub fn new(diagnostic: RuleDiagnostic) -> Self {
        Self {
            diagnostic,
            plugin_action: None,
            root: None,
            suppression: None,
        }
    }

    pub fn with_plugin_action(mut self, action: Option<PluginActionData>) -> Self {
        self.plugin_action = action;
        self
    }

    pub fn with_root(mut self, root: SyntaxNode<L>) -> Self {
        self.root = Some(root);
        self
    }

    /// Enables suppression actions for `lint/plugin/<plugin_name>`.
    pub fn with_suppression(
        mut self,
        plugin_name: Box<str>,
        file_root: &'phase LanguageRoot<L>,
        suppression_action: &'phase dyn SuppressionAction<Language = L>,
        options: &'phase AnalyzerOptions,
    ) -> Self {
        self.suppression = Some(PluginSuppression {
            plugin_name,
            file_root,
            suppression_action,
            options,
        });
        self
    }

    /// Verbose diagnostics, such as GritQL `log()` output, aren't suppressed.
    fn suppression(&self) -> Option<&PluginSuppression<'phase, L>> {
        if self.diagnostic.tags.contains(DiagnosticTags::VERBOSE) {
            return None;
        }
        self.suppression.as_ref()
    }

    fn rule_fix_action(&self) -> Option<AnalyzerAction<L>> {
        let action_data = self.plugin_action.as_ref()?;
        let root = self.root.as_ref()?;

        Some(AnalyzerAction {
            rule_name: None,
            category: ActionCategory::QuickFix(Cow::Borrowed("plugin")),
            applicability: action_data.applicability,
            message: markup!({ action_data.message }).to_owned(),
            mutation: BatchMutation::new(root.clone()),
            text_edit: Some((action_data.source_range, action_data.text_edit.clone())),
        })
    }
}

impl<L: Language> AnalyzerSignal<L> for PluginSignal<'_, L> {
    fn diagnostic(&self) -> Option<AnalyzerDiagnostic> {
        Some(AnalyzerDiagnostic::from(self.diagnostic.clone()))
    }

    fn actions(&self, filter: ActionFilter) -> AnalyzerActionIter<L> {
        let mut actions = Vec::new();

        if filter.is_rule_fix()
            && let Some(action) = self.rule_fix_action()
        {
            actions.push(action);
        }

        if let Some(suppression) = self.suppression() {
            if filter.is_inline_suppression()
                && let Some(text_range) = self.diagnostic.span()
                && let Some(action) = build_inline_suppression(
                    suppression.file_root.clone(),
                    &text_range,
                    RuleCategory::Lint,
                    PLUGIN_GROUP,
                    &suppression.plugin_name,
                    suppression.suppression_action,
                    suppression.options.suppression_reason.as_deref(),
                )
            {
                actions.push(plugin_suppress_action_to_analyzer_action(
                    ActionCategory::Other(OtherActionCategory::InlineSuppression),
                    action,
                ));
            }

            if filter.is_toplevel_suppression()
                && let Some(action) = build_top_level_suppression(
                    suppression.file_root.clone(),
                    RuleCategory::Lint,
                    PLUGIN_GROUP,
                    &suppression.plugin_name,
                    suppression.suppression_action,
                )
            {
                actions.push(plugin_suppress_action_to_analyzer_action(
                    ActionCategory::Other(OtherActionCategory::ToplevelSuppression),
                    action,
                ));
            }
        }

        AnalyzerActionIter::new(actions)
    }

    fn actions_metadata(&self) -> Vec<ActionMetadata> {
        Vec::new()
    }

    fn transformations(&self) -> AnalyzerTransformationIter<L> {
        AnalyzerTransformationIter::new(vec![])
    }
}

/// Plugin names aren't `'static`, so these actions have no `rule_name`.
fn plugin_suppress_action_to_analyzer_action<L: Language>(
    category: ActionCategory,
    action: SuppressAction<L>,
) -> AnalyzerAction<L> {
    AnalyzerAction {
        rule_name: None,
        category,
        applicability: Applicability::Always,
        mutation: action.mutation,
        message: action.message,
        text_edit: None,
    }
}

/// Code Action object returned by the analyzer, generated from a [crate::RuleAction]
/// with additional information about the rule injected by the analyzer
///
/// This struct can be converted into a [CodeSuggestion] and injected into
/// a diagnostic emitted by the same signal
#[derive(Debug, Clone)]
pub struct AnalyzerAction<L: Language> {
    pub rule_name: Option<(&'static str, &'static str)>,
    pub category: ActionCategory,
    pub applicability: Applicability,
    pub message: MarkupBuf,
    pub mutation: BatchMutation<L>,
    /// Pre-computed text edit for plugin rewrites. Takes precedence over mutation.
    pub text_edit: Option<(TextRange, TextEdit)>,
}

impl<L: Language> AnalyzerAction<L> {
    pub fn is_suppression(&self) -> bool {
        self.is_inline_suppression() || self.is_top_level_suppression()
    }

    pub fn is_inline_suppression(&self) -> bool {
        self.category.matches(SUPPRESSION_INLINE_ACTION_CATEGORY)
    }

    pub fn is_top_level_suppression(&self) -> bool {
        self.category.matches(SUPPRESSION_TOP_LEVEL_ACTION_CATEGORY)
    }
}

pub struct AnalyzerActionIter<L: Language> {
    analyzer_actions: IntoIter<AnalyzerAction<L>>,
}

impl<L: Language> Default for AnalyzerActionIter<L> {
    fn default() -> Self {
        Self {
            analyzer_actions: vec![].into_iter(),
        }
    }
}

impl<L: Language> From<AnalyzerAction<L>> for CodeSuggestionAdvice<MarkupBuf> {
    fn from(action: AnalyzerAction<L>) -> Self {
        let (_, suggestion) = action
            .text_edit
            .or_else(|| action.mutation.to_text_range_and_edit())
            .unwrap_or_default();
        Self {
            applicability: action.applicability,
            msg: action.message,
            suggestion,
        }
    }
}

impl<L: Language> From<AnalyzerAction<L>> for CodeSuggestionItem {
    fn from(action: AnalyzerAction<L>) -> Self {
        let (range, suggestion) = action
            .text_edit
            .or_else(|| action.mutation.to_text_range_and_edit())
            .unwrap_or_default();

        Self {
            rule_name: action.rule_name,
            category: action.category,
            suggestion: CodeSuggestion {
                span: range,
                applicability: action.applicability,
                msg: action.message,
                suggestion,
                labels: vec![],
            },
        }
    }
}

impl<L: Language> AnalyzerActionIter<L> {
    pub fn new<I>(actions: I) -> Self
    where
        I: IntoIterator<Item = AnalyzerAction<L>>,
        I::IntoIter: ExactSizeIterator,
    {
        Self {
            analyzer_actions: actions
                .into_iter()
                .collect::<Vec<AnalyzerAction<L>>>()
                .into_iter(),
        }
    }
}

impl<L: Language> Iterator for AnalyzerActionIter<L> {
    type Item = AnalyzerAction<L>;

    fn next(&mut self) -> Option<Self::Item> {
        self.analyzer_actions.next()
    }
}

impl<L: Language> FusedIterator for AnalyzerActionIter<L> {}

impl<L: Language> ExactSizeIterator for AnalyzerActionIter<L> {
    fn len(&self) -> usize {
        self.analyzer_actions.len()
    }
}

pub struct CodeSuggestionAdviceIter<L: Language> {
    iter: IntoIter<AnalyzerAction<L>>,
}

impl<L: Language> Iterator for CodeSuggestionAdviceIter<L> {
    type Item = CodeSuggestionAdvice<MarkupBuf>;

    fn next(&mut self) -> Option<Self::Item> {
        let action = self.iter.next()?;
        Some(action.into())
    }
}

impl<L: Language> FusedIterator for CodeSuggestionAdviceIter<L> {}

impl<L: Language> ExactSizeIterator for CodeSuggestionAdviceIter<L> {
    fn len(&self) -> usize {
        self.iter.len()
    }
}

pub struct CodeActionIter<L: Language> {
    iter: IntoIter<AnalyzerAction<L>>,
}

pub struct CodeSuggestionItem {
    pub category: ActionCategory,
    pub suggestion: CodeSuggestion,
    pub rule_name: Option<(&'static str, &'static str)>,
}

impl<L: Language> Iterator for CodeActionIter<L> {
    type Item = CodeSuggestionItem;

    fn next(&mut self) -> Option<Self::Item> {
        let action = self.iter.next()?;
        Some(action.into())
    }
}

impl<L: Language> FusedIterator for CodeActionIter<L> {}

impl<L: Language> ExactSizeIterator for CodeActionIter<L> {
    fn len(&self) -> usize {
        self.iter.len()
    }
}

impl<L: Language> AnalyzerActionIter<L> {
    /// Returns an iterator that yields [CodeSuggestionAdvice]
    pub fn into_code_suggestion_advices(self) -> CodeSuggestionAdviceIter<L> {
        CodeSuggestionAdviceIter {
            iter: self.analyzer_actions,
        }
    }

    /// Returns an iterator that yields [CodeAction]
    pub fn into_code_action_iter(self) -> CodeActionIter<L> {
        CodeActionIter {
            iter: self.analyzer_actions,
        }
    }
}

pub struct AnalyzerTransformationIter<L: Language> {
    analyzer_transformations: IntoIter<AnalyzerTransformation<L>>,
}

impl<L: Language> Default for AnalyzerTransformationIter<L> {
    fn default() -> Self {
        Self {
            analyzer_transformations: vec![].into_iter(),
        }
    }
}

impl<L: Language> AnalyzerTransformationIter<L> {
    pub fn new<I>(transformations: I) -> Self
    where
        I: IntoIterator<Item = AnalyzerTransformation<L>>,
        I::IntoIter: ExactSizeIterator,
    {
        Self {
            analyzer_transformations: transformations
                .into_iter()
                .collect::<Vec<AnalyzerTransformation<L>>>()
                .into_iter(),
        }
    }
}

impl<L: Language> Iterator for AnalyzerTransformationIter<L> {
    type Item = AnalyzerTransformation<L>;

    fn next(&mut self) -> Option<Self::Item> {
        self.analyzer_transformations.next()
    }
}
impl<L: Language> FusedIterator for AnalyzerTransformationIter<L> {}

impl<L: Language> ExactSizeIterator for AnalyzerTransformationIter<L> {
    fn len(&self) -> usize {
        self.analyzer_transformations.len()
    }
}

#[derive(Debug, Clone)]
pub struct AnalyzerTransformation<L: Language> {
    pub mutation: BatchMutation<L>,
}

/// Analyzer-internal implementation of [AnalyzerSignal] for a specific [Rule](crate::registry::Rule)
pub(crate) struct RuleSignal<'phase, R: Rule> {
    root: &'phase RuleRoot<R>,
    query_result: <<R as Rule>::Query as Queryable>::Output,
    state: R::State,
    services: &'phase ServiceBag,
    /// An optional action to suppress the rule.
    suppression_action: &'phase dyn SuppressionAction<Language = RuleLanguage<R>>,
    /// A list of strings that are considered "globals" inside the analyzer
    options: &'phase AnalyzerOptions,
}

impl<'phase, R> RuleSignal<'phase, R>
where
    R: Rule + 'static,
{
    pub(crate) fn new(
        root: &'phase RuleRoot<R>,
        query_result: <<R as Rule>::Query as Queryable>::Output,
        state: R::State,
        services: &'phase ServiceBag,
        suppression_action: &'phase dyn SuppressionAction<
            Language = <<R as Rule>::Query as Queryable>::Language,
        >,
        options: &'phase AnalyzerOptions,
    ) -> Self {
        Self {
            root,
            query_result,
            state,
            services,
            suppression_action,
            options,
        }
    }
}

impl<R> AnalyzerSignal<RuleLanguage<R>> for RuleSignal<'_, R>
where
    R: Rule<Options: Default> + 'static,
{
    fn diagnostic(&self) -> Option<AnalyzerDiagnostic> {
        let globals = self.options.globals();
        let preferred_quote = self.options.preferred_quote();
        let preferred_jsx_quote = self.options.preferred_jsx_quote();
        let preferred_indentation = self.options.preferred_indentation();
        let options = self.options.rule_options::<R>().unwrap_or_default();
        let ctx = RuleContext::new(
            &self.query_result,
            self.root,
            self.services,
            globals,
            self.options.file_path.as_path(),
            &options,
            preferred_quote,
            preferred_jsx_quote,
            preferred_indentation,
            self.options.jsx_runtime(),
            self.options.jsx_factory(),
            self.options.jsx_fragment_factory(),
            self.options.working_directory.as_deref(),
        )
        .ok()?;

        R::diagnostic(&ctx, &self.state).map(|diagnostic| {
            build_analyzer_diagnostic(diagnostic, ctx.metadata(), <R::Group as RuleGroup>::NAME)
        })
    }

    fn actions(&self, filter: ActionFilter) -> AnalyzerActionIter<RuleLanguage<R>> {
        let globals = self.options.globals();
        let configured_fix_kind = self.options.rule_fix_kind::<R>();

        // When fix is set to "none", disable the rule fix but still allow
        // suppression actions.
        let fix_disabled = matches!(configured_fix_kind, Some(FixKind::None));
        let configured_applicability = if filter.is_rule_fix() && !fix_disabled {
            if let Some(fix_kind) = configured_fix_kind {
                match fix_kind {
                    FixKind::None => None,
                    FixKind::Safe => Some(Applicability::Always),
                    FixKind::Unsafe => Some(Applicability::MaybeIncorrect),
                }
            } else {
                None
            }
        } else {
            None
        };
        let options = self.options.rule_options::<R>().unwrap_or_default();
        let ctx = RuleContext::new(
            &self.query_result,
            self.root,
            self.services,
            globals,
            self.options.file_path.as_path(),
            &options,
            self.options.preferred_quote(),
            self.options.preferred_jsx_quote(),
            self.options.preferred_indentation(),
            self.options.jsx_runtime(),
            self.options.jsx_factory(),
            self.options.jsx_fragment_factory(),
            self.options.working_directory.as_deref(),
        )
        .ok();
        let mut actions = Vec::new();
        if let Some(ctx) = ctx {
            let rule_name = (<R::Group as RuleGroup>::NAME, R::METADATA.name);

            if filter.is_rule_fix()
                && !fix_disabled
                && let Some(action) = R::action(&ctx, &self.state)
            {
                actions.push(rule_action_to_analyzer_action(
                    rule_name,
                    configured_applicability,
                    action,
                ));
            }

            if filter.is_inline_suppression()
                && let Some(text_range) = R::text_range(&ctx, &self.state)
                && let Some(suppression_action) = R::inline_suppression(
                    &ctx,
                    &text_range,
                    self.suppression_action,
                    self.options.suppression_reason.as_deref(),
                )
            {
                actions.push(suppress_action_to_analyzer_action(
                    rule_name,
                    ActionCategory::Other(OtherActionCategory::InlineSuppression),
                    suppression_action,
                ));
            }

            if filter.is_toplevel_suppression()
                && let Some(suppression_action) =
                    R::top_level_suppression(&ctx, self.suppression_action)
            {
                actions.push(suppress_action_to_analyzer_action(
                    rule_name,
                    ActionCategory::Other(OtherActionCategory::ToplevelSuppression),
                    suppression_action,
                ));
            }

            AnalyzerActionIter::new(actions)
        } else {
            AnalyzerActionIter::new(vec![])
        }
    }

    fn actions_metadata(&self) -> Vec<ActionMetadata> {
        build_actions_metadata(
            (<R::Group as RuleGroup>::NAME, R::METADATA.name),
            <<R::Group as RuleGroup>::Category as GroupCategory>::CATEGORY,
            self.options.rule_fix_kind::<R>(),
            &R::METADATA,
        )
    }

    fn transformations(&self) -> AnalyzerTransformationIter<RuleLanguage<R>> {
        let globals = self.options.globals();
        let options = self.options.rule_options::<R>().unwrap_or_default();
        let ctx = RuleContext::new(
            &self.query_result,
            self.root,
            self.services,
            globals,
            self.options.file_path.as_path(),
            &options,
            self.options.preferred_quote(),
            self.options.preferred_jsx_quote(),
            self.options.preferred_indentation(),
            self.options.jsx_runtime(),
            self.options.jsx_factory(),
            self.options.jsx_fragment_factory(),
            self.options.working_directory.as_deref(),
        )
        .ok();
        if let Some(ctx) = ctx {
            let mut transformations = Vec::new();
            let mutation = R::transform(&ctx, &self.state);
            if let Some(mutation) = mutation {
                let transformation = AnalyzerTransformation { mutation };
                transformations.push(transformation)
            }
            AnalyzerTransformationIter::new(transformations)
        } else {
            AnalyzerTransformationIter::new(vec![])
        }
    }
}

/// Post-processing of [AnalyzerSignal::diagnostic] for [RuleSignal], kept out
/// of the generic method so it is compiled once instead of once per rule.
fn build_analyzer_diagnostic(
    mut diagnostic: RuleDiagnostic,
    metadata: &RuleMetadata,
    group_name: &'static str,
) -> AnalyzerDiagnostic {
    diagnostic.severity = metadata.severity;

    if let Some(issue_number) = metadata.issue_number {
        let url = format!("https://github.com/biomejs/biome/issues/{issue_number}");
        diagnostic = diagnostic.note(markup! {
         "This rule is still being actively worked on, so it may be missing features or have rough edges. Visit "<Hyperlink href={url.as_str()}>{url.as_str()}</Hyperlink>" for more information or to report possible bugs."
        });
    }
    if group_name == "nursery" {
        diagnostic = diagnostic.note(markup! {
            "This rule belongs to the nursery group, which means it is not yet stable and may change in the future. Visit "<Hyperlink href="https://biomejs.dev/linter/#nursery">"https://biomejs.dev/linter/#nursery"</Hyperlink>" for more information."
        });
    }
    AnalyzerDiagnostic::from(diagnostic)
}

fn rule_action_to_analyzer_action<L: Language>(
    rule_name: (&'static str, &'static str),
    configured_applicability: Option<Applicability>,
    action: RuleAction<L>,
) -> AnalyzerAction<L> {
    AnalyzerAction {
        rule_name: Some(rule_name),
        applicability: configured_applicability.unwrap_or(action.applicability()),
        category: action.category,
        mutation: action.mutation,
        message: action.message,
        text_edit: None,
    }
}

fn suppress_action_to_analyzer_action<L: Language>(
    rule_name: (&'static str, &'static str),
    category: ActionCategory,
    action: SuppressAction<L>,
) -> AnalyzerAction<L> {
    AnalyzerAction {
        rule_name: Some(rule_name),
        category,
        applicability: Applicability::Always,
        mutation: action.mutation,
        message: action.message,
        text_edit: None,
    }
}

fn build_actions_metadata(
    rule_name: (&'static str, &'static str),
    rule_category: RuleCategory,
    configured_fix_kind: Option<FixKind>,
    metadata: &RuleMetadata,
) -> Vec<ActionMetadata> {
    let (group_name, _) = rule_name;
    let rule_name = Some(rule_name);
    let has_suppression = matches!(
        rule_category,
        RuleCategory::Lint | RuleCategory::Action | RuleCategory::Syntax
    );

    let mut actions_metadata = Vec::new();

    // Rule fix metadata — only if the rule declares a fix
    let is_disabled = matches!(configured_fix_kind, Some(FixKind::None));
    if !is_disabled && metadata.fix_kind != FixKind::None {
        let applicability = match configured_fix_kind {
            Some(FixKind::Safe) => Applicability::Always,
            Some(FixKind::Unsafe) => Applicability::MaybeIncorrect,
            _ => match metadata.fix_kind {
                FixKind::Safe => Applicability::Always,
                _ => Applicability::MaybeIncorrect,
            },
        };
        let action_category = metadata.action_category(rule_category, group_name);
        actions_metadata.push(ActionMetadata {
            rule_name,
            category: action_category,
            applicability,
        });
    }

    // Suppression metadata
    if has_suppression {
        actions_metadata.push(ActionMetadata {
            rule_name,
            category: ActionCategory::Other(OtherActionCategory::InlineSuppression),
            applicability: Applicability::Always,
        });
        actions_metadata.push(ActionMetadata {
            rule_name,
            category: ActionCategory::Other(OtherActionCategory::ToplevelSuppression),
            applicability: Applicability::Always,
        });
    }

    actions_metadata
}
