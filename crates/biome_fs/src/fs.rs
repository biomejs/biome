use crate::{BiomePath, PathInterner};
use biome_diagnostics::{
    Advices, Category, Diagnostic, Error, IoError, Location, LogCategory, Severity, Visit,
    category, console,
};
use camino::{Utf8Path, Utf8PathBuf};
use directories::ProjectDirs;
pub use memory::{ErrorEntry, MemoryFileSystem};
pub use os::{OsFileSystem, TemporaryFs};
use papaya::{HashSetRef, LocalGuard};
use serde::{Deserialize, Serialize};
use std::fmt::{Debug, Display, Formatter};
use std::hash::RandomState;
use std::panic::RefUnwindSafe;
use std::path::Path;
use std::sync::Arc;
use std::{fmt, io};
use tracing::info;

mod memory;
mod os;

pub struct ConfigName;

impl ConfigName {
    const BIOME_JSON: [&'static str; 4] =
        ["biome.json", "biome.jsonc", ".biome.json", ".biome.jsonc"];

    pub const fn biome_json() -> &'static str {
        Self::BIOME_JSON[0]
    }

    pub const fn biome_jsonc() -> &'static str {
        Self::BIOME_JSON[1]
    }

    pub const fn file_names() -> [&'static str; 4] {
        Self::BIOME_JSON
    }

    pub fn matches_file_name(file_name: &str) -> bool {
        Self::BIOME_JSON.contains(&file_name)
    }

    pub fn is_manifest_file(path: &Utf8Path) -> bool {
        path.file_name().is_some_and(Self::matches_file_name)
    }
}

/// File names recognized as Biome manifests.
pub struct ManifestName;

impl ManifestName {
    const BIOME_MANIFEST_JSON: [&'static str; 2] = ["biome-manifest.json", "biome-manifest.jsonc"];

    /// Returns the strict JSON manifest name.
    pub const fn biome_manifest_json() -> &'static str {
        Self::BIOME_MANIFEST_JSON[0]
    }

    /// Returns the JSON-with-comments manifest name.
    pub const fn biome_manifest_jsonc() -> &'static str {
        Self::BIOME_MANIFEST_JSON[1]
    }

    /// Returns manifest names in lookup priority order.
    pub const fn file_names() -> [&'static str; 2] {
        Self::BIOME_MANIFEST_JSON
    }

    pub fn is_manifest_file(path: &Utf8Path) -> bool {
        path.file_name()
            .is_some_and(|file_name| Self::file_names().contains(&file_name))
    }
}

/// Represents the kind of filesystem entry a path points at.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PathKind {
    File { is_symlink: bool },
    Directory { is_symlink: bool },
}

impl Default for PathKind {
    fn default() -> Self {
        Self::File { is_symlink: false }
    }
}

impl PathKind {
    pub fn is_file(self) -> bool {
        matches!(self, Self::File { .. })
    }

    pub fn is_dir(self) -> bool {
        matches!(self, Self::Directory { .. })
    }

    pub fn is_symlink(self) -> bool {
        match self {
            Self::File { is_symlink } => is_symlink,
            Self::Directory { is_symlink } => is_symlink,
        }
    }
}

/// Kind of direct directory entry without following symbolic links.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DirEntryKind {
    File,
    Directory,
    Symlink,
    Other,
}

/// Receives a borrowed directory entry or an error encountered while reading one.
pub type DirEntryVisitor<'a> = dyn FnMut(io::Result<(&Utf8Path, DirEntryKind)>) + 'a;

pub trait FileSystem: Send + Sync + RefUnwindSafe {
    /// Creates a logical Biome path from filesystem input.
    ///
    /// Relative input is anchored to this filesystem's working directory before `.` and `..`
    /// components are normalized. Empty input resolves to the working directory. Construction
    /// does not access the filesystem or resolve symbolic links.
    fn biome_path(&self, input: &Utf8Path) -> BiomePath {
        if let Some(path) = BiomePath::from_virtual_path(input) {
            path
        } else if input.is_absolute() {
            BiomePath::new(input)
        } else {
            let working_directory = self.working_directory().unwrap_or_default();
            BiomePath::new(working_directory.join(input))
        }
    }

    /// Creates a logical Biome path relative to `base`.
    ///
    /// Absolute input does not use `base`. Relative input, including empty input, is joined to
    /// `base` before lexical normalization. Construction does not access the filesystem or resolve
    /// symbolic links.
    fn biome_path_from(&self, base: &BiomePath, input: &Utf8Path) -> BiomePath {
        if let Some(path) = BiomePath::from_virtual_path(input) {
            path
        } else if input.is_absolute() {
            BiomePath::new(input)
        } else {
            BiomePath::new(base.join(input))
        }
    }

    /// It opens a file with the given set of options
    fn open_with_options(&self, path: &Utf8Path, options: OpenOptions)
    -> io::Result<Box<dyn File>>;

    /// Initiate a traversal of the filesystem
    ///
    /// This method creates a new "traversal scope" that can be used to
    /// efficiently batch many filesystem read operations
    fn traversal<'scope>(&'scope self, func: BoxedTraversal<'_, 'scope>);

    /// Return the path to the working directory
    fn working_directory(&self) -> Option<Utf8PathBuf>;

    /// Checks if the given path exists in the file system
    fn path_exists(&self, path: &Utf8Path) -> bool;

    /// Checks if the given path is a regular file.
    ///
    /// This methods follows symlinks, so it is possible for
    /// [Self::path_is_symlink()] and this method to return `true` for the same
    /// path.
    fn path_is_file(&self, path: &Utf8Path) -> bool {
        Self::path_kind(self, path).is_ok_and(PathKind::is_file)
    }

    /// Checks if the given path is a directory
    ///
    /// This methods follows symlinks, so it is possible for
    /// [Self::path_is_symlink()] and this method to return `true` for the same
    /// path.
    fn path_is_dir(&self, path: &Utf8Path) -> bool {
        Self::path_kind(self, path).is_ok_and(PathKind::is_dir)
    }

    /// Checks if the given path is a symlink
    fn path_is_symlink(&self, path: &Utf8Path) -> bool {
        Self::symlink_path_kind(self, path).is_ok_and(PathKind::is_symlink)
    }

    /// Returns metadata about the path.
    ///
    /// This method follows symlinks.
    ///
    /// Errors if the path doesn't exist (including broken symlinks), isn't
    /// accessible, or if the path points to neither a file or directory.
    fn path_kind(&self, path: &Utf8Path) -> Result<PathKind, FileSystemDiagnostic>;

    /// Returns metadata about the path without following symlinks.
    ///
    /// In other words, it returns the kind of the symlink itself, if it is one.
    /// If the path is an ordinary file or directory, it still returns its kind.
    ///
    /// Errors if the path doesn't exist, isn't accessible, or if the path is
    /// not a file, directory, or symlink.
    fn symlink_path_kind(&self, path: &Utf8Path) -> Result<PathKind, FileSystemDiagnostic>;

    /// Streams the direct entries of `path` without following symbolic links on children.
    ///
    /// Symbolic links on `path` itself are followed, matching directory traversal of a
    /// symlinked root.
    ///
    /// Direct listing is a filesystem-wide capability. Implementations that support it
    /// return `Some` for every path; the default returns `None` so callers can fall back
    /// to [`Self::traversal`].
    ///
    /// Returns `Some(Err(err))` when `path` cannot be opened as a directory. Errors reading
    /// individual entries go to `visit` without aborting the rest of the listing.
    fn read_dir_entries(
        &self,
        _path: &Utf8Path,
        _visit: &mut DirEntryVisitor<'_>,
    ) -> Option<io::Result<()>> {
        None
    }

    /// This method accepts a directory path (`search_dir`) and a slice of file
    /// names (`search_files`),
    ///
    /// It looks for `search_files` in the given `search_dir`, and if they're
    /// not there, it starts navigating upwards to parent directories until it
    /// finds a file that matches one of the `search_files` in one of those, or
    /// until there aren't any more parent folders, whichever comes first.
    ///
    /// If no file is found, the method returns `None`.
    fn auto_search_files(
        &self,
        search_dir: &Utf8Path,
        search_files: &[&str],
    ) -> Option<AutoSearchResult> {
        self.auto_search_files_with_predicate(search_dir, search_files, &mut |_, _| true)
    }

    /// Same as `auto_search_files()`, but runs a predicate on the path and
    /// content of any file that matches `search_files` before deciding if it
    /// really is a match.
    fn auto_search_files_with_predicate(
        &self,
        search_dir: &Utf8Path,
        search_files: &[&str],
        predicate: &mut dyn FnMut(&Utf8Path, &str) -> bool,
    ) -> Option<AutoSearchResult> {
        let mut current_search_dir = search_dir.to_path_buf();
        let mut is_searching_in_parent_dir = false;
        loop {
            // Iterate all possible file names
            for file_name in search_files {
                let file_path = current_search_dir.join(file_name);
                match self.read_file_from_path(&file_path) {
                    Ok(content) => {
                        if !predicate(&file_path, &content) {
                            break;
                        }
                        if is_searching_in_parent_dir {
                            info!(
                                "Biome auto discovered the file at the following path that isn't in the working directory:\n{:?}",
                                current_search_dir
                            );
                        }
                        return Some(AutoSearchResult {
                            content,
                            file_path,
                            directory_path: current_search_dir,
                        });
                    }
                    Err(_) => {
                        info!(
                            "Couldn't find the configuration file at {}.",
                            file_path.as_str()
                        );
                    }
                }
            }

            if let Some(parent_search_dir) = current_search_dir.parent() {
                current_search_dir = Utf8PathBuf::from(parent_search_dir);
                is_searching_in_parent_dir = true;
            } else {
                break;
            }
        }

        None
    }

    /// Reads an array of **file** paths from the file system. It returns the contents of the first match.
    fn read_files_from_paths(&self, paths: &[Utf8PathBuf]) -> Option<AutoSearchResult> {
        self.read_file_from_paths_with_predicate(paths, &mut |_, _| true)
    }

    fn read_file_from_paths_with_predicate(
        &self,
        paths: &[Utf8PathBuf],
        predicate: &mut dyn FnMut(&Utf8Path, &str) -> bool,
    ) -> Option<AutoSearchResult> {
        for file_path in paths {
            match self.read_file_from_path(file_path) {
                Ok(content) => {
                    if !predicate(file_path, &content) {
                        continue;
                    }
                    return Some(AutoSearchResult {
                        content,
                        file_path: file_path.to_path_buf(),
                        directory_path: file_path
                            .parent()
                            .map_or(Utf8PathBuf::new(), |path| path.to_path_buf()),
                    });
                }
                Err(_) => {
                    info!(
                        "Couldn't find the configuration file at {}.",
                        file_path.as_str()
                    );
                }
            }
        }

        None
    }

    /// Returns the directory that matches:
    /// - `$XDG_CONFIG_HOME` or `~$HOME/.config/biome` on linux
    /// - `/Users/$USER/Library/Application Support/biome` on macOS
    /// - `C:\Users\$USER\AppData\Roaming\biome\config` on Windows
    fn user_config_dir(&self) -> Option<Utf8PathBuf> {
        if let Some(project_dir) = ProjectDirs::from("", "", "biome") {
            let config_dir =
                Utf8PathBuf::from_path_buf(project_dir.config_dir().to_path_buf()).ok()?;

            return Some(config_dir);
        }

        None
    }

    /// Reads the content of a file specified by `file_path`.
    ///
    /// This method attempts to open and read the entire content of a file at the given path.
    ///
    /// ## Errors
    /// This method logs an error message and returns a `FileSystemDiagnostic` error in two scenarios:
    /// - If the file cannot be opened, possibly due to incorrect path or permission issues.
    /// - If the file is opened but its content cannot be read, potentially due to the file being damaged.
    fn read_file_from_path(&self, file_path: &Utf8Path) -> Result<String, FileSystemDiagnostic> {
        match self.open_with_options(file_path, OpenOptions::default().read(true)) {
            Ok(mut file) => {
                let mut content = String::new();
                match file.read_to_string(&mut content) {
                    Ok(_) => Ok(content),
                    Err(err) => Err(FileSystemDiagnostic {
                        path: file_path.to_string(),
                        severity: Severity::Error,
                        error_kind: FsErrorKind::CantReadFile,
                        source: Some(Error::from(
                            IoError::from(err).with_category(category!("fs/io")),
                        )),
                    }),
                }
            }
            Err(err) => Err(FileSystemDiagnostic {
                path: file_path.to_string(),
                severity: Severity::Error,
                error_kind: FsErrorKind::CantReadFile,
                source: Some(Error::from(
                    IoError::from(err).with_category(category!("fs/io")),
                )),
            }),
        }
    }
    /// Returns the resolution of a symbolic link.
    fn read_link(&self, path: &Utf8Path) -> io::Result<Utf8PathBuf>;

    fn get_changed_files(&self, base: &str) -> io::Result<Vec<String>>;

    fn get_staged_files(&self) -> io::Result<Vec<String>>;
}

/// Result of the auto search
#[derive(Debug)]
pub struct AutoSearchResult {
    /// The content of the file
    pub content: String,
    /// The path of the file found
    pub file_path: Utf8PathBuf,
    /// The directory where the file was found
    pub directory_path: Utf8PathBuf,
}

pub trait File {
    /// Read the content of the file into `buffer`
    fn read_to_string(&mut self, buffer: &mut String) -> io::Result<()>;

    /// Overwrite the content of the file with the provided bytes
    ///
    /// This will write to the associated memory buffer, as well as flush the
    /// new content to the disk if this is a physical file
    fn set_content(&mut self, content: &[u8]) -> io::Result<()>;

    /// Returns the version of the current file
    fn file_version(&self) -> i32;
}

/// This struct is a "mirror" of [std::fs::FileOptions].
/// Refer to their documentation for more details
#[derive(Default, Debug)]
pub struct OpenOptions {
    read: bool,
    write: bool,
    truncate: bool,
    create: bool,
    create_new: bool,
}

impl OpenOptions {
    pub fn read(mut self, read: bool) -> Self {
        self.read = read;
        self
    }
    pub fn write(mut self, write: bool) -> Self {
        self.write = write;
        self
    }
    pub fn truncate(mut self, truncate: bool) -> Self {
        self.truncate = truncate;
        self
    }
    pub fn create(mut self, create: bool) -> Self {
        self.create = create;
        self
    }
    pub fn create_new(mut self, create_new: bool) -> Self {
        self.create_new = create_new;
        self
    }

    pub fn into_fs_options(self, options: &mut std::fs::OpenOptions) -> &mut std::fs::OpenOptions {
        options
            .read(self.read)
            .write(self.write)
            .truncate(self.truncate)
            .create(self.create)
            .create_new(self.create_new)
    }
}

/// Trait that contains additional methods to work with [FileSystem]
pub trait FileSystemExt: FileSystem {
    /// Open a file with the `read` option
    ///
    /// Equivalent to [std::fs::File::open]
    fn open(&self, path: &Utf8Path) -> io::Result<Box<dyn File>> {
        self.open_with_options(path, OpenOptions::default().read(true))
    }

    /// Open a file with the `write` and `create` options
    ///
    /// Equivalent to [std::fs::File::create]
    fn create(&self, path: &Utf8Path) -> io::Result<Box<dyn File>> {
        self.open_with_options(
            path,
            OpenOptions::default()
                .write(true)
                .create(true)
                .truncate(true),
        )
    }

    /// Opens a file with the `read`, `write` and `create_new` options
    ///
    /// Equivalent to [std::fs::File::create_new]
    fn create_new(&self, path: &Utf8Path) -> io::Result<Box<dyn File>> {
        self.open_with_options(
            path,
            OpenOptions::default()
                .read(true)
                .write(true)
                .create_new(true),
        )
    }
}

impl<T: FileSystem + ?Sized> FileSystemExt for T {}

type BoxedTraversal<'fs, 'scope> = Box<dyn FnOnce(&dyn TraversalScope<'scope>) + Send + 'fs>;

pub trait TraversalScope<'scope> {
    /// Walks `path` and collects every file the context accepts with
    /// [TraversalContext::store_path].
    ///
    /// Directories are walked recursively, and only entries accepted by
    /// [TraversalContext::can_handle_with_kind] are stored or descended into. When several logical
    /// paths lead to the same physical file, for example through symbolic links, only one of them
    /// is stored. A path spelled exactly like the physical file is stored as soon as it is found.
    /// Any other path is stored when the traversal ends, once all the paths to the file are known.
    fn evaluate(&self, context: &'scope dyn TraversalContext, path: Utf8PathBuf);

    /// Walks `path` like [TraversalScope::evaluate], but hands every selected file to
    /// [TraversalContext::handle_path] instead of storing it.
    ///
    /// The order and the threads that files are handled on depend on the file system. The OS
    /// file system handles each file in parallel with the rest of the walk, so processing starts
    /// before the walk ends.
    fn evaluate_and_handle(&self, context: &'scope dyn TraversalContext, path: Utf8PathBuf);

    /// Spawn a new filesystem read task.
    ///
    /// It's assumed that the provided already exist and was already evaluated via [TraversalContext::can_handle].
    ///
    /// This method will call [TraversalContext::handle_path].
    fn handle(&self, context: &'scope dyn TraversalContext, path: BiomePath);
}

pub trait TraversalContext: Sync {
    /// Provides the traversal scope with an instance of [PathInterner], used
    /// to emit diagnostics for IO errors that may happen in the traversal process
    fn interner(&self) -> &PathInterner;

    /// Called by the traversal process to emit an error diagnostic associated
    /// with a particular file ID when an IO error happens
    fn push_diagnostic(&self, error: Error);

    /// Checks if the traversal context can handle a particular path, used as
    /// an optimization to bail out of scheduling a file handler if it wouldn't
    /// be able to process the file anyway.
    fn can_handle(&self, _path: &BiomePath) -> bool {
        true
    }

    /// Checks whether the traversal context can handle a path with the given entry kind.
    ///
    /// `ancestors_checked` is `true` when the traversal reached `path` by descending from a
    /// directory this method accepted. Every directory between the traversal input and `path`
    /// was then accepted by this method too, so the context can skip checking them again. It is
    /// `false` for traversal inputs, and for traversals that don't check directories before
    /// descending into them.
    ///
    /// The default preserves the behavior of implementations that only inspect the path.
    fn can_handle_with_kind(
        &self,
        path: &BiomePath,
        _kind: PathKind,
        _ancestors_checked: bool,
    ) -> bool {
        self.can_handle(path)
    }

    /// Processes a file selected by [TraversalScope::evaluate_and_handle] or passed to
    /// [TraversalScope::handle].
    fn handle_path(&self, path: BiomePath);

    /// Stores a file selected by [TraversalScope::evaluate], and each accepted directory when
    /// [Self::should_store_dirs] returns `true`.
    fn store_path(&self, path: BiomePath);

    /// Returns the paths that should be handled
    fn evaluated_paths(&self) -> HashSetRef<'_, BiomePath, RandomState, LocalGuard<'_>>;

    /// Returns whether directories are stored and returned by
    /// `Self::evaluated_paths()`.
    fn should_store_dirs(&self) -> bool {
        false
    }
}

/// Identifies a traversal context while a traversal is running.
///
/// The identifier is the address of the context. Contexts that are alive at the same time and
/// aren't zero-sized have distinct addresses, so a traversal can keep per-context state, such as
/// the owner of each physical file, without borrowing the contexts.
pub(crate) fn context_id(context: &dyn TraversalContext) -> usize {
    std::ptr::from_ref(context).cast::<()>().addr()
}

impl<T> FileSystem for Arc<T>
where
    T: FileSystem + Send,
{
    fn open_with_options(
        &self,
        path: &Utf8Path,
        options: OpenOptions,
    ) -> io::Result<Box<dyn File>> {
        T::open_with_options(self, path, options)
    }

    fn traversal<'scope>(&'scope self, func: BoxedTraversal<'_, 'scope>) {
        T::traversal(self, func)
    }

    fn working_directory(&self) -> Option<Utf8PathBuf> {
        T::working_directory(self)
    }

    fn path_exists(&self, path: &Utf8Path) -> bool {
        T::path_exists(self, path)
    }

    fn path_is_file(&self, path: &Utf8Path) -> bool {
        T::path_is_file(self, path)
    }

    fn path_is_dir(&self, path: &Utf8Path) -> bool {
        T::path_is_dir(self, path)
    }

    fn path_is_symlink(&self, path: &Utf8Path) -> bool {
        T::path_is_symlink(self, path)
    }

    fn path_kind(&self, path: &Utf8Path) -> Result<PathKind, FileSystemDiagnostic> {
        T::path_kind(self, path)
    }

    fn symlink_path_kind(&self, path: &Utf8Path) -> Result<PathKind, FileSystemDiagnostic> {
        T::symlink_path_kind(self, path)
    }

    fn read_dir_entries(
        &self,
        path: &Utf8Path,
        visit: &mut DirEntryVisitor<'_>,
    ) -> Option<io::Result<()>> {
        T::read_dir_entries(self, path, visit)
    }

    fn get_changed_files(&self, base: &str) -> io::Result<Vec<String>> {
        T::get_changed_files(self, base)
    }

    fn get_staged_files(&self) -> io::Result<Vec<String>> {
        T::get_staged_files(self)
    }

    fn read_link(&self, path: &Utf8Path) -> io::Result<Utf8PathBuf> {
        T::read_link(self, path)
    }
}

#[derive(Debug, Deserialize, Serialize)]
pub struct FileSystemDiagnostic {
    pub severity: Severity,
    pub path: String,
    pub error_kind: FsErrorKind,

    #[serde(skip)]
    pub source: Option<Error>,
}

impl Diagnostic for FileSystemDiagnostic {
    fn category(&self) -> Option<&'static Category> {
        Some(self.error_kind.category())
    }

    fn severity(&self) -> Severity {
        self.severity
    }

    fn description(&self, fmt: &mut Formatter<'_>) -> fmt::Result {
        Display::fmt(&self.error_kind, fmt)
    }

    fn message(&self, fmt: &mut console::fmt::Formatter<'_>) -> io::Result<()> {
        console::fmt::Display::fmt(&self.error_kind, fmt)
    }

    fn advices(&self, visitor: &mut dyn Visit) -> io::Result<()> {
        self.error_kind.record(visitor)
    }

    fn location(&self) -> Location<'_> {
        Location::builder().resource(&self.path).build()
    }

    fn source(&self) -> Option<&dyn Diagnostic> {
        self.source.as_deref()
    }
}

impl Display for FileSystemDiagnostic {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        Diagnostic::description(self, f)
    }
}

impl FileSystemDiagnostic {
    pub fn non_utf8_path(path: &Path) -> Self {
        Self {
            severity: Severity::Error,
            path: path.display().to_string(),
            error_kind: FsErrorKind::NonUtf8Path,
            source: None,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub enum FsErrorKind {
    /// File cannot be read.
    CantReadFile,
    /// Unknown file type
    UnknownFileType,
    /// Dereferenced (broken) symbolic link
    DereferencedSymlink,
    /// Too deeply nested symbolic link expansion
    DeeplyNestedSymlinkExpansion,
    /// Invalid UTF-8 characters in path.
    NonUtf8Path,
}

impl FsErrorKind {
    fn category(&self) -> &'static Category {
        match self {
            Self::CantReadFile => category!("fs/cantRead"),
            Self::UnknownFileType => category!("fs/unknownFileType"),
            Self::DereferencedSymlink => category!("fs/dereferencedSymlink"),
            Self::DeeplyNestedSymlinkExpansion => {
                category!("fs/deeplyNestedSymlinkExpansion")
            }
            Self::NonUtf8Path => category!("fs/nonUtf8Path"),
        }
    }
}

impl console::fmt::Display for FsErrorKind {
    fn fmt(&self, fmt: &mut console::fmt::Formatter) -> io::Result<()> {
        match self {
            Self::CantReadFile => fmt.write_str("Cannot read file."),
            Self::UnknownFileType => fmt.write_str("Unknown file type."),
            Self::DereferencedSymlink => fmt.write_str("Dereferenced symlink."),
            Self::DeeplyNestedSymlinkExpansion => fmt.write_str("Deeply nested symlink expansion."),
            Self::NonUtf8Path => fmt.write_str("Invalid UTF-8 characters in path."),
        }
    }
}

impl std::fmt::Display for FsErrorKind {
    fn fmt(&self, fmt: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::CantReadFile => fmt.write_str("Cannot read file."),
            Self::UnknownFileType => write!(fmt, "Unknown file type."),
            Self::DereferencedSymlink => write!(fmt, "Dereferenced symlink."),
            Self::DeeplyNestedSymlinkExpansion => {
                write!(fmt, "Deeply nested symlink expansion.")
            }
            Self::NonUtf8Path => write!(fmt, "Invalid UTF-8 characters in path."),
        }
    }
}

impl Advices for FsErrorKind {
    fn record(&self, visitor: &mut dyn Visit) -> io::Result<()> {
        match self {
			Self::CantReadFile => visitor.record_log(
		        LogCategory::Error,
			    &"Biome can't read the following file, maybe for permissions reasons or it doesn't exist."
			),
            Self::UnknownFileType => visitor.record_log(
                LogCategory::Info,
                &"Biome encountered a file system entry that's neither a file, directory or symbolic link",
            ),
            Self::DereferencedSymlink => visitor.record_log(
                LogCategory::Info,
                &"Biome encountered a file system entry that is a broken symbolic link.",
            ),
            Self::DeeplyNestedSymlinkExpansion => visitor.record_log(
                LogCategory::Error,
                &"Biome encountered a file system entry with too many nested symbolic links, possibly forming an infinite cycle.",
            ),
            Self::NonUtf8Path => visitor.record_log(
                LogCategory::Error,
                &"Biome encountered a path with invalid UTF-8 characters."
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fs_error_kind_categories() {
        assert_eq!(
            FsErrorKind::CantReadFile.category(),
            category!("fs/cantRead")
        );
        assert_eq!(
            FsErrorKind::UnknownFileType.category(),
            category!("fs/unknownFileType")
        );
        assert_eq!(
            FsErrorKind::DereferencedSymlink.category(),
            category!("fs/dereferencedSymlink")
        );
        assert_eq!(
            FsErrorKind::DeeplyNestedSymlinkExpansion.category(),
            category!("fs/deeplyNestedSymlinkExpansion")
        );
        assert_eq!(
            FsErrorKind::NonUtf8Path.category(),
            category!("fs/nonUtf8Path")
        );
    }
}
