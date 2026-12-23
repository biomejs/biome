use biome_diagnostics::{
    Category, Diagnostic, DiagnosticExt, DiagnosticTags, Error, IoError, StdError, category,
};
use std::io;

#[derive(Debug, Diagnostic)]
#[diagnostic(category = "internalError/panic", tags(INTERNAL))]
pub(super) struct PanicDiagnostic {
    #[description]
    #[message]
    pub(super) message: String,
}

#[derive(Debug, Diagnostic)]
#[diagnostic(
    category = "fs/missingHandler",
    message = "Biome doesn't know how to process this file",
    severity = Warning,
    tags(VERBOSE)
)]
pub(super) struct UnhandledDiagnostic;

#[derive(Debug, Diagnostic)]
#[diagnostic(
    category = "parse",
    message = "Skipped file with syntax errors",
    severity = Information,
)]
pub(super) struct SkippedDiagnostic;

pub(super) trait ResultExt {
    type Result;
    fn with_file_path_and_code(
        self,
        file_path: String,
        code: &'static Category,
    ) -> Result<Self::Result, Error>;

    fn with_file_path_and_code_and_tags(
        self,
        file_path: String,
        code: &'static Category,
        tags: DiagnosticTags,
    ) -> Result<Self::Result, Error>;
}

impl<T, E> ResultExt for Result<T, E>
where
    E: std::error::Error + Send + Sync + 'static,
{
    type Result = T;

    fn with_file_path_and_code_and_tags(
        self,
        file_path: String,
        code: &'static Category,
        diagnostic_tags: DiagnosticTags,
    ) -> Result<Self::Result, Error> {
        self.map_err(move |err| {
            StdError::from(err)
                .with_category(code)
                .with_file_path(file_path)
                .with_tags(diagnostic_tags)
        })
    }

    fn with_file_path_and_code(
        self,
        file_path: String,
        code: &'static Category,
    ) -> Result<Self::Result, Error> {
        self.map_err(move |err| {
            StdError::from(err)
                .with_category(code)
                .with_file_path(file_path)
        })
    }
}

/// Extension trait for turning [io::Error] into [Error]
pub(super) trait ResultIoExt: ResultExt {
    fn with_file_path(self, file_path: String) -> Result<Self::Result, Error>;
}

impl<T> ResultIoExt for io::Result<T> {
    fn with_file_path(self, file_path: String) -> Result<Self::Result, Error> {
        self.map_err(|error| {
            IoError::from(error)
                .with_category(category!("fs/io"))
                .with_file_path(file_path)
                .with_tags(DiagnosticTags::INTERNAL)
        })
    }
}
