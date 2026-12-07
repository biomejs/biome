use crate::workspace::CheckFileSizeResult;
use biome_analyze::RuleError;
use biome_configuration::diagnostics::{
    CantResolve, ConfigurationDiagnostic, EditorConfigDiagnostic,
};
use biome_configuration::{BiomeDiagnostic, CantLoadExtendFile};
use biome_console::fmt::Bytes;
use biome_console::markup;
use biome_diagnostics::{
    Advices, Category, Diagnostic, DiagnosticTags, Location, LogCategory, MessageAndDescription,
    Severity, Visit, category,
};
use biome_formatter::{FormatError, PrintError};
use biome_fs::{BiomePath, FileSystemDiagnostic};
#[cfg(feature = "lang_grit")]
use biome_grit_patterns::CompileError;
#[cfg(feature = "lang_js")]
use biome_js_analyze::utils::rename::RenameError;
use biome_languages::DocumentFileSource;
use biome_manifest::{BiomeManifestError, InvalidBiomeManifest};
use biome_parser::diagnostic::ParseDiagnostic;
#[cfg(feature = "plugins")]
use biome_plugin_loader::PluginDiagnostic;
use camino::Utf8Path;
use serde::{Deserialize, Serialize};
use std::error::Error;
use std::ffi::OsString;
use std::fmt;
use std::fmt::{Debug, Display, Formatter};
use std::process::{ExitCode, Termination};

/// Generic errors thrown during biome operations
#[derive(Deserialize, Diagnostic, Serialize)]
pub enum WorkspaceError {
    /// Thrown when Biome can't read a generic file.
    CantReadFile(CantReadFile),

    /// Error thrown when validating the configuration. Once deserialized,
    /// further checks have to be done.
    Configuration(ConfigurationDiagnostic),

    /// Emitted when the file is ignored and should not be processed.
    FileIgnored(FileIgnored),

    /// Diagnostics emitted when querying the file system.
    FileSystem(FileSystemDiagnostic),

    /// The formatter encountered an error while formatting the file.
    FormatError(FormatError),

    /// The file could not be formatted since it has syntax errors and
    /// `format_with_errors` is disabled.
    FormatWithErrorsDisabled(FormatWithErrorsDisabled),

    /// An operation is attempted on the registered project, but there is no
    /// registered project.
    NoProject(NoProject),

    /// Thrown when the workspace attempts to register a nested project, but no
    /// working directory was provided.
    NoWorkspaceDirectory(NoWorkspaceDirectory),

    /// Path contained a non-UTF8 character.
    NonUtf8Path(NonUtf8Path),

    /// A Biome manifest could be read but not deserialized or validated.
    InvalidBiomeManifest(InvalidBiomeManifest),

    /// The file does not exist in the [crate::Workspace].
    NotFound(NotFound),

    /// One or more errors occurred during plugin loading.
    #[cfg(feature = "plugins")]
    PluginErrors(PluginErrors),

    /// The formatter encountered an error while formatting the file.
    PrintError(PrintError),

    /// Diagnostic raised when a file is protected.
    ProtectedFile(ProtectedFile),

    /// Error thrown when Biome cannot rename a symbol.
    #[cfg(feature = "lang_js")]
    RenameError(RenameError),

    /// The file could not be analyzed because a rule caused an error.
    RuleError(RuleError),

    /// Error when searching for a pattern
    SearchError(SearchError),

    /// A file is not supported. Contains the language and path of the file.
    ///
    /// Use this error if Biome is trying to process a file that Biome can't
    /// understand.
    SourceFileNotSupported(SourceFileNotSupported),

    /// Error emitted by the underlying transport layer for a remote Workspace.
    TransportError(TransportError),

    /// Raised when there's an issue around the VCS integration.
    Vcs(VcsDiagnostic),

    /// Error in the workspace watcher.
    WatchError(WatchError),

    /// Go-to definition requires the linter or assist to be enabled.
    GoToDefinitionDisabled(GoToDefinitionDisabled),

    /// The database is not available or its lock is poisoned.
    DbError(DbError),

    /// Emitted when the rust gate feature isn't enabled
    FeatureNotEnabled(FeatureNotEnabledDiagnostic),
}

impl WorkspaceError {
    pub fn db_not_available() -> Self {
        Self::DbError(DbError {
            reason: "The database is not available for this workspace.".to_string(),
        })
    }

    pub fn db_lock_poisoned() -> Self {
        Self::DbError(DbError {
            reason: "The database lock is poisoned. This is a bug in Biome.".to_string(),
        })
    }
    pub fn format_with_errors_disabled() -> Self {
        Self::FormatWithErrorsDisabled(FormatWithErrorsDisabled)
    }

    pub fn cant_read_file(path: String) -> Self {
        Self::CantReadFile(CantReadFile { path })
    }

    pub fn invalid_pattern() -> Self {
        Self::SearchError(SearchError::InvalidPattern(InvalidPattern))
    }

    pub fn non_utf8_path(path: OsString) -> Self {
        Self::NonUtf8Path(NonUtf8Path {
            path: path.display().to_string(),
        })
    }

    pub fn not_found(path: impl Into<String>) -> Self {
        Self::NotFound(NotFound { path: path.into() })
    }

    #[inline]
    pub fn no_project() -> Self {
        Self::NoProject(NoProject)
    }

    pub fn no_workspace_directory() -> Self {
        Self::NoWorkspaceDirectory(NoWorkspaceDirectory)
    }

    pub fn file_ignored(path: String) -> Self {
        Self::FileIgnored(FileIgnored { path })
    }

    pub fn source_file_not_supported(
        language: DocumentFileSource,
        path: String,
        extension: Option<String>,
    ) -> Self {
        Self::SourceFileNotSupported(SourceFileNotSupported {
            file_source: language,
            path,
            extension,
        })
    }

    #[cfg(feature = "plugins")]
    pub fn plugin_errors(diagnostics: Vec<PluginDiagnostic>) -> Self {
        Self::PluginErrors(PluginErrors { diagnostics })
    }

    pub fn vcs_disabled() -> Self {
        Self::Vcs(VcsDiagnostic::DisabledVcs(DisabledVcs {}))
    }

    pub fn protected_file(file_path: impl Into<String>) -> Self {
        Self::ProtectedFile(ProtectedFile {
            file_path: file_path.into(),
            verbose_advice: ProtectedFileAdvice,
        })
    }

    pub fn go_to_definition_disabled() -> Self {
        Self::GoToDefinitionDisabled(GoToDefinitionDisabled)
    }

    pub fn is_editor_config_error(&self) -> bool {
        matches!(
            self,
            Self::Configuration(ConfigurationDiagnostic::EditorConfig(_))
        )
    }

    pub fn feature_not_enabled() -> Self {
        Self::FeatureNotEnabled(FeatureNotEnabledDiagnostic {})
    }
}

impl From<BiomeManifestError> for WorkspaceError {
    fn from(value: BiomeManifestError) -> Self {
        match value {
            BiomeManifestError::FileSystem(error) => Self::FileSystem(error),
            BiomeManifestError::Invalid(error) => Self::InvalidBiomeManifest(error),
        }
    }
}

impl Error for WorkspaceError {}

impl Debug for WorkspaceError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        std::fmt::Display::fmt(self, f)
    }
}

impl Display for WorkspaceError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        Diagnostic::description(self, f)
    }
}

impl Termination for WorkspaceError {
    fn report(self) -> ExitCode {
        ExitCode::FAILURE
    }
}

impl From<FormatError> for WorkspaceError {
    fn from(err: FormatError) -> Self {
        Self::FormatError(err)
    }
}

impl From<TransportError> for WorkspaceError {
    fn from(err: TransportError) -> Self {
        Self::TransportError(err)
    }
}

impl From<PrintError> for WorkspaceError {
    fn from(err: PrintError) -> Self {
        Self::PrintError(err)
    }
}

impl From<FileSystemDiagnostic> for WorkspaceError {
    fn from(err: FileSystemDiagnostic) -> Self {
        Self::FileSystem(err)
    }
}

impl From<BiomeDiagnostic> for WorkspaceError {
    fn from(value: BiomeDiagnostic) -> Self {
        Self::Configuration(value.into())
    }
}

impl From<EditorConfigDiagnostic> for WorkspaceError {
    fn from(value: EditorConfigDiagnostic) -> Self {
        Self::Configuration(value.into())
    }
}

impl From<CantLoadExtendFile> for WorkspaceError {
    fn from(value: CantLoadExtendFile) -> Self {
        Self::Configuration(BiomeDiagnostic::CantLoadExtendFile(value).into())
    }
}

impl From<CantResolve> for WorkspaceError {
    fn from(value: CantResolve) -> Self {
        Self::Configuration(BiomeDiagnostic::CantResolve(value).into())
    }
}

impl From<WorkspaceError> for biome_diagnostics::serde::Diagnostic {
    fn from(error: WorkspaceError) -> Self {
        Self::new(error)
    }
}

#[derive(Debug, Deserialize, Diagnostic, Serialize)]
#[diagnostic(
     category = "internalError/fs",
     severity = Error,
     message(
         description = "Biome does not support non-UTF8 characters in path: {path}",
         message("Biome does not support non-UTF8 characters in path: "<Emphasis>{self.path}</Emphasis>)
     ),
 )]
pub struct NonUtf8Path {
    #[location(resource)]
    path: String,
}

#[derive(Debug, Serialize, Deserialize, Diagnostic)]
#[diagnostic(
    category = "internalError/fs",
    message(
        message("The file "{self.path}" does not exist in the workspace."),
        description = "The file {path} does not exist in the workspace."
    ),
    tags(INTERNAL)
)]
pub struct NotFound {
    #[location(resource)]
    path: String,
}

#[derive(Debug, Diagnostic, Deserialize, Serialize)]
#[diagnostic(category = "internalError/panic", severity = Fatal, tags(INTERNAL))]
pub struct Panic {
    #[message]
    #[description]
    message: MessageAndDescription,
}

impl From<Panic> for biome_diagnostics::serde::Diagnostic {
    fn from(error: Panic) -> Self {
        Self::new(error)
    }
}

impl Panic {
    pub fn with_file(path: &Utf8Path) -> Self {
        Self {
            message: MessageAndDescription::from(
                markup! {
                    "A task panicked while processing "<Emphasis>{path.to_string()}</Emphasis>
                }
                .to_owned(),
            ),
        }
    }

    pub fn with_file_and_message(path: &Utf8Path, message: impl Into<String>) -> Self {
        Self {
            message: MessageAndDescription::from(
                markup! {
                    "A task panicked while processing "<Emphasis>{path.to_string()}</Emphasis>": "{message.into()}
                }
                .to_owned(),
            ),
        }
    }
}

#[derive(Debug, Serialize, Deserialize, Diagnostic)]
#[diagnostic(
    category = "format",
    message = "Code formatting aborted due to parsing errors. To format code with errors, enable the 'formatter.formatWithErrors' option."
)]
pub struct FormatWithErrorsDisabled;

#[derive(Debug, Serialize, Deserialize, Diagnostic)]
#[diagnostic(
    category = "project",
    severity = Warning,
    message = "Go-to definition is available only when linting or assist are enabled, or the editor setting is enabled."
)]
pub struct GoToDefinitionDisabled;

#[derive(Debug, Serialize, Deserialize, Diagnostic)]
#[diagnostic(
    category = "internalError/fs",
    message(
        message("Biome couldn't read the following file, maybe for permissions reasons or it doesn't exist: "{self.path}),
        description = "Biome couldn't read the following file, maybe for permissions reasons or it doesn't exist: {path}"
    )
)]
pub struct CantReadFile {
    #[location(resource)]
    path: String,
}

#[derive(Debug, Serialize, Deserialize, Diagnostic)]
#[diagnostic(
    category = "internalError/fs",
    message(
        message("The file "{self.path}" was ignored."),
        description = "The file {path} was ignored."
    ),
    severity = Warning,
)]
pub struct FileIgnored {
    #[location(resource)]
    path: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FileTooLarge {
    pub size: usize,
    pub limit: usize,
}

impl From<CheckFileSizeResult> for FileTooLarge {
    fn from(value: CheckFileSizeResult) -> Self {
        Self {
            size: value.file_size,
            limit: value.limit,
        }
    }
}

impl Diagnostic for FileTooLarge {
    fn severity(&self) -> Severity {
        Severity::Warning
    }

    fn description(&self, fmt: &mut Formatter<'_>) -> fmt::Result {
        write!(
            fmt,
            "The size of the file is {}, which exceeds the configured maximum of {} for this project.
Use the `files.maxSize` configuration to change the maximum size of files processed, or `files.includes` to ignore the file.",
            Bytes(self.size),
            Bytes(self.limit)
        )
    }

    fn message(&self, fmt: &mut biome_console::fmt::Formatter<'_>) -> std::io::Result<()> {
        fmt.write_markup(
            markup!{
                "The size of the file is "{Bytes(self.size)}", which exceeds the configured maximum of "{Bytes(self.limit)}" for this project.
Use the `files.maxSize` configuration to change the maximum size of files processed, or `files.includes` to ignore the file."
            }
        )
    }
}

#[derive(Debug, Serialize, Deserialize, Diagnostic)]
#[diagnostic(
    category = "project",
    message(
        message(
            "Biome attempted to perform an operation on the registered project, but no project was registered. This is a bug in Biome. If this problem persists, please report here: https://github.com/biomejs/biome/issues/"
        ),
        description = "Biome attempted to perform an operation on the registered project, but no project was registered. This is a bug in Biome. If this problem persists, please report here: https://github.com/biomejs/biome/issues/"
    )
)]
pub struct NoProject;

#[derive(Debug, Serialize, Deserialize, Diagnostic)]
#[diagnostic(
    category = "project",
    message = "Biome can't update the settings of a nested configuration because no workspace directory was provided."
)]
pub struct NoWorkspaceDirectory;

#[derive(Debug, Serialize, Deserialize)]
pub struct SourceFileNotSupported {
    file_source: DocumentFileSource,
    path: String,
    extension: Option<String>,
}

impl Diagnostic for SourceFileNotSupported {
    fn category(&self) -> Option<&'static Category> {
        Some(category!("fs/missingHandler"))
    }

    fn severity(&self) -> Severity {
        Severity::Warning
    }

    fn location(&self) -> Location<'_> {
        Location::builder().resource(&self.path).build()
    }

    fn message(&self, fmt: &mut biome_console::fmt::Formatter<'_>) -> std::io::Result<()> {
        if self.file_source != DocumentFileSource::Unknown {
            fmt.write_markup(markup! {
                "Biome doesn't support this feature for the language "<Emphasis>{{&self.file_source}}</Emphasis>
            })
        } else if let Some(ext) = self.extension.as_ref() {
            fmt.write_markup(markup! {
                "Biome could not determine the language for the file extension "<Emphasis>{{ext}}</Emphasis>
            })
        } else {
            fmt.write_markup(
                markup!{
                    "Biome could not determine the language for the file"<Emphasis>{self.path}</Emphasis>" because it doesn't have a clear extension"
                }
            )
        }
    }

    fn description(&self, fmt: &mut Formatter<'_>) -> fmt::Result {
        if self.file_source != DocumentFileSource::Unknown {
            write!(
                fmt,
                "Biome doesn't support this feature for the language {}",
                self.file_source
            )
        } else if let Some(ext) = self.extension.as_ref() {
            write!(
                fmt,
                "Biome could not determine the language for the file extension {ext}"
            )
        } else {
            write!(
                fmt,
                "Biome could not determine the language for the file {} because it doesn't have a clear extension",
                self.path
            )
        }
    }

    fn verbose_advices(&self, visitor: &mut dyn Visit) -> std::io::Result<()> {
        visitor.record_log(
            LogCategory::Info,
            &markup! {
                "If you want to turn off this diagnostic, consider using "<Emphasis>"--files-ignore-unknown"</Emphasis>" from the CLI, or "<Emphasis>"files.ignoreUnknown"</Emphasis>" from the configuration file."
            }
        )
    }
}

#[derive(Debug, Deserialize, Diagnostic, Serialize)]
pub enum SearchError {
    /// An invalid pattern was given
    PatternCompilationError(PatternCompilationError),
    /// No pattern with the given ID
    InvalidPattern(InvalidPattern),
    /// Error while executing the search query.
    QueryError(QueryDiagnostic),
}

#[derive(Debug, Deserialize, Diagnostic, Serialize)]
pub struct PatternCompilationError {
    #[message]
    #[description]
    message: MessageAndDescription,
}

impl From<ParseDiagnostic> for PatternCompilationError {
    fn from(diagnostic: ParseDiagnostic) -> Self {
        Self {
            message: diagnostic.message,
        }
    }
}

#[derive(Debug, Serialize, Deserialize, Diagnostic)]
#[diagnostic(
    category = "search",
    message(
        message("Invalid pattern -- this is a bug in Biome."),
        description = "If this problem persists, please report here: https://github.com/biomejs/biome/issues/"
    )
)]
pub struct InvalidPattern;

#[derive(Debug, Deserialize, Serialize)]
pub struct QueryDiagnostic(pub String);

impl Diagnostic for QueryDiagnostic {
    fn category(&self) -> Option<&'static Category> {
        Some(category!("search"))
    }

    fn severity(&self) -> Severity {
        Severity::Error
    }

    fn message(&self, fmt: &mut biome_console::fmt::Formatter<'_>) -> std::io::Result<()> {
        fmt.write_str("Error executing the Grit query")
    }

    fn description(&self, fmt: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        fmt.write_str(&self.0)
    }

    fn verbose_advices(&self, visitor: &mut dyn Visit) -> std::io::Result<()> {
        visitor.record_log(
            LogCategory::Info,
            &markup! { "Please consult "<Hyperlink href="https://biomejs.dev/reference/gritql">"our GritQL reference"</Hyperlink>"." }
        )
    }
}

pub fn extension_error(path: &BiomePath) -> WorkspaceError {
    let file_source = DocumentFileSource::from_path(path.as_path(), false);
    WorkspaceError::source_file_not_supported(
        file_source,
        path.clone().to_string(),
        path.clone().extension().map(|p| p.to_string()),
    )
}

#[derive(Debug, Serialize, Deserialize)]
/// Error emitted by the underlying transport layer for a remote Workspace
pub enum TransportError {
    /// Error emitted by the transport layer if the connection was lost due to an I/O error
    ChannelClosed,
    /// Error emitted by the transport layer if a request timed out
    Timeout,
    /// Error caused by a serialization or deserialization issue
    SerdeError(String),
    /// Error emitted when the remote workspace cancelled a request because
    /// its content changed while the request was running.
    ContentModified,
    /// Generic error type for RPC errors that can't be deserialized into RomeError
    RPCError(String),
    /// A diagnostic returned by a remote workspace.
    RemoteDiagnostic(Box<biome_diagnostics::serde::Diagnostic>),
}

impl Display for TransportError {
    fn fmt(&self, fmt: &mut Formatter) -> fmt::Result {
        self.description(fmt)
    }
}

impl Diagnostic for TransportError {
    fn category(&self) -> Option<&'static Category> {
        match self {
            Self::RemoteDiagnostic(diagnostic) => diagnostic.category(),
            _ => Some(category!("internalError/io")),
        }
    }

    fn severity(&self) -> Severity {
        match self {
            Self::RemoteDiagnostic(diagnostic) => diagnostic.severity(),
            _ => Severity::Error,
        }
    }

    fn description(&self, fmt: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::SerdeError(err) => write!(fmt, "serialization error: {err}"),
            Self::ChannelClosed => fmt.write_str(
                "a request to the remote workspace failed because the connection was interrupted",
            ),
            Self::Timeout => fmt.write_str("the request to the remote workspace timed out"),
            Self::ContentModified => fmt.write_str(
                "the remote workspace cancelled the request because its content changed",
            ),
            Self::RPCError(err) => fmt.write_str(err),
            Self::RemoteDiagnostic(diagnostic) => diagnostic.description(fmt),
        }
    }

    fn message(&self, fmt: &mut biome_console::fmt::Formatter<'_>) -> std::io::Result<()> {
        match self {
            Self::SerdeError(err) => write!(fmt, "serialization error: {err}"),
            Self::ChannelClosed => fmt.write_str(
                "a request to the remote workspace failed because the connection was interrupted",
            ),
            Self::Timeout => fmt.write_str("the request to the remote workspace timed out"),
            Self::ContentModified => fmt.write_str(
                "the remote workspace cancelled the request because its content changed",
            ),
            Self::RPCError(err) => fmt.write_str(err),
            Self::RemoteDiagnostic(diagnostic) => diagnostic.message(fmt),
        }
    }

    fn advices(&self, visitor: &mut dyn Visit) -> std::io::Result<()> {
        match self {
            Self::RemoteDiagnostic(diagnostic) => diagnostic.advices(visitor),
            _ => Ok(()),
        }
    }

    fn verbose_advices(&self, visitor: &mut dyn Visit) -> std::io::Result<()> {
        match self {
            Self::RemoteDiagnostic(diagnostic) => diagnostic.verbose_advices(visitor),
            _ => Ok(()),
        }
    }

    fn location(&self) -> Location<'_> {
        match self {
            Self::RemoteDiagnostic(diagnostic) => diagnostic.location(),
            _ => Location::builder().build(),
        }
    }

    fn tags(&self) -> DiagnosticTags {
        match self {
            Self::RemoteDiagnostic(diagnostic) => diagnostic.tags(),
            _ => DiagnosticTags::INTERNAL,
        }
    }

    fn source(&self) -> Option<&dyn Diagnostic> {
        match self {
            Self::RemoteDiagnostic(diagnostic) => diagnostic.source(),
            _ => None,
        }
    }
}

#[derive(Debug, Deserialize, Diagnostic, Serialize)]
pub enum VcsDiagnostic {
    /// When the VCS ignore file can't be found
    NoIgnoreFileFound(NoIgnoreFileFound),
    /// VCS is disabled
    DisabledVcs(DisabledVcs),
}

impl From<VcsDiagnostic> for WorkspaceError {
    fn from(value: VcsDiagnostic) -> Self {
        Self::Vcs(value)
    }
}

#[cfg(feature = "lang_grit")]
impl From<CompileError> for WorkspaceError {
    fn from(value: CompileError) -> Self {
        match value {
            CompileError::ParsePatternError(diagnostic) => Self::SearchError(
                SearchError::PatternCompilationError(PatternCompilationError::from(diagnostic)),
            ),
            // FIXME: This really needs proper diagnostics
            _ => Self::SearchError(SearchError::QueryError(QueryDiagnostic(format!(
                "{value:?}"
            )))),
        }
    }
}

#[derive(Debug, Diagnostic, Serialize, Deserialize)]
#[diagnostic(
    category = "internalError/fs",
    severity = Error,
    message(
        description = "Biome couldn't find an ignore file in the following folder: {path}",
        message("Biome couldn't find an ignore file in the following folder: "<Emphasis>{self.path}</Emphasis>),
    )
)]
pub struct NoIgnoreFileFound {
    #[location(resource)]
    pub path: String,
}

#[derive(Debug, Diagnostic, Serialize, Deserialize)]
#[diagnostic(
    category = "internalError/fs",
    severity = Warning,
    message = "Biome couldn't determine a folder for the VCS integration. VCS integration will be disabled."
)]
pub struct DisabledVcs {}

#[derive(Debug, Diagnostic, Serialize, Deserialize)]
#[diagnostic(
    category = "configuration",
    severity = Error,
    message(
        description = "Biome couldn't find the Tailwind CSS stylesheet {path} set in `tailwind.stylesheet`.",
        message("Biome couldn't find the Tailwind CSS stylesheet "<Emphasis>{self.path}</Emphasis>" set in "<Emphasis>"tailwind.stylesheet"</Emphasis>"."),
    )
)]
pub struct TailwindStylesheetNotFound {
    #[location(resource)]
    pub path: String,
}

#[derive(Debug, Diagnostic, Serialize, Deserialize)]
#[diagnostic(
    category = "configuration",
    severity = Error,
    message(
        description = "Biome doesn't read the Tailwind CSS stylesheet {path} set in `tailwind.stylesheet` because `files.includes` force-ignores it.",
        message("Biome doesn't read the Tailwind CSS stylesheet "<Emphasis>{self.path}</Emphasis>" set in "<Emphasis>"tailwind.stylesheet"</Emphasis>" because "<Emphasis>"files.includes"</Emphasis>" force-ignores it."),
    ),
    advice = "Remove the forced-ignore (`!!`) pattern from `files.includes`, or move the stylesheet to a path that isn't force-ignored."
)]
pub struct TailwindStylesheetIgnored {
    #[location(resource)]
    pub path: String,
}

#[derive(Debug, Diagnostic, Serialize, Deserialize)]
#[diagnostic(
    category = "configuration",
    severity = Error,
    message(
        description = "The Tailwind CSS stylesheet {path} set in `tailwind.stylesheet` is outside the project folder {project_path}, so Biome doesn't read it.",
        message("The Tailwind CSS stylesheet "<Emphasis>{self.path}</Emphasis>" set in "<Emphasis>"tailwind.stylesheet"</Emphasis>" is outside the project folder "<Emphasis>{self.project_path}</Emphasis>", so Biome doesn't read it."),
    )
)]
pub struct TailwindStylesheetOutsideProject {
    #[location(resource)]
    pub path: String,
    pub project_path: String,
    #[advice]
    pub advice: TailwindStylesheetOutsideProjectAdvice,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct TailwindStylesheetOutsideProjectAdvice;

impl Advices for TailwindStylesheetOutsideProjectAdvice {
    fn record(&self, visitor: &mut dyn Visit) -> std::io::Result<()> {
        visitor.record_log(
            LogCategory::Info,
            &markup! {
                "Move the stylesheet into the project folder, or move the root configuration file of Biome to a folder that contains the stylesheet."
            },
        )
    }
}

#[cfg(feature = "plugins")]
#[cfg_attr(feature = "plugins", derive(Debug, Serialize, Deserialize))]
pub struct PluginErrors {
    diagnostics: Vec<biome_plugin_loader::PluginDiagnostic>,
}

#[cfg(feature = "plugins")]
impl Diagnostic for PluginErrors {
    fn category(&self) -> Option<&'static Category> {
        Some(category!("plugin"))
    }

    fn severity(&self) -> Severity {
        Severity::Error
    }

    fn description(&self, fmt: &mut Formatter<'_>) -> fmt::Result {
        fmt.write_str("Error(s) during loading of plugins:")?;
        for diagnostic in &self.diagnostics {
            write!(fmt, "\n{diagnostic}")?;
        }
        Ok(())
    }

    fn message(&self, fmt: &mut biome_console::fmt::Formatter<'_>) -> std::io::Result<()> {
        fmt.write_markup(markup!("Error(s) during loading of plugins:"))?;

        for diagnostic in &self.diagnostics {
            fmt.write_str("\n")?;

            if let Some(biome_diagnostics::Resource::File(path)) = diagnostic.location().resource {
                fmt.write_markup(markup!(<Emphasis>{path}</Emphasis>": "))?;
            }

            diagnostic.message(fmt)?;
        }

        Ok(())
    }
}

#[derive(Debug, Serialize, Deserialize, Diagnostic)]
#[diagnostic(
    category = "project",
    severity = Information,
    message(
        message("The file "<Emphasis>{self.file_path}</Emphasis>" is protected because is handled by another tool. Biome won't process it."),
        description = "The file {file_path} is protected because is handled by another tool. Biome won't process it.",
    ),
    tags(VERBOSE)
)]
pub struct ProtectedFile {
    #[location(resource)]
    pub file_path: String,

    #[verbose_advice]
    pub verbose_advice: ProtectedFileAdvice,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ProtectedFileAdvice;

impl Advices for ProtectedFileAdvice {
    fn record(&self, visitor: &mut dyn Visit) -> std::io::Result<()> {
        visitor.record_log(LogCategory::Info, &markup! { "You can hide this diagnostic by using "<Emphasis>"--diagnostic-level=warn"</Emphasis>" to increase the diagnostic level shown by CLI." })
    }
}

#[derive(Debug, Deserialize, Diagnostic, Serialize)]
#[diagnostic(
    category = "project",
    severity = Error,
    message(
        message("Biome cannot watch files on disk: "<Info>{self.reason}</Info>),
        description = "Biome cannot watch files on disk: {reason}",
    ),
)]
pub struct WatchError {
    pub reason: String,
}

#[derive(Debug, Diagnostic, Serialize, Deserialize)]
#[diagnostic(
    category = "project",
    severity = Hint,
    message(
        message("Biome found the configuration file "{self.config_path}" outside of the current working directory "{self.working_directory}". If the configuration enables the scanner, Biome might scan the whole file system. This behaviour will be fixed in the next major version."),
        description = "Biome found the configuration file {config_path} outside of the current working directory {working_directory}. If the configuration enables the scanner, Biome might scan the whole file system. This behaviour will be fixed in the next major version."
    ),
)]
pub struct ConfigurationOutsideProject {
    pub config_path: String,
    pub working_directory: String,
}

#[derive(Debug, Diagnostic, Serialize, Deserialize)]
#[diagnostic(
    category = "project",
    severity = Fatal,
    message = "The rust feature isn't enabled",
    tags(INTERNAL)
)]
pub struct FeatureNotEnabledDiagnostic;

#[derive(Debug, Diagnostic, Serialize, Deserialize)]
#[diagnostic(
    category = "internalError/db",
    severity = Error,
    message(
        message("Database error: "<Info>{self.reason}</Info>),
        description = "Database error: {reason}",
    ),
    tags(INTERNAL)
)]
pub struct DbError {
    pub reason: String,
}

#[cfg(test)]
mod test {
    use crate::diagnostics::{CantReadFile, FileIgnored, SourceFileNotSupported};
    use crate::{TransportError, WorkspaceError};
    use biome_diagnostics::{DiagnosticExt, Error, print_diagnostic_to_string};
    use biome_formatter::FormatError;
    use biome_fs::BiomePath;
    use biome_languages::DocumentFileSource;
    use biome_module_graph::JsModuleInfoDiagnostic;
    use std::ffi::OsString;

    fn snap_diagnostic(test_name: &str, diagnostic: Error) {
        let content = print_diagnostic_to_string(&diagnostic);

        insta::with_settings!({
            prepend_module_to_snapshot => false,
        }, {
            insta::assert_snapshot!(test_name, content);

        });
    }

    #[test]
    fn diagnostic_size() {
        assert_eq!(std::mem::size_of::<WorkspaceError>(), 96)
    }

    #[test]
    fn file_ignored() {
        snap_diagnostic(
            "file_ignored",
            WorkspaceError::FileIgnored(FileIgnored {
                path: "example.js".to_string(),
            })
            .with_file_path("example.js"),
        )
    }

    #[test]
    fn cant_read_file() {
        snap_diagnostic(
            "cant_read_file",
            WorkspaceError::CantReadFile(CantReadFile {
                path: "example.js".to_string(),
            })
            .with_file_path("example.js"),
        )
    }

    #[test]
    fn not_found() {
        snap_diagnostic(
            "not_found",
            WorkspaceError::not_found("not_found.js").into(),
        )
    }

    #[test]
    fn source_file_not_supported() {
        let path = BiomePath::new("not_supported.toml");
        snap_diagnostic(
            "source_file_not_supported",
            WorkspaceError::SourceFileNotSupported(SourceFileNotSupported {
                file_source: DocumentFileSource::Unknown,
                path: path.to_string(),
                extension: path.extension().map(str::to_string),
            })
            .with_file_path("not_supported.toml"),
        )
    }

    #[test]
    fn transport_channel_closed() {
        snap_diagnostic(
            "transport_channel_closed",
            TransportError::ChannelClosed.into(),
        )
    }

    #[test]
    fn transport_timeout() {
        snap_diagnostic("transport_timeout", TransportError::Timeout.into())
    }

    #[test]
    fn transport_content_modified() {
        snap_diagnostic(
            "transport_content_modified",
            TransportError::ContentModified.into(),
        )
    }

    #[test]
    fn transport_rpc_error() {
        snap_diagnostic(
            "transport_rpc_error",
            TransportError::RPCError("Some generic error".to_string()).into(),
        )
    }

    #[test]
    fn transport_serde_error() {
        snap_diagnostic(
            "transport_serde_error",
            TransportError::SerdeError("Some serialization/deserialization error".to_string())
                .into(),
        )
    }

    #[test]
    fn formatter_syntax_error() {
        snap_diagnostic(
            "formatter_syntax_error",
            WorkspaceError::FormatError(FormatError::SyntaxError).with_file_path("example.js"),
        )
    }

    #[test]
    fn non_utf8_path() {
        snap_diagnostic(
            "non_utf8_path",
            Error::from(WorkspaceError::non_utf8_path(OsString::from("path.js"))),
        )
    }

    #[test]
    fn module_diagnostic() {
        let diagnostics =
            JsModuleInfoDiagnostic::exceeded_types_limit().with_file_path("example.js");
        snap_diagnostic("module_diagnostic", diagnostics);
    }
}

/// Biome can't find all the stylesheets that the frameworks of a package add
/// to every page, so the rules that check classes and custom properties skip
/// files that no `css.globals` configuration covers.
#[derive(Debug, Diagnostic, Serialize, Deserialize)]
#[diagnostic(
    category = "project/frameworks",
    severity = Information,
    message(
        message("Biome can't find all the stylesheets that the frameworks of this package add to every page."),
        description = "Biome can't find all the stylesheets that the frameworks of this package add to every page.",
    ),
)]
pub struct UnknownFrameworkStylesheets {
    #[location(resource)]
    pub manifest_path: String,

    #[advice]
    pub advice: UnknownFrameworkStylesheetsAdvice,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct UnknownFrameworkStylesheetsAdvice;

impl Advices for UnknownFrameworkStylesheetsAdvice {
    fn record(&self, visitor: &mut dyn Visit) -> std::io::Result<()> {
        visitor.record_log(
            LogCategory::Info,
            &markup! {
                "The rules "<Emphasis>"noUndeclaredClasses"</Emphasis>", "<Emphasis>"noUndeclaredCustomProperties"</Emphasis>" and "<Emphasis>"noUnusedClasses"</Emphasis>" don't report for files that aren't covered by "<Emphasis>"css.globals"</Emphasis>". This happens when a framework isn't installed, or when its configuration computes the stylesheets, for example with a function."
            },
        )?;
        visitor.record_log(
            LogCategory::Info,
            &markup! {
                "List these stylesheets in "<Emphasis>"css.globals"</Emphasis>" at the top level or in a matching override to enable the rules."
            },
        )
    }
}

/// Biome can't find all the modules that the frameworks of a package provide,
/// so `noUnresolvedImports` doesn't report some imports in the package.
#[derive(Debug, Diagnostic, Serialize, Deserialize)]
#[diagnostic(
    category = "project/frameworks",
    severity = Information,
    message(
        message("Biome can't find all the modules that the frameworks of this package provide."),
        description = "Biome can't find all the modules that the frameworks of this package provide.",
    ),
)]
pub struct UnknownFrameworkModules {
    #[location(resource)]
    pub manifest_path: String,

    #[advice]
    pub advice: UnknownFrameworkModulesAdvice,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct UnknownFrameworkModulesAdvice;

impl Advices for UnknownFrameworkModulesAdvice {
    fn record(&self, visitor: &mut dyn Visit) -> std::io::Result<()> {
        visitor.record_log(
            LogCategory::Info,
            &markup! {
                "The rule "<Emphasis>"noUnresolvedImports"</Emphasis>" doesn't report the imports in this package whose specifier is neither a path nor a package name, such as "<Emphasis>"astro:content"</Emphasis>"."
            },
        )?;
        visitor.record_log(
            LogCategory::Info,
            &markup! {
                "Install the dependencies of the package, and check that Biome supports the installed version of the framework."
            },
        )
    }
}

/// An entry of `css.globals` names no stylesheet.
#[derive(Debug, Diagnostic, Serialize, Deserialize)]
#[diagnostic(
    category = "project/frameworks",
    severity = Warning,
    message(
        message("The entry "<Emphasis>{self.entry}</Emphasis>" of "<Emphasis>"css.globals"</Emphasis>" doesn't match any stylesheet."),
        description = "The entry {entry} of css.globals doesn't match any stylesheet.",
    ),
)]
pub struct UnmatchedCssGlobal {
    pub entry: String,
}

/// A negated entry of `css.globals`, which Biome doesn't support.
#[derive(Debug, Diagnostic, Serialize, Deserialize)]
#[diagnostic(
    category = "project/frameworks",
    severity = Warning,
    message(
        message("The negated entry "<Emphasis>{self.entry}</Emphasis>" of "<Emphasis>"css.globals"</Emphasis>" isn't supported, so Biome ignores it."),
        description = "The negated entry {entry} of css.globals isn't supported, so Biome ignores it.",
    ),
)]
pub struct NegatedCssGlobal {
    pub entry: String,
}

/// An entry of `css.globals` is a glob pattern that isn't valid.
#[derive(Debug, Diagnostic, Serialize, Deserialize)]
#[diagnostic(
    category = "project/frameworks",
    severity = Warning,
    message(
        message("The entry "<Emphasis>{self.entry}</Emphasis>" of "<Emphasis>"css.globals"</Emphasis>" isn't a valid glob pattern: "{self.error}),
        description = "The entry {entry} of css.globals isn't a valid glob pattern: {error}",
    ),
)]
pub struct InvalidCssGlobal {
    pub entry: String,
    pub error: String,
}

/// A stylesheet that `css.globals` names can't be read, for example because
/// it's larger than `files.maxSize`.
#[derive(Debug, Diagnostic, Serialize, Deserialize)]
#[diagnostic(
    category = "project/frameworks",
    severity = Warning,
    message(
        message("Biome can't read the stylesheet "<Emphasis>{self.path}</Emphasis>" that "<Emphasis>"css.globals"</Emphasis>" names, so the rules that check classes and custom properties skip files to which the stylesheet applies."),
        description = "Biome can't read the stylesheet {path} that css.globals names, so the rules that check classes and custom properties skip files to which the stylesheet applies.",
    ),
)]
pub struct UnreadableCssGlobal {
    #[location(resource)]
    pub path: String,
}
