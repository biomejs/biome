//! Loading the configuration of a project, and the state that lets the
//! workspace load it again.
//!
//! A client gives the configuration of a project to
//! [Workspace::scan_project](crate::Workspace::scan_project), either as a hint
//! to find its file or as an inline value. The workspace keeps what the client
//! gave, the files the configuration was read from, and the overrides of the
//! client. When one of these files changes, the watcher, or a client through
//! [Workspace::notify_files_changed](crate::Workspace::notify_files_changed),
//! makes the workspace read them again and update the settings of the project.
//!
//! The layers of a configuration, from lowest to highest precedence, are the
//! `.editorconfig` file (when `useEditorconfig` is enabled), the configuration
//! file with its `extends`, and the overrides of the client.

use crate::configuration::{LoadedLocation, load_configuration, load_editorconfig};
use crate::projects::ProjectKey;
use crate::settings::ModuleGraphResolutionKind;
use crate::workspace::ProjectConfiguration;
use biome_configuration::{Configuration, ConfigurationPathHint};
use biome_deserialize::Merge;
use biome_diagnostics::serde::Diagnostic as SerdeDiagnostic;
use biome_diagnostics::{Diagnostic, Severity};
use biome_fs::ConfigName;
use biome_resolver::FsWithResolverProxy;
use camino::{Utf8Path, Utf8PathBuf};
use parking_lot::Mutex;
use rustc_hash::FxHashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

/// What the workspace keeps about the configuration of a project, to apply it
/// again with other overrides or to load it again when its files change.
#[derive(Clone, Debug)]
pub(crate) struct ProjectConfigurationState {
    /// Where the configuration was loaded from.
    pub(crate) configuration: ProjectConfiguration,
    /// The overrides of the last client that gave them.
    pub(crate) overrides: Option<Configuration>,
    pub(crate) module_graph_resolution_kind: ModuleGraphResolutionKind,
    /// The result of the last load of [Self::configuration].
    pub(crate) loaded: LoadedFiles,
    /// Whether the settings of the project come from [Self::loaded]. They
    /// don't when the last load had errors.
    pub(crate) applied: bool,
    /// Set when [Self::loaded] was only read, and the settings of the project
    /// don't come from it yet. The next call that applies the configuration
    /// builds them.
    pub(crate) pending: Option<PendingConfiguration>,
}

/// A configuration that was read without being applied.
#[derive(Clone, Debug)]
pub(crate) struct PendingConfiguration {
    /// The files of the settings in effect, restored if the configuration
    /// that was read fails to apply. `None` when the project has the default
    /// settings.
    pub(crate) files_in_effect: Option<LoadedFiles>,
}

impl ProjectConfigurationState {
    /// Whether the files must be read again when `overrides` replace the
    /// current ones, because they enable or disable `useEditorconfig`.
    pub(crate) fn needs_reading_with(&self, overrides: &Configuration) -> bool {
        matches!(self.configuration, ProjectConfiguration::FileSystem(_))
            && !self.loaded.configuration.use_editorconfig()
            && overrides.use_editorconfig() != self.loaded.uses_editorconfig
    }

    /// Returns the files of the settings in effect, before a new load replaces
    /// [Self::loaded].
    pub(crate) fn into_files_in_effect(self) -> Option<LoadedFiles> {
        match self.pending {
            Some(pending) => pending.files_in_effect,
            None => Some(self.loaded),
        }
    }

    /// Restores `files_in_effect` after the configuration in [Self::loaded]
    /// failed to apply. The files of the failed configuration stay watched, so
    /// that fixing them applies it.
    pub(crate) fn keep_files_in_effect(&mut self, files_in_effect: LoadedFiles) {
        let watch_paths = std::mem::take(&mut self.loaded.watch_paths);
        self.loaded = files_in_effect;
        self.loaded.watch_paths.extend(watch_paths);
        self.loaded.watch_paths.sort_unstable();
        self.loaded.watch_paths.dedup();
    }

    /// Returns the configuration of the files with the overrides on top.
    pub(crate) fn merged_configuration(&self) -> Configuration {
        let mut configuration = self.loaded.configuration.clone();
        if let Some(overrides) = &self.overrides {
            configuration.merge_with(overrides.clone());
        }
        configuration
    }

    /// Whether a change to `path` requires loading the configuration again.
    pub(crate) fn is_watching(&self, path: &Utf8Path) -> bool {
        self.loaded
            .watch_paths
            .iter()
            .any(|watch_path| watch_path == path)
    }
}

/// The configuration read from the files of a project, before the overrides.
#[derive(Clone, Debug, Default)]
pub(crate) struct LoadedFiles {
    /// The `.editorconfig` file merged with the configuration file.
    pub(crate) configuration: Configuration,
    /// The folder that the paths of the configuration are relative to.
    pub(crate) directory: Option<Utf8PathBuf>,
    pub(crate) extended_configurations: Vec<(Utf8PathBuf, Configuration)>,
    pub(crate) configuration_path: Option<Utf8PathBuf>,
    pub(crate) loaded_location: LoadedLocation,
    /// The files that the configuration comes from, and the files whose
    /// creation would change it, such as a missing `biome.json`.
    pub(crate) watch_paths: Vec<Utf8PathBuf>,
    pub(crate) diagnostics: Vec<SerdeDiagnostic>,
    /// Whether the `.editorconfig` file was read, which the overrides can
    /// decide.
    pub(crate) uses_editorconfig: bool,
}

impl LoadedFiles {
    pub(crate) fn has_errors(&self) -> bool {
        has_errors(&self.diagnostics)
    }
}

/// Returns whether one of `diagnostics` is an error.
pub(crate) fn has_errors(diagnostics: &[SerdeDiagnostic]) -> bool {
    diagnostics
        .iter()
        .any(|diagnostic| diagnostic.severity() >= Severity::Error)
}

/// Reads the configuration of the project in `project_path`.
///
/// `overrides` doesn't become part of the result: it only decides whether the
/// `.editorconfig` file is read, since a client can enable `useEditorconfig`.
///
/// Problems, such as a file that can't be read or parsed, are returned in
/// [LoadedFiles::diagnostics].
pub(crate) fn load_files(
    fs: &dyn FsWithResolverProxy,
    project_path: &Utf8Path,
    configuration: &ProjectConfiguration,
    overrides: Option<&Configuration>,
) -> LoadedFiles {
    match configuration {
        ProjectConfiguration::FileSystem(hint) => {
            load_files_from_hint(fs, project_path, hint.clone(), overrides)
        }
        ProjectConfiguration::Inline(configuration) => LoadedFiles {
            configuration: configuration.as_ref().clone(),
            directory: Some(project_path.to_path_buf()),
            ..Default::default()
        },
    }
}

fn load_files_from_hint(
    fs: &dyn FsWithResolverProxy,
    project_path: &Utf8Path,
    hint: ConfigurationPathHint,
    overrides: Option<&Configuration>,
) -> LoadedFiles {
    let mut watch_paths = match &hint {
        ConfigurationPathHint::FromUser(path) | ConfigurationPathHint::FromUserExternal(path)
            if fs.path_is_file(path) =>
        {
            vec![path.clone()]
        }
        _ => Vec::new(),
    };
    let loaded = match load_configuration(fs, hint) {
        Ok(loaded) => loaded,
        Err(error) => {
            return LoadedFiles {
                watch_paths: missing_configuration_paths(project_path)
                    .chain(watch_paths)
                    .collect(),
                diagnostics: vec![SerdeDiagnostic::new(error)],
                ..Default::default()
            };
        }
    };

    let configuration_path = loaded.file_path().map(Utf8Path::to_path_buf);
    let directory = match loaded.loaded_location {
        LoadedLocation::UserConfigFolder => None,
        LoadedLocation::InProject | LoadedLocation::ParentFolder => {
            loaded.directory_path().map(Utf8Path::to_path_buf)
        }
    }
    .unwrap_or_else(|| project_path.to_path_buf());
    match &configuration_path {
        Some(path) => watch_paths.push(path.clone()),
        // A configuration file created in the project applies to it.
        None => watch_paths.extend(missing_configuration_paths(project_path)),
    }
    let extended_configurations = loaded.extended_configurations();
    // Packages change only when they are installed again, and installing
    // them changes many files at once.
    watch_paths.extend(
        extended_configurations
            .iter()
            .map(|(path, _)| path)
            .filter(|path| {
                !path
                    .components()
                    .any(|component| component.as_str() == "node_modules")
            })
            .cloned(),
    );
    let file_configuration = loaded.resolved_configuration();
    let loaded_location = loaded.loaded_location;
    let mut diagnostics: Vec<_> = loaded
        .diagnostics
        .into_iter()
        .map(SerdeDiagnostic::new)
        .collect();

    let uses_editorconfig = file_configuration.use_editorconfig()
        || overrides.is_some_and(Configuration::use_editorconfig);
    let mut configuration = if uses_editorconfig {
        // `load_editorconfig` ignores an `.editorconfig` above the folder of
        // the configuration file.
        let configuration_directory = configuration_path
            .as_deref()
            .and_then(Utf8Path::parent)
            .map(Utf8Path::to_path_buf);
        match load_editorconfig(fs, directory.clone(), configuration_directory) {
            Ok(editorconfig) => {
                watch_paths.push(
                    editorconfig
                        .file_path
                        .unwrap_or_else(|| directory.join(".editorconfig")),
                );
                diagnostics.extend(
                    editorconfig
                        .diagnostics
                        .into_iter()
                        .map(SerdeDiagnostic::new),
                );
                editorconfig.configuration.unwrap_or_default()
            }
            Err(error) => {
                watch_paths.push(directory.join(".editorconfig"));
                diagnostics.push(SerdeDiagnostic::new(error));
                Configuration::default()
            }
        }
    } else {
        Configuration::default()
    };
    configuration.merge_with(file_configuration);

    watch_paths.sort_unstable();
    watch_paths.dedup();
    LoadedFiles {
        configuration,
        directory: Some(directory),
        extended_configurations,
        configuration_path,
        loaded_location,
        watch_paths,
        diagnostics,
        uses_editorconfig,
    }
}

/// The paths where a configuration file created in `project_path` would be.
fn missing_configuration_paths(project_path: &Utf8Path) -> impl Iterator<Item = Utf8PathBuf> {
    ConfigName::file_names()
        .into_iter()
        .map(|file_name| project_path.join(file_name))
}

type Hook = Arc<dyn Fn(&ConfigurationChange) + Send + Sync>;

/// What a hook registered with
/// [WorkspaceServer::on_configuration_change](crate::WorkspaceServer::on_configuration_change)
/// receives.
#[derive(Debug)]
pub struct ConfigurationChange<'a> {
    pub project_key: ProjectKey,
    /// Whether the configuration that was loaded is in effect. When it isn't,
    /// the project kept its previous settings.
    pub applied: bool,
    /// The diagnostics of the load. One of them can be an error even when
    /// the configuration is in effect.
    pub diagnostics: &'a [SerdeDiagnostic],
}

/// The hooks registered with
/// [WorkspaceServer::on_configuration_change](crate::WorkspaceServer::on_configuration_change).
#[derive(Default)]
pub(crate) struct ConfigurationHooks {
    next_id: AtomicU64,
    hooks: Mutex<FxHashMap<u64, Hook>>,
}

impl ConfigurationHooks {
    /// Registers `hook` until the returned handle drops.
    pub(crate) fn register(
        self: &Arc<Self>,
        hook: impl Fn(&ConfigurationChange) + Send + Sync + 'static,
    ) -> ConfigurationHook {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        self.hooks.lock().insert(id, Arc::new(hook));
        ConfigurationHook {
            hooks: self.clone(),
            id,
        }
    }

    /// Calls every registered hook.
    pub(crate) fn notify(&self, change: &ConfigurationChange) {
        // The hooks run without the lock, so that a hook can drop a handle.
        let hooks: Vec<_> = self.hooks.lock().values().cloned().collect();
        for hook in hooks {
            hook(change);
        }
    }
}

/// Keeps a hook registered with
/// [WorkspaceServer::on_configuration_change](crate::WorkspaceServer::on_configuration_change).
/// Dropping it unregisters the hook.
#[must_use = "dropping the handle unregisters the hook"]
pub struct ConfigurationHook {
    hooks: Arc<ConfigurationHooks>,
    id: u64,
}

impl Drop for ConfigurationHook {
    fn drop(&mut self) {
        self.hooks.hooks.lock().remove(&self.id);
    }
}
