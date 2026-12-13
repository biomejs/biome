use crate::diagnostics::McpDiagnostic;
use biome_configuration::ConfigurationPathHint;
use biome_diagnostics::{Diagnostic, DiagnosticExt, Error, Severity, serde};
use biome_fs::BiomePath;
use biome_service::configuration::{LoadedLocation, load_configuration};
use biome_service::db::DbState;
use biome_service::projects::ProjectKey;
use biome_service::settings::ModuleGraphResolutionKind;
use biome_service::workspace::{
    ClientId, CloseProjectParams, ConfigurationHook, OpenProjectParams, OpenProjectResult,
    RetryingWorkspace, ScanKind, ScanProjectParams, UpdateSettingsParams, WorkspaceServerWithDb,
};
use biome_service::{Workspace, WorkspaceError, WorkspaceServer};
use camino::{Utf8Path, Utf8PathBuf};
use parking_lot::Mutex;
use rustc_hash::FxHashSet;
use std::sync::Arc;

/// The Biome project of a session: the project of the daemon's shared
/// workspace that contains the session's working directory.
///
/// The session finds the project the way the CLI does, from the configuration
/// of its working directory. Without a configuration, it joins an open project
/// that contains the working directory, or else makes the working directory a
/// project of its own. The session registers as a client of the project, so
/// the project stays loaded while the session uses it, and the project's
/// files are indexed and watched by the daemon.
///
/// Several clients share a project's settings, and an editor's settings include
/// its extension options. So the session loads the configuration only while no
/// other client has the project open, and otherwise uses the settings that are
/// already there.
///
/// When the configuration has errors, tools report them, and each tool call
/// tries to load the configuration again, so the project resumes as soon as
/// the configuration is fixed.
///
/// The project loads the configuration again when the daemon's watcher sees a
/// configuration file of the project change. The watcher only sees the files
/// inside the project, so a change to a configuration that the project extends
/// from outside it, or to the user's configuration, applies from the next
/// session.
pub struct Project {
    workspace: Arc<WorkspaceServer>,
    db_state: Arc<DbState>,
    /// The client that the session's requests come from.
    client: ClientId,
    working_directory: Utf8PathBuf,
    state: Mutex<State>,
    /// The projects whose configuration the watcher saw change since the
    /// last load.
    changed_projects: Arc<Mutex<FxHashSet<ProjectKey>>>,
    _configuration_hook: ConfigurationHook,
}

enum State {
    /// The configuration hasn't been loaded yet, or had errors.
    Unloaded,
    /// The configuration of the project loaded.
    Loaded(ProjectKey),
    /// The session ended. A tool call that still runs doesn't open the
    /// project again.
    Closed,
}

impl Project {
    /// Creates the project of a session that started in `working_directory`.
    /// Nothing is opened until [Self::ensure_loaded].
    pub fn new(
        workspace: Arc<WorkspaceServer>,
        db_state: Arc<DbState>,
        client: ClientId,
        working_directory: Utf8PathBuf,
    ) -> Self {
        let changed_projects = Arc::new(Mutex::new(FxHashSet::default()));
        let configuration_hook = {
            let changed_projects = changed_projects.clone();
            workspace.on_configuration_change(move |project_key| {
                changed_projects.lock().insert(project_key);
            })
        };
        Self {
            workspace,
            db_state,
            client,
            working_directory,
            state: Mutex::new(State::Unloaded),
            changed_projects,
            _configuration_hook: configuration_hook,
        }
    }

    /// Returns the key of the project, after opening it and indexing its files
    /// when that hasn't happened yet, when a configuration file changed, or
    /// when the configuration had errors.
    ///
    /// Calls wait for each other, so only one of them loads the configuration.
    ///
    /// ## Errors
    ///
    /// Returns a diagnostic that lists the configuration errors, or says that
    /// the session ended or that the workspace failed.
    pub(crate) fn ensure_loaded(&self) -> Result<ProjectKey, McpDiagnostic> {
        let mut state = self.state.lock();
        let previous_key = match &*state {
            State::Loaded(key) if !self.changed_projects.lock().contains(key) => {
                return Ok(*key);
            }
            State::Loaded(key) => Some(*key),
            State::Unloaded => None,
            State::Closed => return Err(McpDiagnostic::session_ended()),
        };

        // A change that the watcher reports while the configuration loads
        // makes the next call load it again.
        self.changed_projects.lock().clear();
        // A project that loaded before stays open while it loads again, so
        // the session remains its client throughout.
        let key = self.load()?;
        // A changed configuration can move the project to another folder,
        // such as when the configuration of the working directory is removed
        // and one in a parent folder applies.
        if let Some(previous_key) = previous_key.filter(|previous_key| *previous_key != key) {
            let _ = self.workspace().close_project(CloseProjectParams {
                project_key: previous_key,
            });
        }
        *state = State::Loaded(key);
        Ok(key)
    }

    /// Stops the session's use of the project: the session is no longer a
    /// client of it, and later calls of [Self::ensure_loaded] fail. The
    /// workspace unloads the project when no other client has it open.
    ///
    /// Waits for a load in progress, so that the project it opens is closed.
    pub(crate) fn close(&self) {
        let mut state = self.state.lock();
        if let State::Loaded(project_key) = &*state {
            let _ = self.workspace().close_project(CloseProjectParams {
                project_key: *project_key,
            });
        }
        *state = State::Closed;
    }

    /// Returns a handle to the shared workspace that makes requests as the
    /// session's client, and retries the operations that a concurrent update
    /// from the watcher interrupts.
    pub(crate) fn workspace(&self) -> impl Workspace + '_ {
        RetryingWorkspace::new(self.client_workspace())
    }

    /// Returns the paths of the files of the project `project_key`. See
    /// [WorkspaceServerWithDb::project_files].
    pub(crate) fn project_files(
        &self,
        project_key: ProjectKey,
    ) -> Result<Vec<BiomePath>, WorkspaceError> {
        self.client_workspace().project_files(project_key)
    }

    /// The directory that relative paths in tool arguments are resolved against.
    pub(crate) fn root(&self) -> &Utf8Path {
        &self.working_directory
    }

    fn client_workspace(&self) -> WorkspaceServerWithDb<'_> {
        self.workspace.with_client(&self.db_state, self.client)
    }

    /// Loads the Biome configuration of the working directory, opens the
    /// project as the session's client, loads the configuration into it when
    /// no other client has it open, and asks for a full, watched scan.
    ///
    /// ## Errors
    ///
    /// Returns a diagnostic that lists the configuration errors when there are
    /// any, including errors in the nested configurations that the scan finds,
    /// or the error of the workspace operation that failed.
    fn load(&self) -> Result<ProjectKey, McpDiagnostic> {
        let workspace = self.workspace();
        let loaded_configuration = load_configuration(
            workspace.fs(),
            ConfigurationPathHint::FromWorkspace(self.working_directory.clone()),
        )
        .map_err(|error| McpDiagnostic::configuration_error(vec![Error::from(error)]))?;
        if loaded_configuration.has_errors() {
            // Errors that name no file are about the configuration file.
            let configuration_path = loaded_configuration.file_path().map(Utf8Path::to_path_buf);
            let errors = loaded_configuration
                .diagnostics
                .into_iter()
                .map(|error| match &configuration_path {
                    Some(path) => error.with_file_path(path.as_str()),
                    None => error,
                })
                .collect();
            return Err(McpDiagnostic::configuration_error(errors));
        }

        let project_directory = match (
            &loaded_configuration.loaded_location,
            loaded_configuration.directory_path(),
        ) {
            // A configuration found in a parent folder makes that folder the
            // project's directory, so the project holds every file that the
            // configuration applies to.
            (LoadedLocation::ParentFolder, Some(directory)) => directory.to_path_buf(),
            // Without a configuration, the session joins the open project
            // that contains its working directory, so that no file belongs
            // to two projects.
            _ if loaded_configuration.file_path().is_none() => {
                let workspace = self.client_workspace();
                workspace
                    .find_project_for_path(&self.working_directory)
                    .and_then(|project_key| workspace.project_get_path(project_key))
                    .unwrap_or_else(|| self.working_directory.clone())
            }
            // A configuration in the working directory, or in the user's
            // configuration folder, applies to the working directory.
            _ => self.working_directory.clone(),
        };

        // Opening a directory that is already open returns the key it has,
        // and records the session as one of its clients.
        let OpenProjectResult { project_key } = workspace
            .open_project(OpenProjectParams {
                path: BiomePath::new(&project_directory),
                open_uninitialized: true,
            })?;

        let loads_settings = !self.client_workspace().has_other_clients(project_key);
        if loads_settings {
            let settings = workspace
                .update_settings(UpdateSettingsParams {
                    project_key,
                    workspace_directory: Some(BiomePath::new(&project_directory)),
                    configuration: loaded_configuration.resolved_configuration(),
                    extended_configurations: loaded_configuration
                        .extended_configurations()
                        .into_iter()
                        .map(|(path, configuration)| (BiomePath::from(path), configuration))
                        .collect(),
                    module_graph_resolution_kind: ModuleGraphResolutionKind::from(
                        &ScanKind::Project,
                    ),
                })?;
            configuration_errors(&settings.diagnostics)?;
        }

        // A scan that isn't forced does nothing in a watched project, so the
        // scan is forced when new settings must apply to the indexed files, or
        // when an earlier, narrower scan didn't index every file.
        let indexed_fully = self
            .workspace
            .scan_kind(project_key)
            .is_some_and(|scan_kind| scan_kind >= ScanKind::Project);
        let scan = workspace
            .scan_project(ScanProjectParams {
                project_key,
                watch: true,
                force: loads_settings || !indexed_fully,
                scan_kind: ScanKind::Project,
                verbose: false,
            })?;
        configuration_errors(&scan.diagnostics)?;

        Ok(project_key)
    }
}

/// Returns a diagnostic for the configuration errors in `diagnostics`, if
/// there are any.
///
/// Errors that aren't about the configuration, such as a failure of the parser
/// in one file, are tagged as internal and don't stop the project.
fn configuration_errors(diagnostics: &[serde::Diagnostic]) -> Result<(), McpDiagnostic> {
    let errors: Vec<_> = diagnostics
        .iter()
        .filter(|diagnostic| {
            diagnostic.severity() >= Severity::Error && !diagnostic.tags().is_internal()
        })
        .cloned()
        .map(Error::from)
        .collect();
    if errors.is_empty() {
        Ok(())
    } else {
        Err(McpDiagnostic::configuration_error(errors))
    }
}

#[cfg(test)]
#[path = "project.tests.rs"]
mod tests;
