use crate::check_reformat::{ReformatError, check_reformat};
use crate::snapshot_builder::{SnapshotBuilder, SnapshotOutput};
use crate::utils::{PrettierDiff, get_prettier_diff, strip_prettier_placeholders};
use biome_formatter::rowan::Printed;
use biome_formatter::{
    FormatLanguage, FormatOptions, FormatResult, Formatted, SourceMapGeneration, format_range,
};
use biome_parser::AnyParse;
use biome_rowan::{SyntaxNode, TextRange, TextSize};
use camino::Utf8Path;
use std::sync::OnceLock;
use std::{fmt, fs::read_to_string, ops::Range};

const PRETTIER_IGNORE: &str = "prettier-ignore";
const BIOME_IGNORE: &str = "biome-ignore format: prettier ignore";

pub struct PrettierTestFile<'a> {
    input_file: &'static Utf8Path,
    root_path: &'a Utf8Path,

    input_code: String,
    parse_input: String,

    range_start_index: Option<usize>,
    range_end_index: Option<usize>,
}

impl<'a> PrettierTestFile<'a> {
    pub fn new(input: &'static str, root_path: &'a Utf8Path) -> Self {
        let input_file = Utf8Path::new(input);

        assert!(
            input_file.is_file(),
            "The input '{input_file}' must exist and be a file.",
        );

        let mut input_code = read_to_string(input_file)
            .unwrap_or_else(|err| panic!("failed to read {input_file:?}: {err:?}"));

        let (_, range_start_index, range_end_index) = strip_prettier_placeholders(&mut input_code);
        let parse_input = input_code.replace(PRETTIER_IGNORE, BIOME_IGNORE);

        PrettierTestFile {
            input_file,
            root_path,

            input_code,
            parse_input,

            range_start_index,
            range_end_index,
        }
    }

    fn range(&self) -> (Option<usize>, Option<usize>) {
        (self.range_start_index, self.range_end_index)
    }

    pub fn input_file(&self) -> &Utf8Path {
        self.input_file
    }

    pub fn parse_input(&self) -> &str {
        self.parse_input.as_str()
    }

    pub fn file_name(&self) -> &str {
        self.input_file
            .file_name()
            .expect("failed to get file name")
    }

    pub fn file_extension(&self) -> &str {
        self.input_file
            .extension()
            .expect("failed to get file extension")
    }

    pub fn relative_file_name(&self) -> String {
        self.input_file
            .strip_prefix(self.root_path)
            .unwrap_or_else(|_| {
                panic!(
                    "failed to strip prefix {:?} from {:?}",
                    self.root_path, self.input_file
                )
            })
            .as_str()
            .replace('\\', "/")
    }

    pub fn root_path(&self) -> &Utf8Path {
        self.root_path
    }
}

fn load_ignored_tests(root_path: &Utf8Path) -> &'static [String] {
    static CACHE: OnceLock<Vec<String>> = OnceLock::new();
    CACHE.get_or_init(|| {
        let path = root_path.join("../prettier_ignored_tests");
        match std::fs::read_to_string(&path) {
            Ok(content) => content
                .lines()
                .map(str::trim)
                .filter(|line| !line.is_empty() && !line.starts_with('#'))
                .map(String::from)
                .collect(),
            Err(_) => Vec::new(),
        }
    })
}

type DocumentFormatter<'a> = dyn Fn(&str) -> Result<Printed, String> + 'a;

pub struct PrettierSnapshot<'a, L> {
    test_file: PrettierTestFile<'a>,
    format_language: L,
    document_formatter: Option<Box<DocumentFormatter<'a>>>,
}

enum FormatAttempt {
    Formatted(String),
    Failed(PrettierSnapshotError),
}

#[derive(Debug)]
enum PrettierSnapshotError {
    Format(String),
    Reformat(ReformatError),
}

impl fmt::Display for PrettierSnapshotError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Format(message) => write!(f, "format: {message}"),
            Self::Reformat(error) => write!(f, "{error}"),
        }
    }
}

impl<'a, L: FormatLanguage + Clone> PrettierSnapshot<'a, L>
where
    L::SyntaxLanguage: 'static,
{
    pub fn new(test_file: PrettierTestFile<'a>, format_language: L) -> Self {
        Self {
            test_file,
            format_language,
            document_formatter: None,
        }
    }

    /// Supplies document-level formatting for fixtures with embedded languages.
    pub fn with_document_formatter(
        mut self,
        format: impl Fn(&str) -> Result<Printed, String> + 'a,
    ) -> Self {
        self.document_formatter = Some(Box::new(format));
        self
    }

    fn format_for_snapshot(
        &self,
        parsed: &AnyParse,
        parse: impl FnOnce(&str) -> AnyParse,
    ) -> Option<FormatAttempt> {
        let syntax = parsed.syntax();
        let printed = match self.run_formatter(&syntax) {
            Some(Ok(printed)) => printed,
            Some(Err(error)) => return Some(FormatAttempt::Failed(error)),
            None => return None,
        };

        let formatted = match self.finish_formatted_output(parsed, &syntax, printed, parse) {
            Ok(formatted) => formatted,
            Err(error) => return Some(FormatAttempt::Failed(error)),
        };

        Some(FormatAttempt::Formatted(
            formatted.replace(BIOME_IGNORE, PRETTIER_IGNORE),
        ))
    }

    fn run_formatter(
        &self,
        syntax: &SyntaxNode<L::SyntaxLanguage>,
    ) -> Option<Result<Printed, PrettierSnapshotError>> {
        let range = match self.test_file.range() {
            (Some(start), Some(end)) => {
                // Skip reversed range tests because TextRange cannot represent them.
                if end < start {
                    return None;
                }

                Some(TextRange::new(
                    TextSize::try_from(start).unwrap(),
                    TextSize::try_from(end).unwrap(),
                ))
            }
            _ => None,
        };

        Some(match range {
            Some(range) => format_range(syntax, range, self.format_language.clone())
                .map_err(|err| PrettierSnapshotError::Format(err.to_string())),
            None => match &self.document_formatter {
                Some(format_document) => format_document(self.test_file.parse_input())
                    .map_err(PrettierSnapshotError::Format),
                None => self
                    .format_node(syntax)
                    .map_err(|err| PrettierSnapshotError::Format(err.to_string()))
                    .and_then(|formatted| {
                        formatted
                            .print()
                            .map_err(|err| PrettierSnapshotError::Format(err.to_string()))
                    }),
            },
        })
    }

    fn format_node(
        &self,
        syntax: &SyntaxNode<L::SyntaxLanguage>,
    ) -> FormatResult<Formatted<L::Context>> {
        biome_formatter::format_node_with_source_map_generation(
            syntax,
            self.format_language.clone(),
            false,
            SourceMapGeneration::Enabled,
        )
    }

    fn finish_formatted_output(
        &self,
        parsed: &AnyParse,
        syntax: &SyntaxNode<L::SyntaxLanguage>,
        printed: Printed,
        parse: impl FnOnce(&str) -> AnyParse,
    ) -> Result<String, PrettierSnapshotError> {
        match self.test_file.range() {
            (Some(_), Some(_)) => Ok(self.apply_range_format(printed)),
            _ => self.finish_file_format(parsed, syntax, printed, parse),
        }
    }

    fn apply_range_format(&self, printed: Printed) -> String {
        let range = printed
            .range()
            .expect("the result of format_range should have a range");

        let formatted = printed.as_code();
        let mut output_code = self.test_file.parse_input.clone();
        output_code.replace_range(Range::<usize>::from(range), formatted);
        output_code
    }

    fn finish_file_format(
        &self,
        parsed: &AnyParse,
        syntax: &SyntaxNode<L::SyntaxLanguage>,
        printed: Printed,
        parse: impl FnOnce(&str) -> AnyParse,
    ) -> Result<String, PrettierSnapshotError> {
        let formatted = printed.into_code();

        if !parsed.has_errors() {
            self.verify_reformat(syntax, &formatted, parse)?;
        }

        Ok(formatted)
    }

    fn verify_reformat(
        &self,
        syntax: &SyntaxNode<L::SyntaxLanguage>,
        formatted: &str,
        parse: impl FnOnce(&str) -> AnyParse,
    ) -> Result<(), PrettierSnapshotError> {
        if let Some(format_document) = &self.document_formatter {
            let printed = format_document(formatted).map_err(PrettierSnapshotError::Format)?;
            return Self::verify_embedded_reformat(&printed, formatted);
        }

        check_reformat(
            syntax,
            formatted,
            self.test_file.file_name(),
            parse,
            |node| self.format_node(node),
        )
        .map_err(PrettierSnapshotError::Reformat)
    }

    /// The embed-aware counterpart of [`check_reformat`]. The IR of a document
    /// holding embedded snippets is assembled by the workspace rather than by a
    /// single formatter, so there is no second IR to diff against; the printed
    /// output is all there is to compare.
    fn verify_embedded_reformat(
        printed: &Printed,
        formatted: &str,
    ) -> Result<(), PrettierSnapshotError> {
        if printed.as_code() == formatted {
            return Ok(());
        }

        let mut output_diff = Vec::new();
        similar::TextDiff::from_lines(printed.as_code(), formatted)
            .unified_diff()
            .header("re-formatted", "formatted")
            .to_writer(&mut output_diff)
            .expect("writing a diff to a buffer cannot fail");

        Err(PrettierSnapshotError::Reformat(
            ReformatError::OutputMismatch {
                output_diff: String::from_utf8(output_diff)
                    .expect("the diff of two strings is utf8"),
                ir_diff: None,
            },
        ))
    }

    pub fn test(self, parse: impl Fn(&str) -> AnyParse) {
        let relative_file_name = self.test_file().relative_file_name();
        let ignored = load_ignored_tests(self.test_file().root_path());
        if ignored
            .iter()
            .any(|pattern| relative_file_name.starts_with(pattern.as_str()))
        {
            self.cleanup_snapshots();
            return;
        }

        let parsed = parse(self.test_file().parse_input());
        let attempt = match self.format_for_snapshot(&parsed, parse) {
            Some(attempt) => attempt,
            None => return,
        };

        let input_file = self.test_file().input_file();

        match attempt {
            FormatAttempt::Formatted(formatted) => {
                let prettier_diff = get_prettier_diff(input_file, &relative_file_name, &formatted);
                let prettier_diff = match prettier_diff {
                    PrettierDiff::Diff(prettier_diff) => prettier_diff,
                    PrettierDiff::Same => return,
                };

                let mut builder = SnapshotBuilder::new(input_file)
                    .with_input(&self.test_file().input_code)
                    .with_prettier_diff(&prettier_diff)
                    .with_output(SnapshotOutput::new(&formatted))
                    .with_errors(&parsed, &self.test_file().parse_input);

                let max_width = self.format_language.options().line_width().value() as usize;
                builder = builder.with_lines_exceeding_max_width(&formatted, max_width);

                builder.finish(&relative_file_name);
            }
            FormatAttempt::Failed(error) => {
                SnapshotBuilder::new(input_file)
                    .with_input(&self.test_file().input_code)
                    .with_errors(&parsed, &self.test_file().parse_input)
                    .with_error(&error.to_string())
                    .finish(&relative_file_name);
            }
        }
    }

    fn cleanup_snapshots(&self) {
        let input_file = self.test_file().input_file();
        if let Some(ext) = input_file.extension() {
            for suffix in ["snap", "snap.new", "prettier-snap"] {
                let path = input_file.with_extension(format!("{ext}.{suffix}"));
                if path.exists() {
                    std::fs::remove_file(path).ok();
                }
            }
        }
    }

    fn test_file(&self) -> &PrettierTestFile<'_> {
        &self.test_file
    }
}
