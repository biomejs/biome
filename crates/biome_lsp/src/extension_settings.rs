use std::str::FromStr;

use biome_configuration::Configuration;
use biome_service::settings::{EditorFeature, EditorFeatures};
use biome_service::workspace::ScanKind;
use camino::Utf8PathBuf;
use serde::{Deserialize, Serialize};
use serde_json::{Error, Value};
use tracing::debug;

pub(crate) const CONFIGURATION_SECTION: &str = "biome";

#[derive(Debug, Default, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
/// The settings applied to the workspace by the LSP
pub struct WorkspaceSettings {
    /// Unstable features enabled
    #[serde(default)]
    pub unstable: bool,

    /// Enable rename capability
    /// Deprecated, use `experimental.rename` instead
    pub rename: Option<bool>,

    /// Only run Biome if a `biome.json` configuration file exists.
    pub require_configuration: Option<bool>,

    /// Path to the configuration file to prefer over the default `biome.json`.
    pub configuration_path: Option<String>,

    /// Experimental settings
    pub experimental: Option<ExperimentalSettings>,

    /// Inline configuration, which gets merged before applying querying instructions via workspace
    pub inline_config: Option<Configuration>,

    /// Enables the "go-to" features, by-passing the use of linting or assist. Disabled by default.
    pub go_to_definition: Option<bool>,

    /// Enables the completion of names at the cursor. Disabled by default.
    #[cfg(feature = "lsp_language_features")]
    pub completion: Option<bool>,

    /// Enables the description of the declaration under the cursor. Disabled
    /// by default.
    #[cfg(feature = "lsp_language_features")]
    pub hover: Option<bool>,

    /// Enables navigation from the name under the cursor to the declaration
    /// of its written type. Disabled by default. Enabling it scans the
    /// project, so that imported types can be followed to other files.
    #[cfg(feature = "lsp_language_features")]
    pub type_definition: Option<bool>,
}

#[derive(Debug, Default, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ExperimentalSettings {
    /// Enable experimental symbol renaming
    pub rename: Option<bool>,
}

/// The `biome.*` extension settings
#[derive(Debug)]
pub(crate) struct ExtensionSettings {
    pub(crate) settings: WorkspaceSettings,
}

impl ExtensionSettings {
    pub(crate) fn new() -> Self {
        Self {
            settings: WorkspaceSettings::default(),
        }
    }

    pub(crate) fn set_workspace_settings(&mut self, value: Value) -> Result<(), Error> {
        let workspace_settings = serde_json::from_value(value)?;
        self.settings = workspace_settings;
        debug!("Correctly stored the settings coming from the client.");
        Ok(())
    }

    pub(crate) fn requires_configuration(&self) -> bool {
        self.settings.require_configuration.unwrap_or_default()
    }

    pub(crate) fn configuration_path(&self) -> Option<Utf8PathBuf> {
        match self.settings.configuration_path.as_deref() {
            // Ignore if empty as VS Code responses an empty string even if it's not set.
            Some(config_path) if !config_path.is_empty() => Utf8PathBuf::from_str(config_path).ok(),
            _ => None,
        }
    }

    pub(crate) fn inline_config(&self) -> Option<Box<Configuration>> {
        self.settings.inline_config.clone().map(Box::new)
    }

    pub(crate) fn editor_features(&self) -> EditorFeatures {
        let go_to_definition = self.settings.go_to_definition.unwrap_or_default();
        let mut features = EditorFeatures::default();
        if go_to_definition {
            features.insert(EditorFeature::GotoDefinition);
        }
        #[cfg(feature = "lsp_language_features")]
        if self.settings.completion.unwrap_or_default() {
            features.insert(EditorFeature::Completion);
        }
        #[cfg(feature = "lsp_language_features")]
        if self.settings.hover.unwrap_or_default() {
            features.insert(EditorFeature::Hover);
        }
        #[cfg(feature = "lsp_language_features")]
        if self.settings.type_definition.unwrap_or_default() {
            features.insert(EditorFeature::TypeDefinition);
        }

        features
    }

    /// Which [ScanKind] is required for the current editor features
    pub(crate) fn scan_kind_from_editor_features(&self) -> ScanKind {
        let features = self.editor_features();
        if features.contains(EditorFeature::GotoDefinition)
            || (cfg!(feature = "lsp_language_features")
                && (features.contains(EditorFeature::Completion)
                    || features.contains(EditorFeature::Hover)
                    || features.contains(EditorFeature::TypeDefinition)))
        {
            ScanKind::Project
        } else {
            ScanKind::KnownFiles
        }
    }
}
