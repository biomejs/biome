use biome_console::{ConsoleExt, EnvConsole, markup};
use biome_diagnostics::{Diagnostic, DiagnosticExt, Error, PrintDiagnostic, SharedSourceCode};
use biome_rowan::{TextRange, TextSize};

/// A diagnostic that knows where it is in the file, but doesn't store the
/// file's text. The text is attached later with `with_file_source_code`.
#[derive(Debug, Diagnostic)]
#[diagnostic(
    category = "lint/suspicious/noDuplicateObjectKeys",
    message = "This key is a duplicate."
)]
struct DuplicateKeyDiagnostic {
    #[location(span)]
    span: TextRange,
}

pub fn main() {
    const SOURCE: &str = r#"{ "a": 1, "a": 2, "a": 3, "a": 4 }"#;

    let spans = [11, 19, 27].map(|start| TextRange::at(TextSize::from(start), TextSize::from(3)));

    // Passing a string copies it into every diagnostic.
    let copied: Vec<Error> = spans
        .iter()
        .map(|span| {
            DuplicateKeyDiagnostic { span: *span }
                .with_file_path("copied.json")
                .with_file_source_code(SOURCE)
        })
        .collect();

    // Passing a `SharedSourceCode` stores the text once, and every diagnostic
    // shares it.
    let source = SharedSourceCode::new(SOURCE);
    let shared: Vec<Error> = spans
        .iter()
        .map(|span| {
            DuplicateKeyDiagnostic { span: *span }
                .with_file_path("shared.json")
                .with_file_source_code(&source)
        })
        .collect();

    let text_of = |diagnostic: &Error| diagnostic.location().source_code.unwrap().text.as_ptr();
    assert_ne!(text_of(&copied[0]), text_of(&copied[1]));
    assert!(shared.iter().all(|d| text_of(d) == text_of(&shared[0])));

    for diagnostic in copied.iter().chain(&shared) {
        EnvConsole::default().error(markup!({ PrintDiagnostic::simple(diagnostic) }));
    }
}
