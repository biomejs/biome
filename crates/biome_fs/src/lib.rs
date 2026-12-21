#![deny(clippy::use_self)]

mod fs;
mod interner;
mod path;
mod utils;

pub use fs::{
    AutoSearchResult, ConfigName, ErrorEntry, EvaluationMode, File, FileSystem,
    FileSystemDiagnostic, FileSystemExt, FsErrorKind, ManifestName, MemoryFileSystem, OpenOptions,
    OsFileSystem, PathKind, TemporaryFs, TraversalContext, TraversalScope,
};
pub use interner::{PathInterner, PathInternerSet};
pub use path::{BiomePath, FileRole, PathRelation, is_node_modules_path};
pub use utils::*;
