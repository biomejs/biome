use biome_diagnostics::{Advices, Diagnostic, Error, Visit};
use biome_text_edit::TextEdit;
use std::io;

#[derive(Debug, Diagnostic)]
#[diagnostic(
    category = "format",
    message = "File content differs from formatting output",
    severity = Error
)]
pub(crate) struct CIFormatDiffDiagnostic {
    #[advice]
    pub(crate) diff: ContentDiffAdvice,
}

#[derive(Debug, Diagnostic)]
#[diagnostic(
    category = "format",
    severity = Error,
    message = "Formatter would have printed the following content:"
)]
pub(crate) struct FormatDiffDiagnostic {
    #[advice]
    pub(crate) diff: ContentDiffAdvice,
}

#[derive(Debug, Diagnostic)]
#[diagnostic(
	category = "migrate",
	severity = Information,
	message = "Configuration file can be updated."
)]
pub(crate) struct MigrateDiffDiagnostic {
    #[location(resource)]
    pub(crate) file_name: String,
    #[advice]
    pub(crate) diff: ContentDiffAdvice,
}

#[derive(Debug)]
pub(crate) struct ContentDiffAdvice {
    pub(crate) old: String,
    pub(crate) new: String,
}

impl Advices for ContentDiffAdvice {
    fn record(&self, visitor: &mut dyn Visit) -> io::Result<()> {
        let diff = TextEdit::from_unicode_words(self.old.as_str(), self.new.as_str());
        visitor.record_diff(&diff)
    }
}

#[derive(Debug, Diagnostic)]
#[diagnostic(
    category = "search",
    severity = Information,
    message = "Found a match of the search pattern."
)]
pub(crate) struct SearchDiagnostic;

#[derive(Debug, Diagnostic)]
#[diagnostic(
    category = "internalError/fs",
    severity = Warning,
    message = "Failed to watch file or folder for changes."
)]
pub struct WatcherDiagnostic {
    #[source]
    pub(crate) source: Option<Error>,
}
