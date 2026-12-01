//! The [Workspace] is the main entry point for high-level clients (the Biome
//! CLI and Language Server) into the various language-specific services of the
//! Biome toolchain (parser, formatter, analyzer ...)
//!
//! # Documents
//!
//! A [Workspace] instance operates on a set of open documents managed by one
//! or multiple clients, and provides language services for these documents
//! like diagnostics, code actions or formatting in a language independent way.
//!
//! In this regard the [Workspace] trait shares many similarities with the
//! Language Server Protocol, and in the context of the Language Server the
//! state of the [Workspace] instance is intended to closely mirror the state
//! of the actual in-editor workspace (the set of documents open in the
//! [Workspace] is the set of files currently open in the editor)
//!
//! In the context of the CLI most commands will generally work on batches of
//! files, and as such the set of "open documents" instead corresponds to the
//! list of files the CLI is currently actively processing
//!
//! # State
//!
//! A [Workspace] instance is stateful: this is not reflected on the trait (all
//! methods take an immutable `&self` borrow) because the interface is also
//! required to be thread-safe ([Send] + [Sync]), but the workspace is allowed
//! to internally cache data across calls (this is in fact the main reason for
//! the use of the "open documents" set, those documents can serve as
//! conceptual garbage collection roots to manage the caching and eviction of
//! parse trees, intermediate analysis data or diagnostics)
//!
//! # Implementations
//!
//! Currently the [Workspace] trait is implemented for a single `WorkspaceServer`
//! type. However it is eventually intended to also be implemented for a
//! potential `WorkspaceClient` type and to operate on a remote workspace
//! server through a transport layer. This would allow the CLI and Language
//! Server process to share a the same [Workspace] instance in a common daemon
//! process for instance
//!
//! # Errors
//!
//! Because of the aforementioned client-server abstraction, the [Workspace]
//! is designed to let any operation fail: all methods return a [Result] with a
//! [WorkspaceError] enum wrapping the underlying issue. Some common errors are:
//!
//! - [WorkspaceError::NotFound]: This error is returned when an operation is being
//!   run on a path that doesn't correspond to any open document: either the
//!   document has been closed or the client didn't open it in the first place
//! - [WorkspaceError::SourceFileNotSupported]: This error is returned when an
//!   operation could not be completed because the language associated with the
//!   document does not implement the required capability: for instance trying to
//!   format a file with a language that does not have a formatter

mod client;
pub(crate) mod document;
mod hover;
pub use hover::{HoverFormat, HoverLink};
pub mod search;
mod server;
pub(crate) mod views;

use biome_analyze::{ActionCategory, RuleCategories};
use biome_configuration::{Configuration, analyzer::AnalyzerSelector};
use biome_console::{Markup, MarkupBuf, markup};
use biome_diagnostics::{Applicability, CodeSuggestion, Severity, serde::Diagnostic};
use biome_formatter::rowan::Printed;
use biome_fs::BiomePath;
use biome_languages::DocumentFileSource;
use biome_resolver::FsWithResolverProxy;
use biome_rowan::{TextRange, TextSize};
use biome_text_edit::TextEdit;
use camino::Utf8Path;
use crossbeam::channel::bounded;
use enumflags2::{BitFlags, bitflags};
use rustc_hash::FxHashMap;
use serde::{Deserialize, Serialize};
pub use server::{LocalWorkspace, WorkspaceServer};
use smallvec::SmallVec;
use std::{
    borrow::Cow,
    fmt::{Debug, Display, Formatter},
    panic::RefUnwindSafe,
    str,
    sync::Arc,
    time::Duration,
};
use tokio::sync::watch;
use tracing::debug;

pub use crate::{
    WorkspaceError, file_handlers::Capabilities, projects::ProjectKey, scanner::ScanKind,
    settings::Settings,
};
#[cfg(feature = "schema")]
use schemars::{Schema, SchemaGenerator};

use crate::module_graph::SerializedModuleInfo;
use crate::settings::{EditorFeatures, ModuleGraphResolutionKind, SettingsWithEditor};
pub use client::{TransportRequest, WorkspaceClient, WorkspaceTransport};
#[cfg(feature = "lang_grit")]
pub use search::grit::GritSearchQuery;
pub use search::{NoopQueryProvider, SearchLanguage, SearchQuery};
pub use server::OpenFileReason;
pub use views::ClientId;

/// Notification regarding a workspace's service data.
#[derive(Clone, Copy, Debug)]
pub enum ServiceNotification {
    /// Notifies that some file or folder's index has been updated.
    IndexUpdated,

    /// Workspace watcher has stopped and no more service data updates are
    /// expected.
    WatcherStopped,
}

fn is_false(value: &bool) -> bool {
    !*value
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SupportsFeatureParams {
    pub project_key: ProjectKey,
    pub path: BiomePath,
    pub features: FeatureName,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub inline_config: Option<Box<Configuration>>,

    #[serde(default, skip_serializing_if = "is_false")]
    pub skip_ignore_check: bool,

    /// Features that shouldn't be enabled
    #[serde(default, skip_serializing_if = "FeatureName::is_empty")]
    pub not_requested_features: FeatureName,

    /// Controls whether the ignore checks also cover the directories that contain the file.
    pub ignore_kind: IgnoreKind,
}

#[derive(Debug, serde::Serialize, serde::Deserialize, Default)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SupportsFeatureResult {
    pub reason: Option<SupportKind>,
}

#[derive(Debug, Clone, Eq, PartialEq)]
pub struct FeaturesSupported([SupportKind; NUM_FEATURE_KINDS]);

impl FeaturesSupported {
    /// By default, a file does not support all features.
    const WORKSPACE_FEATURES: [SupportKind; NUM_FEATURE_KINDS] = [
        SupportKind::FileNotSupported,
        SupportKind::FileNotSupported,
        SupportKind::FileNotSupported,
        SupportKind::FileNotSupported,
        SupportKind::FileNotSupported,
        SupportKind::FileNotSupported,
    ];

    #[inline]
    fn insert(&mut self, feature: FeatureKind, support: SupportKind) {
        self.0[feature.index()] = support;
    }

    /// Adds the features that are enabled in `capabilities` to this result.
    #[inline]
    pub fn with_capabilities(mut self, capabilities: &Capabilities) -> Self {
        if capabilities.formatter.format.is_some()
            || capabilities.formatter.format_range.is_some()
            || capabilities.formatter.format_on_type.is_some()
        {
            self.insert(FeatureKind::Format, SupportKind::Supported);
        }
        if capabilities.analyzer.lint.is_some() {
            self.insert(FeatureKind::Lint, SupportKind::Supported);
        }
        if capabilities.analyzer.code_actions.is_some() {
            self.insert(FeatureKind::Assist, SupportKind::Supported);
        }
        if capabilities.search.search.is_some() {
            self.insert(FeatureKind::Search, SupportKind::Supported);
        }

        if capabilities.debug.debug_syntax_tree.is_some()
            || capabilities.debug.debug_formatter_ir.is_some()
            || capabilities.debug.debug_control_flow.is_some()
            || capabilities.debug.debug_type_info.is_some()
            || capabilities.debug.debug_registered_types.is_some()
        {
            self.insert(FeatureKind::Debug, SupportKind::Supported);
        }

        self
    }

    /// Checks if a feature is enabled for the current path.
    ///
    /// The method checks the configuration enables a certain feature for the given path.
    #[inline]
    pub(crate) fn with_settings_and_language(
        mut self,
        settings: &SettingsWithEditor,
        path: &Utf8Path,
        capabilities: &Capabilities,
    ) -> Self {
        // formatter
        let formatter_enabled = capabilities.enabled_for_path.formatter;
        if let Some(formatter_enabled) = formatter_enabled {
            let formatter_enabled = formatter_enabled(path, settings);

            if !formatter_enabled {
                self.insert(FeatureKind::Format, SupportKind::FeatureNotEnabled);
            }
        }

        // linter
        let linter_enabled = capabilities.enabled_for_path.linter;
        if let Some(linter_enabled) = linter_enabled {
            let linter_enabled = linter_enabled(path, settings);
            if !linter_enabled {
                self.insert(FeatureKind::Lint, SupportKind::FeatureNotEnabled);
            }
        }
        // assist
        let assist_enabled = capabilities.enabled_for_path.assist;
        if let Some(assist_enabled) = assist_enabled {
            let assist_enabled = assist_enabled(path, settings);
            if !assist_enabled {
                self.insert(FeatureKind::Assist, SupportKind::FeatureNotEnabled);
            }
        }

        // search
        let search_enabled = capabilities.enabled_for_path.search;
        if let Some(search_enabled) = search_enabled {
            let search_enabled = search_enabled(path, settings);
            if !search_enabled {
                self.insert(FeatureKind::Search, SupportKind::FeatureNotEnabled);
            }
        }

        if settings.as_ref().experimental_full_html_support_enabled() {
            self.insert(FeatureKind::HtmlFullSupport, SupportKind::Supported);
        }

        debug!("The file has the following feature sets: {}", &self);

        self
    }

    #[inline]
    pub fn with_not_requested_features(mut self, feature_name: FeatureName) -> Self {
        for feature in feature_name.iter() {
            self.insert(feature, SupportKind::NotRequested);
        }
        self
    }

    /// The file will be ignored for all features
    #[inline]
    pub fn set_ignored_for_all_features(&mut self) {
        for support_kind in self.0.iter_mut() {
            *support_kind = SupportKind::Ignored;
        }
    }

    /// The file will be protected for all features
    #[inline]
    pub fn set_protected_for_all_features(&mut self) {
        for support_kind in self.0.iter_mut() {
            *support_kind = SupportKind::Protected;
        }
    }

    #[inline]
    pub fn set_ignored(&mut self, feature: FeatureKind) {
        self.insert(feature, SupportKind::Ignored);
    }

    /// Checks whether the file support the given `feature`
    #[inline]
    fn supports(&self, feature: FeatureKind) -> bool {
        let support_kind = self.0[feature.index()];
        matches!(support_kind, SupportKind::Supported)
    }

    #[inline]
    pub fn feature_is_not_enabled(&self, feature: FeatureKind) -> bool {
        let support_kind = self.0[feature.index()];
        matches!(support_kind, SupportKind::FeatureNotEnabled)
    }

    pub fn supports_lint(&self) -> bool {
        self.supports(FeatureKind::Lint)
    }

    pub fn supports_format(&self) -> bool {
        self.supports(FeatureKind::Format)
    }

    pub fn supports_assist(&self) -> bool {
        self.supports(FeatureKind::Assist)
    }

    pub fn supports_search(&self) -> bool {
        self.supports(FeatureKind::Search)
    }

    // TODO: remove once html full support is stable
    pub fn supports_full_html_support(&self) -> bool {
        self.supports(FeatureKind::HtmlFullSupport)
    }

    /// Returns the [`SupportKind`] for the given `feature`, but only if it is
    /// not enabled.
    #[inline(always)]
    pub fn support_kind_for(&self, feature: FeatureKind) -> SupportKind {
        self.0[feature.index()]
    }

    /// Returns the [`SupportKind`] for the given `feature`, but only if it is
    /// not enabled.
    pub fn support_kind_if_not_enabled(&self, feature: FeatureKind) -> Option<SupportKind> {
        let support_kind = self.support_kind_for(feature);
        if support_kind.is_not_enabled() {
            Some(support_kind)
        } else {
            None
        }
    }

    /// Loops through all the features of the current file, and if a feature is [SupportKind::FileNotSupported],
    /// it gets changed to [SupportKind::Ignored]
    pub fn ignore_not_supported(&mut self) {
        for support_kind in self.0.iter_mut() {
            if matches!(support_kind, SupportKind::FileNotSupported) {
                *support_kind = SupportKind::Ignored;
            }
        }
    }

    /// If at least one feature is supported, the file is supported
    pub fn is_supported(&self) -> bool {
        self.0
            .iter()
            .any(|support_kind| support_kind.is_supported())
    }

    /// The file is ignored only if all the features marked it as ignored
    pub fn is_ignored(&self) -> bool {
        self.0
            .iter()
            .filter(|support_kind| !support_kind.is_not_requested())
            .all(|support_kind| support_kind.is_ignored())
    }

    /// The file is protected only if all the features marked it as protected
    pub fn is_protected(&self) -> bool {
        self.0
            .iter()
            .all(|support_kind| support_kind.is_protected())
    }

    /// The file is not supported if all the features are unsupported
    pub fn is_not_supported(&self) -> bool {
        self.0
            .iter()
            .filter(|support_kind| !support_kind.is_not_requested())
            .all(|support_kind| support_kind.is_not_supported())
    }

    /// The file is not enabled if all the features aren't enabled
    pub fn is_not_enabled(&self) -> bool {
        self.0
            .iter()
            .filter(|support_kind| !support_kind.is_not_requested())
            .all(|support_kind| support_kind.is_not_enabled())
    }

    /// The file is not processed if for every enabled feature
    /// the file is either protected, not supported, ignored.
    #[inline]
    pub fn is_not_processed(&self) -> bool {
        self.0.iter().all(|support_kind| {
            matches!(
                support_kind,
                SupportKind::FeatureNotEnabled
                    | SupportKind::FileNotSupported
                    | SupportKind::Ignored
                    | SupportKind::Protected
            )
        })
    }
}

impl Default for FeaturesSupported {
    fn default() -> Self {
        Self(Self::WORKSPACE_FEATURES)
    }
}

impl Display for FeaturesSupported {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        let mut dbg = f.debug_map();
        for (index, support_kind) in self.0.iter().enumerate() {
            let feature = FeatureKind::from_index(index);
            dbg.key(&feature).value(&support_kind);
        }
        dbg.finish()
    }
}

impl serde::Serialize for FeaturesSupported {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::ser::Serializer,
    {
        use serde::ser::SerializeMap;

        let mut map = serializer.serialize_map(Some(NUM_FEATURE_KINDS))?;
        for (index, support_kind) in self.0.iter().enumerate() {
            let feature = FeatureKind::from_index(index);
            map.serialize_entry(&feature, support_kind)?;
        }

        map.end()
    }
}

struct FeaturesSupportedVisitor;

impl<'de> serde::de::Visitor<'de> for FeaturesSupportedVisitor {
    type Value = FeaturesSupported;

    fn expecting(&self, formatter: &mut Formatter) -> std::fmt::Result {
        formatter.write_str("a map of supported features")
    }

    fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
    where
        A: serde::de::MapAccess<'de>,
    {
        let mut features = FeaturesSupported::WORKSPACE_FEATURES;
        while let Some((key, value)) = map.next_entry::<FeatureKind, SupportKind>()? {
            features[key.index()] = value;
        }

        Ok(FeaturesSupported(features))
    }
}

impl<'de> serde::Deserialize<'de> for FeaturesSupported {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::de::Deserializer<'de>,
    {
        deserializer.deserialize_map(FeaturesSupportedVisitor)
    }
}

#[cfg(feature = "schema")]
impl schemars::JsonSchema for FeaturesSupported {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        std::borrow::Cow::Borrowed("FeaturesSupported")
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        // Generate schemas for FeatureKind and SupportKind first
        let _feature_kind_schema = generator.subschema_for::<FeatureKind>();
        let _support_kind_schema = generator.subschema_for::<SupportKind>();

        schemars::json_schema!({
            "type": "object",
            "propertyNames": {
                "$ref": "#/$defs/FeatureKind"
            },
            "additionalProperties": {
                "$ref": "#/$defs/SupportKind"
            }
        })
    }
}

#[derive(Debug, serde::Serialize, serde::Deserialize, Clone, Eq, PartialEq)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct FileFeaturesResult {
    pub features_supported: FeaturesSupported,
}

impl FileFeaturesResult {
    /// Sorted array of files that should not be processed no matter the cases.
    /// These files are handled by other tools.
    const PROTECTED_FILES: &'static [&'static str] = &[
        // Composer
        "composer.lock",
        // NPM
        "npm-shrinkwrap.json",
        "package-lock.json",
        // pnpm
        "pnpm-lock.yaml",
        // Yarn
        "yarn.lock",
    ];

    /// Checks whether this file is protected.
    /// A protected file is handled by a specific tool and should be ignored.
    pub(crate) fn is_protected_file(path: &Utf8Path) -> bool {
        path.file_name()
            .is_some_and(|filename| Self::PROTECTED_FILES.contains(&filename))
    }

    pub fn new(features_supported: FeaturesSupported) -> Self {
        Self { features_supported }
    }
}

impl SupportsFeatureResult {
    /// Whether the feature is intentionally disabled
    pub const fn is_not_enabled(&self) -> bool {
        matches!(self.reason, Some(SupportKind::FeatureNotEnabled))
    }

    /// Whether the feature is supported
    pub const fn is_supported(&self) -> bool {
        self.reason.is_none()
    }

    /// Whether the feature is not supported, regardless of the reason
    pub const fn is_not_supported(&self) -> bool {
        self.reason.is_some()
    }
}

#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize, Eq, PartialEq)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum SupportKind {
    /// The feature is enabled for the file
    Supported,
    /// The file is ignored (configuration)
    Ignored,
    /// The file is protected, meaning that it can't be processed because other tools manage it
    Protected,
    /// The feature is not enabled (configuration or the file doesn't need it)
    FeatureNotEnabled,
    /// The file is not capable of having this feature
    FileNotSupported,
    /// Particular state used when a client (e.g. CLI) doesn't require a particular feature.
    /// It's very much ignore [SupportKind::Ignored], but it's silent
    NotRequested,
}

impl Display for SupportKind {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Supported => write!(f, "Supported"),
            Self::Ignored => write!(f, "Ignored"),
            Self::Protected => write!(f, "Protected"),
            Self::FeatureNotEnabled => write!(f, "FeatureNotEnabled"),
            Self::FileNotSupported => write!(f, "FileNotSupported"),
            Self::NotRequested => write!(f, "NotRequested"),
        }
    }
}

impl SupportKind {
    pub const fn is_supported(&self) -> bool {
        matches!(self, Self::Supported)
    }
    pub const fn is_not_enabled(&self) -> bool {
        matches!(self, Self::FeatureNotEnabled)
    }
    pub const fn is_not_supported(&self) -> bool {
        matches!(self, Self::FileNotSupported)
    }
    pub const fn is_ignored(&self) -> bool {
        matches!(self, Self::Ignored)
    }
    pub const fn is_protected(&self) -> bool {
        matches!(self, Self::Protected)
    }
    pub const fn is_not_requested(&self) -> bool {
        matches!(self, Self::NotRequested)
    }
}

#[repr(u8)]
#[bitflags]
#[derive(Debug, Copy, Clone, Hash, serde::Serialize, serde::Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[expect(clippy::use_self)] // false positive
pub enum FeatureKind {
    Format,
    Lint,
    Search,
    Assist,
    Debug,
    // TODO: remove once full HTML support is stable
    HtmlFullSupport,
}

pub const NUM_FEATURE_KINDS: usize = 6;

impl Display for FeatureKind {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Format => write!(f, "Format"),
            Self::Lint => write!(f, "Lint"),
            Self::Search => write!(f, "Search"),
            Self::Assist => write!(f, "Assist"),
            Self::Debug => write!(f, "Debug"),
            Self::HtmlFullSupport => write!(f, "HtmlFullSupport"),
        }
    }
}

impl FeatureKind {
    /// Returns the feature kind from its index.
    ///
    /// ## Panics
    ///
    /// Panics if the index is higher than or equal to [`NUM_FEATURE_KINDS`].
    fn from_index(index: usize) -> Self {
        match index {
            0 => Self::Format,
            1 => Self::Lint,
            2 => Self::Search,
            3 => Self::Assist,
            4 => Self::Debug,
            5 => Self::HtmlFullSupport,
            _ => unreachable!("invalid index for FeatureKind"),
        }
    }

    /// Returns the index for the feature kind.
    #[inline]
    fn index(self) -> usize {
        match self {
            Self::Format => 0,
            Self::Lint => 1,
            Self::Search => 2,
            Self::Assist => 3,
            Self::Debug => 4,
            Self::HtmlFullSupport => 5,
        }
    }
}

#[derive(Copy, Clone, Hash, serde::Serialize, serde::Deserialize, Eq, PartialEq)]
#[serde(
    from = "smallvec::SmallVec<[FeatureKind; 6]>",
    into = "smallvec::SmallVec<[FeatureKind; 6]>",
    rename_all = "camelCase"
)]
pub struct FeatureName(BitFlags<FeatureKind>);

impl Default for FeatureName {
    fn default() -> Self {
        Self::empty()
    }
}

impl Display for FeatureName {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        Debug::fmt(self, f)
    }
}

impl Debug for FeatureName {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        let mut list = f.debug_list();
        for kind in self.iter() {
            match kind {
                FeatureKind::Format => list.entry(&"Format"),
                FeatureKind::Lint => list.entry(&"Lint"),
                FeatureKind::Search => list.entry(&"Search"),
                FeatureKind::Assist => list.entry(&"Assist"),
                FeatureKind::Debug => list.entry(&"Debug"),
                FeatureKind::HtmlFullSupport => list.entry(&"HtmlFullSupport"),
            };
        }
        list.finish()
    }
}

impl FeatureName {
    pub fn iter(&self) -> enumflags2::Iter<FeatureKind> {
        self.0.iter()
    }
    pub fn empty() -> Self {
        Self(BitFlags::empty())
    }

    pub fn all() -> Self {
        Self(BitFlags::all())
    }

    pub fn insert(&mut self, kind: FeatureKind) {
        self.0.insert(kind);
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl From<SmallVec<[FeatureKind; 6]>> for FeatureName {
    fn from(value: SmallVec<[FeatureKind; 6]>) -> Self {
        value.into_iter().fold(Self::empty(), |mut acc, kind| {
            acc.insert(kind);
            acc
        })
    }
}

impl From<FeatureName> for SmallVec<[FeatureKind; 6]> {
    fn from(value: FeatureName) -> Self {
        value.iter().collect()
    }
}

#[cfg(feature = "schema")]
impl schemars::JsonSchema for FeatureName {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        std::borrow::Cow::Borrowed("FeatureName")
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        <Vec<FeatureKind>>::json_schema(generator)
    }
}

#[derive(Debug)]
pub struct FeaturesBuilder(BitFlags<FeatureKind>);

impl Default for FeaturesBuilder {
    fn default() -> Self {
        Self::new()
    }
}

impl FeaturesBuilder {
    pub fn new() -> Self {
        Self(BitFlags::empty())
    }

    pub fn with_formatter(mut self) -> Self {
        self.0.insert(FeatureKind::Format);
        self
    }

    pub fn without_formatter(mut self) -> Self {
        self.0.remove(FeatureKind::Format);
        self
    }

    pub fn with_linter(mut self) -> Self {
        self.0.insert(FeatureKind::Lint);
        self
    }

    pub fn with_search(mut self) -> Self {
        self.0.insert(FeatureKind::Search);
        self
    }

    pub fn with_assist(mut self) -> Self {
        self.0.insert(FeatureKind::Assist);
        self
    }

    pub fn with_all(mut self) -> Self {
        self.0.insert(FeatureKind::Format);
        self.0.insert(FeatureKind::Lint);
        self.0.insert(FeatureKind::Search);
        self.0.insert(FeatureKind::Assist);
        self
    }

    pub fn without_search(mut self) -> Self {
        self.0.remove(FeatureKind::Search);
        self
    }

    pub fn build(self) -> FeatureName {
        FeatureName(self.0)
    }
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct UpdateSettingsParams {
    pub project_key: ProjectKey,
    pub configuration: Configuration,
    pub workspace_directory: Option<BiomePath>,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub extended_configurations: Vec<(BiomePath, Configuration)>,
    #[serde(default)]
    pub module_graph_resolution_kind: ModuleGraphResolutionKind,
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct UpdateSettingsResult {
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ProjectFeaturesParams {
    pub manifest_path: BiomePath,
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ProjectFeaturesResult {}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct OpenFileParams {
    pub project_key: ProjectKey,
    pub path: BiomePath,
    pub content: FileContent,
    pub document_file_source: Option<DocumentFileSource>,

    /// Set to `true` to persist the node cache used during parsing, in order to
    /// speed up subsequent reparsing if the document has been edited.
    ///
    /// This should only be enabled if reparsing is to be expected, such as when
    /// the file is opened through the LSP Proxy.
    #[serde(default)]
    pub persist_node_cache: bool,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub inline_config: Option<Box<Configuration>>,

    /// Used to enable further document services e.g. semantic model
    #[serde(skip_serializing_if = "Option::is_none")]
    pub editor_features: Option<EditorFeatures>,
}
#[derive(Debug, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct OpenFileResult {
    diagnostics: Vec<Diagnostic>,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", tag = "type")]
pub enum FileContent {
    /// The client has loaded the content and submits it to the server.
    FromClient { content: String, version: i32 },

    /// The server will be responsible for loading the content from the file system.
    FromServer,
}

impl Display for FileContent {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::FromClient { .. } => f.write_str("FromClient"),
            Self::FromServer => f.write_str("FromServer"),
        }
    }
}

impl FileContent {
    pub fn from_client(content: impl Into<String>) -> Self {
        Self::FromClient {
            content: content.into(),
            version: 0,
        }
    }
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct GetSyntaxTreeParams {
    pub project_key: ProjectKey,
    pub path: BiomePath,
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct GetSyntaxTreeResult {
    pub cst: String,
    pub ast: String,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct GetControlFlowGraphParams {
    pub project_key: ProjectKey,
    pub path: BiomePath,
    pub cursor: TextSize,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct GetTypeInfoParams {
    pub project_key: ProjectKey,
    pub path: BiomePath,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct GetRegisteredTypesParams {
    pub project_key: ProjectKey,
    pub path: BiomePath,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct GetSemanticModelParams {
    pub project_key: ProjectKey,
    pub path: BiomePath,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct GetModuleGraphParams {}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct GetFormatterIRParams {
    pub project_key: ProjectKey,
    pub path: BiomePath,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct GetFileContentParams {
    pub project_key: ProjectKey,
    pub path: BiomePath,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CheckFileSizeParams {
    pub project_key: ProjectKey,
    pub path: BiomePath,
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CheckFileSizeResult {
    pub file_size: usize,
    pub limit: usize,
}

impl CheckFileSizeResult {
    pub fn is_too_large(&self) -> bool {
        self.file_size >= self.limit
    }
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ChangeFileParams {
    pub project_key: ProjectKey,
    pub path: BiomePath,
    pub content: String,
    pub version: i32,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub inline_config: Option<Box<Configuration>>,

    /// Used to enable further document services e.g. semantic model
    #[serde(skip_serializing_if = "Option::is_none")]
    pub editor_features: Option<EditorFeatures>,
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ChangeFileResult {
    /// Problems found while updating dependency and module data.
    /// This does not include lint or parse results for the changed file.
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CloseFileParams {
    pub project_key: ProjectKey,
    pub path: BiomePath,
}
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct UpdateModuleGraphParams {
    pub project_key: ProjectKey,
    pub path: BiomePath,
    /// The kind of update to apply to the module graph
    pub update_kind: UpdateKind,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum UpdateKind {
    AddOrUpdate,
    Remove,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PullDiagnosticsParams {
    pub project_key: ProjectKey,
    pub path: BiomePath,
    pub categories: RuleCategories,
    #[serde(default)]
    pub only: Vec<AnalyzerSelector>,
    #[serde(default)]
    pub skip: Vec<AnalyzerSelector>,
    /// Rules to apply on top of the configuration
    #[serde(default)]
    pub enabled_rules: Vec<AnalyzerSelector>,
    /// When `true`, diagnostics include code suggestions for rule fixes.
    #[serde(default)]
    pub include_code_fix: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inline_config: Option<Box<Configuration>>,

    /// Max limit of diagnostics types to pull. This limit is meant to cap the number of [Diagnostic] to pull.
    /// However, the workspace still processes ALL diagnostics coming from the analyzer to compute their severity.
    /// If no value is provided, the workspace will pull all diagnostics.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_diagnostics: Option<u32>,

    /// Minimum severity for a diagnostic to be included. Diagnostics with a
    /// severity below this threshold are ignored entirely (not counted, not
    /// serialized). Defaults to [`Severity::Hint`] (include everything).
    #[serde(default = "default_diagnostic_level")]
    pub diagnostic_level: Severity,

    /// When true, promote assist diagnostics (`assist/*`) to error severity
    /// before applying the diagnostic_level filter.
    #[serde(default)]
    pub enforce_assist: bool,
}

fn default_diagnostic_level() -> Severity {
    Severity::Hint
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PullDiagnosticsResult {
    pub diagnostics: Vec<Diagnostic>,
    pub errors: usize,
    pub warnings: usize,
    pub infos: usize,
    /// Number of parse errors (subset of `errors`). Used by `--skip-parse-errors`
    /// to distinguish parse errors from analyzer errors.
    pub parse_errors: usize,
    pub skipped_diagnostics: u64,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ProcessFileParams {
    pub project_key: ProjectKey,
    pub path: BiomePath,
    pub content: FileContent,
    pub categories: RuleCategories,
    #[serde(default)]
    pub only: Vec<AnalyzerSelector>,
    #[serde(default)]
    pub skip: Vec<AnalyzerSelector>,
    #[serde(default)]
    pub enabled_rules: Vec<AnalyzerSelector>,
    pub fix_file_mode: Option<FixFileMode>,
    pub suppression_reason: Option<String>,
    pub format: bool,
    pub write: bool,
    pub include_code_fix: bool,
    pub max_diagnostics: Option<u32>,
    pub diagnostic_level: Severity,
    pub enforce_assist: bool,
    pub skip_parse_errors: bool,
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ProcessFileResult {
    pub output: Option<String>,
    pub diagnostics: Vec<Diagnostic>,
    pub format_with_errors_disabled: bool,
    pub applied_fixes: usize,
    pub errors: usize,
    pub warnings: usize,
    pub infos: usize,
    pub parse_errors: usize,
    pub skipped_diagnostics: u64,
    pub skipped_suggested_fixes: u32,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PullActionsParams {
    pub project_key: ProjectKey,
    pub path: BiomePath,
    pub range: Option<TextRange>,
    pub suppression_reason: Option<String>,
    #[serde(default)]
    pub only: Vec<AnalyzerSelector>,
    #[serde(default)]
    pub skip: Vec<AnalyzerSelector>,
    #[serde(default)]
    pub enabled_rules: Vec<AnalyzerSelector>,
    #[serde(default)]
    pub categories: RuleCategories,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inline_config: Option<Box<Configuration>>,
    /// When `false`, returned actions have `suggestion: None` (no `BatchMutation`
    /// computed). Used by `codeAction/resolve` to defer edit computation.
    #[serde(default = "default_true")]
    pub compute_actions: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PullDiagnosticsAndActionsParams {
    pub project_key: ProjectKey,
    pub path: BiomePath,
    #[serde(default)]
    pub only: Vec<AnalyzerSelector>,
    #[serde(default)]
    pub skip: Vec<AnalyzerSelector>,
    #[serde(default)]
    pub enabled_rules: Vec<AnalyzerSelector>,
    #[serde(default)]
    pub categories: RuleCategories,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inline_config: Option<Box<Configuration>>,
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PullDiagnosticsAndActionsResult {
    pub diagnostics: Vec<(Diagnostic, Vec<CodeAction>)>,
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PullActionsResult {
    pub actions: Vec<CodeAction>,
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CodeAction {
    pub category: ActionCategory,
    pub rule_name: Option<(Cow<'static, str>, Cow<'static, str>)>,
    /// The computed code suggestion with text edit. `None` when the action was
    /// returned without computing edits (deferred for `codeAction/resolve`).
    pub suggestion: Option<CodeSuggestion>,
    pub applicability: Option<Applicability>,
    pub offset: Option<TextSize>,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct FormatFileParams {
    pub project_key: ProjectKey,
    pub path: BiomePath,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inline_config: Option<Box<Configuration>>,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct FormatRangeParams {
    pub project_key: ProjectKey,
    pub path: BiomePath,
    pub range: TextRange,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inline_config: Option<Box<Configuration>>,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct FormatOnTypeParams {
    pub project_key: ProjectKey,
    pub path: BiomePath,
    pub offset: TextSize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inline_config: Option<Box<Configuration>>,
}

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize, PartialEq)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
/// Which fixes should be applied during the analyzing phase
pub enum FixFileMode {
    /// Applies [safe](biome_diagnostics::Applicability::Always) fixes
    SafeFixes,
    /// Applies [safe](biome_diagnostics::Applicability::Always) and [unsafe](biome_diagnostics::Applicability::MaybeIncorrect) fixes
    SafeAndUnsafeFixes,
    /// Applies suppression comments to existing diagnostics when using `--suppress`
    ApplySuppressions,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct FixFileParams {
    pub project_key: ProjectKey,
    pub path: BiomePath,
    pub fix_file_mode: FixFileMode,
    pub should_format: bool,
    #[serde(default)]
    pub only: Vec<AnalyzerSelector>,
    #[serde(default)]
    pub skip: Vec<AnalyzerSelector>,
    /// Rules to apply to the file
    #[serde(default)]
    pub enabled_rules: Vec<AnalyzerSelector>,
    pub rule_categories: RuleCategories,
    #[serde(default)]
    pub suppression_reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inline_config: Option<Box<Configuration>>,
}

#[derive(Debug, Default, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct FixFileResult {
    /// New source code for the file with all fixes applied
    pub code: String,
    /// List of all the code actions applied to the file
    pub actions: Vec<FixAction>,

    /// Number of errors
    pub errors: usize,

    /// number of skipped suggested fixes
    pub skipped_suggested_fixes: u32,
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct FixAction {
    /// Name of the rule group and rule that emitted this code action
    pub rule_name: Option<(Cow<'static, str>, Cow<'static, str>)>,
    /// Source range at which this action was applied
    pub range: TextRange,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct RenameParams {
    pub project_key: ProjectKey,
    pub path: BiomePath,
    pub symbol_at: TextSize,
    pub new_name: String,
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct RenameResult {
    /// Range of source code modified by this rename operation
    pub range: TextRange,
    /// List of text edit operations to apply on the source code
    pub indels: TextEdit,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct GoToDefinitionParams {
    pub project_key: ProjectKey,
    pub path: BiomePath,
    pub cursor_range: TextRange,
    pub enabled: bool,
}

#[derive(Debug, Default, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct GoToDefinitionResult {
    pub matches: Vec<(BiomePath, TextRange)>,
}

impl GoToDefinitionResult {
    // Used only by language-gated logic.
    #[expect(
        clippy::allow_attributes,
        reason = "`dead_code` is feature-dependent here; `expect(dead_code)` is unfulfilled when language features use this method."
    )]
    #[allow(
        dead_code,
        reason = "This method is used only by language-gated logic."
    )]
    pub(crate) fn store(&mut self, path: BiomePath, range: TextRange) {
        if !self.matches.iter().any(|(p, r)| *p == path && *r == range) {
            self.matches.push((path, range));
        }
    }
}

/// Asks where the type written for the name at a cursor position is declared,
/// in an open document.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct TypeDefinitionParams {
    pub project_key: ProjectKey,
    pub path: BiomePath,
    /// The cursor position, as a byte offset in the current content of the
    /// document.
    pub offset: TextSize,
}

/// Asks to read a file of an installed dependency.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct InspectDependencyParams {
    pub project_key: ProjectKey,
    /// The path of the file, such as a file in a `node_modules` folder.
    pub path: BiomePath,
}

/// The definition kind of definition
#[derive(Debug, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum DefinitionReference {
    /// A component defined in an HTML
    HtmlComponent {
        local_name: String,
        /// The path where the component is imported from. In `import { MyComponent } from "./my-component.html"`
        /// the source will be `./my-component.html`
        source: String,
    },
    /// The binding is in the same file at this range.
    Local { range: TextRange },
    LocalEmbedded {
        /// Where the binding is embedded in the source code, relative to its embedded root.
        range: TextRange,
        /// In which language embedding kind the binding needs to be resolved
        to_language: LocalEmbeddedLanguage,
    },
    /// Imported symbol — needs module graph resolution.
    Import {
        local_name: String,
        specifier: String,
        /// What the import binds `local_name` to.
        imported: ImportedSymbol,
    },
    /// A module path, such as `./ui` in `import { paint } from './ui'`, which
    /// denotes the file it resolves to.
    ModulePath { specifier: String },
    /// A CSS class name from a JSX className/class attribute or a CSS-in-JS snippet (not yet supported)
    CssClass { class_name: String },
}

/// What an import binds its local name to.
#[derive(Debug, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum ImportedSymbol {
    /// The export with this name, such as `paint` in both
    /// `import { paint } from './ui'` and `import { paint as draw } from './ui'`.
    Named(String),
    /// The default export, as in `import paint from './ui'`.
    Default,
    /// The whole module, as in `import * as ui from './ui'` or
    /// `const ui = await import('./ui')`.
    Namespace,
}

impl ImportedSymbol {
    /// Returns the name of the export that the import binds, such as
    /// `default` for a default import, or `None` for the whole module.
    #[cfg(all(feature = "module_graph", feature = "lang_js"))]
    pub(crate) fn export_name(&self) -> Option<&str> {
        match self {
            Self::Named(name) => Some(name),
            Self::Default => Some("default"),
            Self::Namespace => None,
        }
    }
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum LocalEmbeddedLanguage {
    /// Look in a JS snippet
    Js,
}

/// Asks which names can be written at a cursor position in an open document.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CompletionsParams {
    pub project_key: ProjectKey,
    pub path: BiomePath,
    /// The version of the editor document used to compute `offset`.
    pub version: i32,
    /// The cursor position, as a byte offset in the current content of the
    /// document.
    pub offset: TextSize,
}

/// The names that fit at a cursor position, and the source text that
/// accepting one of them replaces.
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CompletionsResult {
    /// The byte range that an accepted candidate replaces. It covers the
    /// whole name around the cursor, even when the cursor is in the middle of
    /// it, and is empty at the cursor when no name is being written there.
    pub range: TextRange,
    /// Each candidate appears once. Their order has no meaning, because
    /// editors filter and rank them.
    pub candidates: Vec<CompletionCandidate>,
}

/// A name that can be written at the cursor position.
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CompletionCandidate {
    /// The text that accepting the candidate inserts.
    pub name: String,
}

/// Asks how the declaration of the name at a cursor position is written in an
/// open document.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct HoverParams {
    pub project_key: ProjectKey,
    pub path: BiomePath,
    /// The cursor position, as a byte offset in the current content of the
    /// document.
    pub offset: TextSize,
}

/// The written declaration of the name at a cursor position.
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct HoverResult {
    /// The byte range of the whole name at the cursor.
    pub range: TextRange,
    /// The declaration, without its documentation comment, body or initial
    /// value.
    pub declaration: HoverDeclaration,
    /// The documentation of the declaration as Markdown, such as the JSDoc
    /// comment before a function, or absent when the declaration has none.
    /// For a parameter, the description that the documentation of its
    /// function gives it.
    pub documentation: Option<String>,
    /// The type written for the name and its declaration, such as `Palette`
    /// in `const colors: Palette` and `type Palette`. Absent when
    /// type-definition from the same position finds no single declaration,
    /// when the type is imported from a file that the project scan hasn't
    /// indexed or that doesn't export it, and when the declaration is
    /// described from another document.
    pub type_definition: Option<HoverTypeDefinition>,
    /// The document and the byte range of the name of the declaration, when
    /// the declaration is in another document than the hovered name, as for
    /// `Palette` in `import { Palette } from './theme'`. The declaration is
    /// described as it's written there. Absent for a declaration in the same
    /// document.
    pub declared_in: Option<(BiomePath, TextRange)>,
}

/// The type written for a hovered name, and where that type is declared.
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct HoverTypeDefinition {
    /// The byte range of the type name as written in the document, such as
    /// `Palette` in `const colors: Palette | null`.
    pub name: TextRange,
    /// The document and byte range of the declaration of the type: the
    /// destination of type-definition from the hovered name. Its name can
    /// differ from the written one, as with `export { Theme as Palette }`.
    pub destination: (BiomePath, TextRange),
}

/// A declaration split into parts that every language can fill, so that a
/// client lays out declarations of every language the same way. Each part is
/// written as in the source.
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct HoverDeclaration {
    /// The words before the name, such as `const`, `async` and `function*`,
    /// or `(parameter)`.
    pub keywords: Vec<String>,
    /// The name, with the markers written next to it, such as `size?` or
    /// `...rest`.
    pub name: String,
    pub type_parameters: Vec<String>,
    /// The parameters of a declaration that can be called, or absent for one
    /// that can't. A declaration called without parameters has an empty list.
    pub parameters: Option<Vec<String>>,
    /// The type of the declaration, or the return type of one that can be
    /// called.
    pub type_annotation: Option<String>,
    /// What the declaration is equal to, printed after `=`, such as `Theme`
    /// in `type Palette = Theme`.
    pub value: Option<String>,
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ScanProjectResult {
    /// Diagnostics reported while scanning the project.
    pub diagnostics: Vec<Diagnostic>,

    /// Duration of the scan.
    pub duration: Duration,

    /// A list of child configuration files found inside the project
    pub configuration_files: Vec<BiomePath>,
}

#[derive(Debug, Eq, PartialEq, Clone, Default, Deserialize, Serialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ServerInfo {
    /// The name of the server as defined by the server.
    pub name: String,

    /// The server's version as defined by the server.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
}

#[derive(Copy, Clone, Debug, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct RageParams {}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct RageResult {
    pub entries: Vec<RageEntry>,
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum RageEntry {
    Section(String),
    Pair { name: String, value: MarkupBuf },
    Markup(MarkupBuf),
}

impl RageEntry {
    pub fn section(name: &str) -> Self {
        Self::Section(name.to_string())
    }

    pub fn markup(markup: Markup) -> Self {
        Self::Markup(markup.to_owned())
    }

    pub fn pair(name: &str, value: &str) -> Self {
        Self::pair_markup(name, markup!({ value }))
    }

    pub fn pair_markup(name: &str, value: Markup) -> Self {
        Self::Pair {
            name: name.to_string(),
            value: value.to_owned(),
        }
    }
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ParsePatternParams {
    pub pattern: String,
    pub default_language: SearchLanguage,
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ParsePatternResult {
    pub pattern_id: PatternId,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SearchPatternParams {
    pub project_key: ProjectKey,
    pub path: BiomePath,
    pub pattern: PatternId,
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SearchResults {
    pub path: BiomePath,
    pub matches: Vec<TextRange>,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct DropPatternParams {
    pub pattern: PatternId,
}

#[derive(Clone, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PatternId(String);

impl Display for PatternId {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl From<PatternId> for String {
    fn from(value: PatternId) -> Self {
        value.0
    }
}

impl From<String> for PatternId {
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl From<&str> for PatternId {
    fn from(value: &str) -> Self {
        Self(value.to_owned())
    }
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PathIsIgnoredParams {
    pub project_key: ProjectKey,
    /// The path to inspect
    pub path: BiomePath,
    /// Whether the path is a directory. Used to skip stat calls when the caller
    /// already knows the file type from the filesystem traversal.
    #[serde(default)]
    pub is_dir: bool,
    /// Whether the path is ignored for specific features e.g. `formatter.includes`.
    /// When this field is empty, Biome checks only `files.includes`.
    pub features: FeatureName,
    /// Controls whether the ignore checks also cover the directories that contain the path.
    pub ignore_kind: IgnoreKind,
}

/// Selects which paths an ignore check matches against the `files.includes` patterns and the
/// version control ignore files.
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum IgnoreKind {
    /// Checks only the path itself.
    ///
    /// Use this only when every directory that contains the path was already checked and wasn't
    /// ignored, for example while walking a directory tree from the top. Otherwise, a file inside
    /// an ignored directory is reported as not ignored.
    ///
    /// The folder that contains a nested configuration file is the exception: its parent
    /// directories are also checked against the `files.includes` of that configuration, because
    /// they were checked against different settings.
    Path,

    /// Checks the path itself and each directory that contains it, up to the root of the
    /// project.
    Ancestors,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct OpenProjectParams {
    /// The path to open
    pub path: BiomePath,

    /// Whether the folder should be opened as a project, even if no
    /// `biome.json` can be found.
    pub open_uninitialized: bool,
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct OpenProjectResult {
    /// A unique identifier for this project
    pub project_key: ProjectKey,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ScanProjectParams {
    pub project_key: ProjectKey,

    /// Whether the scan should watch every folder it traverses.
    ///
    /// Referenced-files scans watch only folders containing indexed
    /// dependencies.
    pub watch: bool,

    /// Forces scanning of the folder, even if it is already being watched.
    pub force: bool,

    pub scan_kind: ScanKind,

    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub verbose: bool,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CloseProjectParams {
    pub project_key: ProjectKey,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct FileExistsParams {
    pub file_path: BiomePath,
}

impl From<BiomePath> for FileExistsParams {
    fn from(path: BiomePath) -> Self {
        Self { file_path: path }
    }
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct GetModuleGraphResult {
    pub data: FxHashMap<String, SerializedModuleInfo>,
}

// NOTE: when you add new functions to this trait, you must update:
// - the macro `delegate_workspace_methods` to include the new function if necessary
// - the macro `retrying_workspace_methods` to include the new function if necessary
pub trait Workspace: Send + Sync + RefUnwindSafe {
    // #region PROJECT-LEVEL METHODS

    /// Opens a project within the workspace.
    ///
    /// The path given as part of the `params` is used to determine the root of
    /// the Biome project, but it may not have to be the root itself. The first
    /// ancestor directory of the path (including the path itself) that contains
    /// a **top-level** `biome.json` is determined to be the project root and
    /// will be used for opening the project.
    ///
    /// If no `biome.json` file can be found in any of the ancestors, and
    /// `open_uninitialized` is `true` the directory will be opened as a Biome
    /// project will default settings.
    ///
    /// Note: Opening a project does not mean the project is ready for use. You
    /// probably want to follow it up with a call to `scan_project()` or
    /// explicitly load settings into the project using `update_settings()`.
    ///
    /// Returns the key of the opened project and the [ScanKind] of this project.
    ///
    /// The key can be used with follow-up methods to perform actions related to the project,
    /// such as opening files or querying them.
    ///
    /// The `scan_kind` can be used to tell the scanner how it should scan the project.
    fn open_project(&self, params: OpenProjectParams) -> Result<OpenProjectResult, WorkspaceError>;

    /// Scans the given project, and initializes all settings and service data.
    ///
    /// The first time you call this method, it may take a long time since it
    /// will traverse the entire project folder recursively, parse all included
    /// files (and possibly their dependencies), and perform processing for
    /// extracting the service data.
    ///
    /// Follow-up calls may be much faster as they can reuse cached data.
    ///
    /// If [`ScanProjectParams::watch`] is `true`, this method also
    /// registers file watchers to make sure the cache remains up-to-date.
    fn scan_project(&self, params: ScanProjectParams) -> Result<ScanProjectResult, WorkspaceError>;

    /// Updates the global settings for the given project.
    ///
    /// TODO: This method should not be used in combination with
    /// `scan_project()`. When scanning is enabled, the server should
    /// manage project settings on its own.
    fn update_settings(
        &self,
        params: UpdateSettingsParams,
    ) -> Result<UpdateSettingsResult, WorkspaceError>;

    /// Closes the project with the given key.
    ///
    /// Releases the calling client's use of the project. The project is unloaded only after every
    /// client releases it. Filesystem-backed documents that belong only to the unloaded project are
    /// closed. Virtual documents remain open until their clients close them, and later operations
    /// must use another open project as their processing context.
    ///
    /// Projects should normally **not** be closed, so that follow-up
    /// invocations to Biome can reuse the loaded settings and open files. Only
    /// when the user explicitly asks for a project to be closed, will we do so
    /// in order to allow the user to reclaim memory. (Although in reality
    /// they'll probably just kill the daemon anyway.)
    ///
    /// If a file watcher was registered as a result of a call to
    /// `scan_project()`, it will also be unregistered.
    fn close_project(&self, params: CloseProjectParams) -> Result<(), WorkspaceError>;

    // #endregion

    // #region FILE-LEVEL METHODS

    /// Opens a new file in the workspace.
    ///
    /// Content sent by the client belongs to that client: changes on disk and
    /// requests from other clients don't replace it until the client closes
    /// the file. When several clients have the file open, the services they
    /// share, such as the module graph, use the content of the client that
    /// opened it first.
    ///
    /// If a filesystem path is under a folder that belongs to an opened project
    /// other than the current one, the current project is changed accordingly.
    /// Virtual documents use the project's root settings and do not participate
    /// in filesystem ignore or override matching.
    fn open_file(&self, params: OpenFileParams) -> Result<OpenFileResult, WorkspaceError>;

    /// Checks if `file_path` exists in the workspace for this client: the
    /// client opened it, or Biome read it from the file system, for example
    /// while scanning the project. A file that only other clients opened
    /// doesn't exist for this client.
    ///
    /// This method is useful to avoid unexpected errors before using the file method and avoid errors.
    ///
    /// ### Error
    ///
    /// It throws an error only if there's an issue with the client transport.
    fn file_exists(&self, params: FileExistsParams) -> Result<bool, WorkspaceError>;

    /// Checks whether a certain feature is supported for the given file path.
    ///
    /// There are different conditions:
    /// - Biome doesn't recognize a file, so it can't provide the feature;
    /// - the feature is disabled inside the configuration;
    /// - the file is ignored
    fn file_features(
        &self,
        params: SupportsFeatureParams,
    ) -> Result<FileFeaturesResult, WorkspaceError>;

    /// Checks if the given path is ignored by the project for a specific
    /// feature.
    ///
    /// If the file path matches, `true` is returned, and it should be
    /// considered ignored.
    fn is_path_ignored(&self, params: PathIsIgnoredParams) -> Result<bool, WorkspaceError>;

    /// Returns the content of a file as this client sees it: the content that
    /// the client sent, if it opened the file, otherwise the content on disk.
    ///
    /// Fails when the workspace doesn't hold the file.
    fn get_file_content(&self, params: GetFileContentParams) -> Result<String, WorkspaceError>;

    /// Returns the size of a given file, as well as the allowed maximum file
    /// size for that file.
    fn check_file_size(
        &self,
        params: CheckFileSizeParams,
    ) -> Result<CheckFileSizeResult, WorkspaceError>;

    /// Changes the content of a file.
    ///
    /// When the client opened the file, the change applies to the content of
    /// the client. Otherwise, the change records the content on disk, for
    /// example after the client wrote the file.
    fn change_file(&self, params: ChangeFileParams) -> Result<ChangeFileResult, WorkspaceError>;

    /// Processes a file by applying linting, formatting, and assist without changing the open workspace document.
    /// This is a stateless operation, which means that the new document, after the fixes/fomatting, isn't saved in the workspace.
    fn process_file(&self, params: ProcessFileParams) -> Result<ProcessFileResult, WorkspaceError>;

    /// Retrieves the list of diagnostics associated with a file.
    fn pull_diagnostics(
        &self,
        params: PullDiagnosticsParams,
    ) -> Result<PullDiagnosticsResult, WorkspaceError>;

    /// Retrieves the list of code actions available for a given cursor
    /// position within a file.
    fn pull_actions(&self, params: PullActionsParams) -> Result<PullActionsResult, WorkspaceError>;

    /// Pulls diagnostics with their relative code actions
    fn pull_diagnostics_and_actions(
        &self,
        params: PullDiagnosticsAndActionsParams,
    ) -> Result<PullDiagnosticsAndActionsResult, WorkspaceError>;

    /// Runs the given file through the formatter using the provided options
    /// and returns the resulting source code.
    fn format_file(&self, params: FormatFileParams) -> Result<Printed, WorkspaceError>;

    /// Runs a range of an open document through the formatter.
    fn format_range(&self, params: FormatRangeParams) -> Result<Printed, WorkspaceError>;

    /// Runs a "block" ending at the specified character of an open document
    /// through the formatter.
    fn format_on_type(&self, params: FormatOnTypeParams) -> Result<Printed, WorkspaceError>;

    /// Returns the content of the file with all safe code actions applied.
    fn fix_file(&self, params: FixFileParams) -> Result<FixFileResult, WorkspaceError>;

    /// Returns the content of the file after renaming a symbol.
    fn rename(&self, params: RenameParams) -> Result<RenameResult, WorkspaceError>;

    /// Navigates to the definition of the symbol at the given cursor position.
    ///
    /// Returns `None` if the symbol cannot be resolved (e.g., external
    /// dependency, cursor not on an identifier, or no definition found).
    fn go_to_definition(
        &self,
        params: GoToDefinitionParams,
    ) -> Result<Option<GoToDefinitionResult>, WorkspaceError>;

    /// Lists the names that can be written at the cursor position of an open
    /// document, using its current content even when that content is
    /// incomplete.
    ///
    /// Returns no result if the requested version doesn't match the open
    /// document, if the language doesn't support completion, or if the cursor
    /// is in a position this operation doesn't complete, such as a comment,
    /// a string, or the name of a new declaration. This operation doesn't
    /// depend on whether linting, formatting, or assists are enabled.
    ///
    /// Fails when the project isn't open, when this client hasn't opened the
    /// document, or when the document is too large to be parsed.
    fn completions(
        &self,
        params: CompletionsParams,
    ) -> Result<Option<CompletionsResult>, WorkspaceError>;

    /// Describes how the declaration of the name at the cursor position of an
    /// open document is written, using its current content even when that
    /// content is incomplete.
    ///
    /// Returns no result when the cursor isn't on a name, when the name has no
    /// declaration in the document, or when the language of the document
    /// doesn't describe that kind of declaration. This operation doesn't
    /// depend on whether linting, formatting, or assists are enabled.
    ///
    /// Fails when the project isn't open, when this client hasn't opened the
    /// document, or when the document is too large to be parsed.
    fn hover(&self, params: HoverParams) -> Result<Option<HoverResult>, WorkspaceError>;

    /// Finds the declaration of the type written for the name at the cursor
    /// position of an open document, using its current content even when that
    /// content is incomplete.
    ///
    /// For a variable or a parameter, the destination is the declaration of
    /// the type in its annotation. For the name of a type, it's the
    /// declaration of that type. For the name in the declaration of a type
    /// alias, it's the declaration of the type the alias stands for, so
    /// repeating the request from each destination follows a chain of aliases
    /// one alias at a time. In an array type, a `readonly` type, or
    /// parentheses, the destination is the declaration of the type inside
    /// them. In a union, it's the declaration of the only member that names a
    /// type, such as `Palette` in `Palette | null`.
    ///
    /// A type imported under its own name from another file of the project is
    /// followed to its declaration in that file once the project has been
    /// scanned. When the import renames the type, or that file doesn't export
    /// the name, there's no destination.
    ///
    /// Returns no destination when the written type doesn't name a declared
    /// type, such as `number` or an unannotated variable, or when a union
    /// names several types, such as `Light | Dark`. This operation doesn't
    /// depend on whether linting, formatting, or assists are enabled.
    ///
    /// Fails when the project isn't open, when this client hasn't opened the
    /// document, or when the document is too large to be parsed.
    fn type_definition(
        &self,
        params: TypeDefinitionParams,
    ) -> Result<Option<GoToDefinitionResult>, WorkspaceError>;

    /// Reads a file of an installed dependency, so that the workspace can
    /// answer requests about its content.
    ///
    /// The file is parsed with the settings of the project, but it isn't
    /// indexed. Biome keeps a limited number of these files and discards them to make room.
    ///
    /// Does nothing for a file outside an installed dependency, a file the
    /// project already indexes, or while a project scan runs. Fails when the
    /// project isn't open or the file can't be read.
    fn inspect_dependency(&self, params: InspectDependencyParams) -> Result<(), WorkspaceError>;

    /// Closes a file that this client opened.
    ///
    /// Other clients that have the file open keep their content. When no
    /// client has the file open anymore, the file is unloaded from the
    /// workspace, unless the scanner indexed it: it may still be required for
    /// multi-file analysis, so its content on disk is used again.
    fn close_file(&self, params: CloseFileParams) -> Result<(), WorkspaceError>;

    /// Updates the internal module graph using the provided path.
    ///
    /// ## Errors
    ///
    /// An error is emitted if the path doesn't exist inside the workspace. Use
    /// the method [Workspace::open_file] before updating the module graph.
    fn update_module_graph(&self, params: UpdateModuleGraphParams) -> Result<(), WorkspaceError>;

    /// Returns the filesystem implementation to open files with.
    ///
    /// This may be an in-memory file system.
    fn fs(&self) -> &dyn FsWithResolverProxy;

    // #endregion

    // #region SEARCH-RELATED METHODS

    /// Parses a pattern to be used in follow-up [`Self::search_pattern`]
    /// requests.
    ///
    /// Clients should call [`Self::drop_pattern()`] when they no need longer
    /// need it.
    fn parse_pattern(
        &self,
        params: ParsePatternParams,
    ) -> Result<ParsePatternResult, WorkspaceError>;

    /// Searches a file for matches of the given pattern.
    fn search_pattern(&self, params: SearchPatternParams) -> Result<SearchResults, WorkspaceError>;

    /// Used to indicate a client no longer needs a specific pattern.
    fn drop_pattern(&self, params: DropPatternParams) -> Result<(), WorkspaceError>;

    // #endregion

    // #region DEBUGGING METHODS

    /// Returns a textual, debug representation of the syntax tree for a given
    /// document.
    fn get_syntax_tree(
        &self,
        params: GetSyntaxTreeParams,
    ) -> Result<GetSyntaxTreeResult, WorkspaceError>;

    /// Returns a textual, debug representation of the control flow graph at a
    /// given position in the document.
    fn get_control_flow_graph(
        &self,
        params: GetControlFlowGraphParams,
    ) -> Result<String, WorkspaceError>;

    /// Returns a textual, debug representation of the formatter IR for a given
    /// document.
    fn get_formatter_ir(&self, params: GetFormatterIRParams) -> Result<String, WorkspaceError>;

    /// Returns an IR of the type information of the document
    fn get_type_info(&self, params: GetTypeInfoParams) -> Result<String, WorkspaceError>;

    /// Returns the registered types of the document
    fn get_registered_types(
        &self,
        params: GetRegisteredTypesParams,
    ) -> Result<String, WorkspaceError>;

    /// Returns a textual, debug representation of the semantic model for the document.
    fn get_semantic_model(&self, params: GetSemanticModelParams) -> Result<String, WorkspaceError>;

    /// Returns a serializable version of the module graph
    fn get_module_graph(
        &self,
        params: GetModuleGraphParams,
    ) -> Result<GetModuleGraphResult, WorkspaceError>;

    /// Returns debug information about this workspace.
    fn rage(&self, params: RageParams) -> Result<RageResult, WorkspaceError>;

    /// Returns information about the server this workspace is connected to or
    /// `None` if the workspace isn't connected to a server.
    fn server_info(&self) -> Option<&ServerInfo>;

    // #endregion
}

/// Runs `op` again when it is interrupted by a concurrent update to the
/// workspace database.
///
/// An interrupted operation surfaces as a [salsa::Cancelled] panic with the
/// [salsa::Cancelled::PendingWrite] cause. Any other cause (a panicked
/// thread, a local cancellation) is a different problem, so it is re-raised
/// instead of being hidden behind a retry.
pub(crate) fn retry_on_pending_write<T>(op: impl Fn() -> T) -> T {
    loop {
        match salsa::Cancelled::catch(std::panic::AssertUnwindSafe(&op)) {
            Ok(result) => return result,
            // The interrupting update finishes quickly, so retry shortly
            // after.
            Err(salsa::Cancelled::PendingWrite) => std::thread::sleep(Duration::from_millis(1)),
            Err(other) => std::panic::resume_unwind(Box::new(other)),
        }
    }
}

/// Wraps another [Workspace] so that short operations interrupted by a
/// concurrent update to the workspace database are automatically retried.
///
/// See [retry_on_pending_write] for what "interrupted" means. Callers that
/// would rather handle the interruption themselves — for example, LSP request
/// handlers that answer with `ContentModified` so the editor re-sends the
/// request — should call the inner workspace directly instead.
/// Project scans are delegated without retry because a scanner epoch queues
/// setter-based writes until the traversal completes.
pub struct RetryingWorkspace<W>(W);

impl<W: Workspace> RetryingWorkspace<W> {
    pub fn new(inner: W) -> Self {
        Self(inner)
    }
}

macro_rules! retrying_workspace_methods {
    ($(fn $name:ident($params:ident: $params_ty:ty) -> $return_ty:ty;)*) => {
        $(
            fn $name(&self, $params: $params_ty) -> $return_ty {
                retry_on_pending_write(|| self.0.$name($params.clone()))
            }
        )*
    };
}

impl<W: Workspace> Workspace for RetryingWorkspace<W> {
    fn scan_project(&self, params: ScanProjectParams) -> Result<ScanProjectResult, WorkspaceError> {
        self.0.scan_project(params)
    }

    retrying_workspace_methods! {
        fn open_project(params: OpenProjectParams) -> Result<OpenProjectResult, WorkspaceError>;
        fn update_settings(params: UpdateSettingsParams) -> Result<UpdateSettingsResult, WorkspaceError>;
        fn close_project(params: CloseProjectParams) -> Result<(), WorkspaceError>;
        fn open_file(params: OpenFileParams) -> Result<OpenFileResult, WorkspaceError>;
        fn file_exists(params: FileExistsParams) -> Result<bool, WorkspaceError>;
        fn file_features(params: SupportsFeatureParams) -> Result<FileFeaturesResult, WorkspaceError>;
        fn is_path_ignored(params: PathIsIgnoredParams) -> Result<bool, WorkspaceError>;
        fn get_file_content(params: GetFileContentParams) -> Result<String, WorkspaceError>;
        fn check_file_size(params: CheckFileSizeParams) -> Result<CheckFileSizeResult, WorkspaceError>;
        fn change_file(params: ChangeFileParams) -> Result<ChangeFileResult, WorkspaceError>;
        fn process_file(params: ProcessFileParams) -> Result<ProcessFileResult, WorkspaceError>;
        fn pull_diagnostics(params: PullDiagnosticsParams) -> Result<PullDiagnosticsResult, WorkspaceError>;
        fn pull_actions(params: PullActionsParams) -> Result<PullActionsResult, WorkspaceError>;
        fn pull_diagnostics_and_actions(params: PullDiagnosticsAndActionsParams) -> Result<PullDiagnosticsAndActionsResult, WorkspaceError>;
        fn format_file(params: FormatFileParams) -> Result<Printed, WorkspaceError>;
        fn format_range(params: FormatRangeParams) -> Result<Printed, WorkspaceError>;
        fn format_on_type(params: FormatOnTypeParams) -> Result<Printed, WorkspaceError>;
        fn fix_file(params: FixFileParams) -> Result<FixFileResult, WorkspaceError>;
        fn rename(params: RenameParams) -> Result<RenameResult, WorkspaceError>;
        fn go_to_definition(params: GoToDefinitionParams) -> Result<Option<GoToDefinitionResult>, WorkspaceError>;
        fn completions(params: CompletionsParams) -> Result<Option<CompletionsResult>, WorkspaceError>;
        fn hover(params: HoverParams) -> Result<Option<HoverResult>, WorkspaceError>;
        fn type_definition(params: TypeDefinitionParams) -> Result<Option<GoToDefinitionResult>, WorkspaceError>;
        fn inspect_dependency(params: InspectDependencyParams) -> Result<(), WorkspaceError>;
        fn close_file(params: CloseFileParams) -> Result<(), WorkspaceError>;
        fn update_module_graph(params: UpdateModuleGraphParams) -> Result<(), WorkspaceError>;
        fn parse_pattern(params: ParsePatternParams) -> Result<ParsePatternResult, WorkspaceError>;
        fn search_pattern(params: SearchPatternParams) -> Result<SearchResults, WorkspaceError>;
        fn drop_pattern(params: DropPatternParams) -> Result<(), WorkspaceError>;
        fn get_syntax_tree(params: GetSyntaxTreeParams) -> Result<GetSyntaxTreeResult, WorkspaceError>;
        fn get_control_flow_graph(params: GetControlFlowGraphParams) -> Result<String, WorkspaceError>;
        fn get_formatter_ir(params: GetFormatterIRParams) -> Result<String, WorkspaceError>;
        fn get_type_info(params: GetTypeInfoParams) -> Result<String, WorkspaceError>;
        fn get_registered_types(params: GetRegisteredTypesParams) -> Result<String, WorkspaceError>;
        fn get_semantic_model(params: GetSemanticModelParams) -> Result<String, WorkspaceError>;
        fn get_module_graph(params: GetModuleGraphParams) -> Result<GetModuleGraphResult, WorkspaceError>;
        fn rage(params: RageParams) -> Result<RageResult, WorkspaceError>;
    }

    // These two never touch the workspace database, so there is nothing to
    // retry.
    fn fs(&self) -> &dyn FsWithResolverProxy {
        self.0.fs()
    }

    fn server_info(&self) -> Option<&ServerInfo> {
        self.0.server_info()
    }
}

/// Convenience function for constructing a server instance of [Workspace]
pub fn server(fs: Arc<dyn FsWithResolverProxy>, threads: Option<usize>) -> Box<dyn Workspace> {
    let (watcher_tx, _) = bounded(0);
    let (service_tx, _) = watch::channel(ServiceNotification::IndexUpdated);
    let search_provider = cfg_select! {
        feature = "lang_grit" => crate::workspace::search::grit::GritSearchQuery::default(),
        _ => NoopQueryProvider {},
    };
    Box::new(LocalWorkspace::new(
        fs,
        watcher_tx,
        service_tx,
        Arc::new(search_provider),
        threads,
    ))
}

/// Convenience function for constructing a client instance of [Workspace]
pub fn client<T>(
    transport: T,
    fs: Box<dyn FsWithResolverProxy>,
) -> Result<Box<dyn Workspace>, WorkspaceError>
where
    T: WorkspaceTransport + RefUnwindSafe + Send + Sync + 'static,
{
    Ok(Box::new(WorkspaceClient::new(transport, fs)?))
}

/// [RAII](https://en.wikipedia.org/wiki/Resource_acquisition_is_initialization)
/// guard for an open file in a workspace, takes care of closing the file
/// automatically on drop
pub struct FileGuard<'app, W: Workspace + ?Sized> {
    workspace: &'app W,
    project_key: ProjectKey,
    path: BiomePath,
    close_on_drop: bool,
}

impl<'app, W: Workspace + ?Sized> FileGuard<'app, W> {
    pub fn new(
        workspace: &'app W,
        project_key: ProjectKey,
        path: BiomePath,
    ) -> Result<Self, WorkspaceError> {
        Ok(Self {
            workspace,
            project_key,
            path,
            close_on_drop: true,
        })
    }

    pub fn borrowed(
        workspace: &'app W,
        project_key: ProjectKey,
        path: BiomePath,
    ) -> Result<Self, WorkspaceError> {
        Ok(Self {
            workspace,
            project_key,
            path,
            close_on_drop: false,
        })
    }

    pub fn get_syntax_tree(&self) -> Result<GetSyntaxTreeResult, WorkspaceError> {
        self.workspace.get_syntax_tree(GetSyntaxTreeParams {
            project_key: self.project_key,
            path: self.path.clone(),
        })
    }

    pub fn get_control_flow_graph(&self, cursor: TextSize) -> Result<String, WorkspaceError> {
        self.workspace
            .get_control_flow_graph(GetControlFlowGraphParams {
                project_key: self.project_key,
                path: self.path.clone(),
                cursor,
            })
    }

    pub fn get_type_info(&self) -> Result<String, WorkspaceError> {
        self.workspace.get_type_info(GetTypeInfoParams {
            project_key: self.project_key,
            path: self.path.clone(),
        })
    }
    pub fn get_registered_types(&self) -> Result<String, WorkspaceError> {
        self.workspace
            .get_registered_types(GetRegisteredTypesParams {
                project_key: self.project_key,
                path: self.path.clone(),
            })
    }

    pub fn get_semantic_model(&self) -> Result<String, WorkspaceError> {
        self.workspace.get_semantic_model(GetSemanticModelParams {
            project_key: self.project_key,
            path: self.path.clone(),
        })
    }

    pub fn change_file(
        &self,
        version: i32,
        content: String,
    ) -> Result<ChangeFileResult, WorkspaceError> {
        self.workspace.change_file(ChangeFileParams {
            project_key: self.project_key,
            path: self.path.clone(),
            version,
            content,
            inline_config: None,
            editor_features: None,
        })
    }

    pub fn get_file_content(&self) -> Result<String, WorkspaceError> {
        self.workspace.get_file_content(GetFileContentParams {
            project_key: self.project_key,
            path: self.path.clone(),
        })
    }

    #[expect(clippy::too_many_arguments)]
    pub fn pull_diagnostics(
        &self,
        categories: RuleCategories,
        only: Vec<AnalyzerSelector>,
        skip: Vec<AnalyzerSelector>,
        pull_code_actions: bool,
        max_diagnostics: Option<u32>,
        diagnostic_level: Severity,
        enforce_assist: bool,
    ) -> Result<PullDiagnosticsResult, WorkspaceError> {
        self.workspace.pull_diagnostics(PullDiagnosticsParams {
            project_key: self.project_key,
            path: self.path.clone(),
            categories,
            only,
            skip,
            enabled_rules: vec![],
            include_code_fix: pull_code_actions,
            inline_config: None,
            max_diagnostics,
            diagnostic_level,
            enforce_assist,
        })
    }

    pub fn pull_actions(
        &self,
        range: Option<TextRange>,
        only: Vec<AnalyzerSelector>,
        skip: Vec<AnalyzerSelector>,
        suppression_reason: Option<String>,
        enabled_rules: Vec<AnalyzerSelector>,
        categories: RuleCategories,
    ) -> Result<PullActionsResult, WorkspaceError> {
        self.workspace.pull_actions(PullActionsParams {
            project_key: self.project_key,
            path: self.path.clone(),
            range,
            only,
            skip,
            suppression_reason,
            enabled_rules,
            categories,
            inline_config: None,
            compute_actions: true,
        })
    }

    pub fn format_file(&self) -> Result<Printed, WorkspaceError> {
        self.workspace.format_file(FormatFileParams {
            project_key: self.project_key,
            path: self.path.clone(),
            inline_config: None,
        })
    }

    pub fn check_file_size(&self) -> Result<CheckFileSizeResult, WorkspaceError> {
        self.workspace.check_file_size(CheckFileSizeParams {
            project_key: self.project_key,
            path: self.path.clone(),
        })
    }

    pub fn format_range(&self, range: TextRange) -> Result<Printed, WorkspaceError> {
        self.workspace.format_range(FormatRangeParams {
            project_key: self.project_key,
            path: self.path.clone(),
            range,
            inline_config: None,
        })
    }

    pub fn format_on_type(&self, offset: TextSize) -> Result<Printed, WorkspaceError> {
        self.workspace.format_on_type(FormatOnTypeParams {
            project_key: self.project_key,
            path: self.path.clone(),
            offset,
            inline_config: None,
        })
    }

    pub fn fix_file(
        &self,
        fix_file_mode: FixFileMode,
        should_format: bool,
        rule_categories: RuleCategories,
        only: Vec<AnalyzerSelector>,
        skip: Vec<AnalyzerSelector>,
        suppression_reason: Option<String>,
    ) -> Result<FixFileResult, WorkspaceError> {
        self.workspace.fix_file(FixFileParams {
            project_key: self.project_key,
            path: self.path.clone(),
            fix_file_mode,
            should_format,
            only,
            skip,
            rule_categories,
            suppression_reason,
            enabled_rules: vec![],
            inline_config: None,
        })
    }

    pub fn search_pattern(&self, pattern: &PatternId) -> Result<SearchResults, WorkspaceError> {
        self.workspace.search_pattern(SearchPatternParams {
            project_key: self.project_key,
            path: self.path.clone(),
            pattern: pattern.clone(),
        })
    }
}

impl<W: Workspace + ?Sized> Drop for FileGuard<'_, W> {
    fn drop(&mut self) {
        if !self.close_on_drop {
            return;
        }

        self.workspace
            .close_file(CloseFileParams {
                project_key: self.project_key,
                path: self.path.clone(),
            })
            // `close_file` can only error if the file was already closed, in
            // this case it's generally better to silently matcher the error
            // than panic (especially in a drop handler)
            .ok();
    }
}

#[cfg(test)]
#[path = "workspace.tests.rs"]
mod tests;
