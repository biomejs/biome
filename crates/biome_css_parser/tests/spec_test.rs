use biome_configuration::Configuration;
use biome_console::fmt::{Formatter, Termcolor};
use biome_console::markup;
use biome_css_parser::{CssModulesKind, CssParserOptions, parse_css_with_metavariables};
use biome_deserialize::json::deserialize_from_str;
use biome_diagnostics::DiagnosticExt;
use biome_diagnostics::display::PrintDiagnostic;
use biome_diagnostics::{print_diagnostic_to_string, termcolor};
use biome_fs::BiomePath;
use biome_languages::CssFileSource;
use biome_languages::css::CssEmbeddingKind;
use biome_rowan::{SyntaxKind, TextRange, TextSize};
use biome_service::settings::Settings;
use biome_test_utils::{
    grit_metavariable_ranges, has_bogus_nodes_or_empty_slots,
    validate_borrowed_tokens_with_comments, validate_eof_token, validate_text_trimmed_ranges,
};
use camino::Utf8Path;
use std::fmt::Write;
use std::fs;
use std::path::Path;

/// Valid CSS fixtures that Sass itself rejects, because they use syntax that Sass
/// gives another meaning, such as `@function`, `@for`, `#{`, and `not`.
const CSS_REJECTED_BY_SASS: &[&str] = &[
    "at_rule_function.css",
    "interpolated-at-rule-name-controls.css",
    "parity-core-list-operands.css",
    "scss-named-at-rules-unknown.css",
];

#[derive(Copy, Clone)]
pub enum ExpectedOutcome {
    Pass,
    Fail,
    Undefined,
}

pub fn run(test_case: &str, _snapshot_name: &str, test_directory: &str, outcome_str: &str) {
    let outcome = match outcome_str {
        "ok" => ExpectedOutcome::Pass,
        "error" => ExpectedOutcome::Fail,
        "undefined" => ExpectedOutcome::Undefined,
        _ => panic!("Invalid expected outcome {outcome_str}"),
    };

    let test_case_path = Path::new(test_case);

    let file_name = test_case_path
        .file_name()
        .expect("Expected test to have a file name")
        .to_str()
        .expect("File name to be valid UTF8");
    let extension = test_case_path
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or_default();

    let content = fs::read_to_string(test_case_path)
        .expect("Expected test path to be a readable file in UTF8 encoding");

    let mut options = CssParserOptions::default();

    let mut css_modules_enabled = false;
    let mut css_modules_kind = CssModulesKind::Classic;
    let options_path = Utf8Path::new(test_directory).join("options.json");

    if options_path.exists() {
        let mut options_path = BiomePath::new(&options_path);

        let mut settings = Settings::default();
        // SAFETY: we checked its existence already, we assume we have rights to read it
        let (test_options, diagnostics) =
            deserialize_from_str::<Configuration>(options_path.get_buffer_from_file().as_str())
                .consume();

        settings
            .merge_with_configuration(test_options.unwrap_or_default(), None, vec![])
            .unwrap();

        let settings = settings.languages.css.parser;
        css_modules_enabled = settings.css_modules_enabled();

        if settings.allow_wrong_line_comments() {
            options = options.allow_wrong_line_comments();
        }

        if settings.tailwind_directives_enabled() {
            options = options.allow_tailwind_directives();
        }

        if settings.css_modules_enabled()
            && file_name.contains(".vue.")
            && file_name.ends_with(".css")
        {
            css_modules_kind = CssModulesKind::Vue;
        }

        if !diagnostics.is_empty() {
            for diagnostic in diagnostics {
                println!("{:?}", print_diagnostic_to_string(&diagnostic));
            }

            panic!("Configuration is invalid");
        }
    }

    let mut source_type = if extension == "scss" {
        CssFileSource::scss()
    } else {
        CssFileSource::css()
    };

    if file_name.ends_with(".styled.css") {
        source_type = source_type.with_embedding_kind(CssEmbeddingKind::Styled);
    } else if file_name.ends_with(".style-attribute.css") {
        source_type = source_type.with_embedding_kind(CssEmbeddingKind::HtmlStyleAttribute);
    }

    if css_modules_enabled {
        if css_modules_kind == CssModulesKind::Vue {
            options.css_modules = CssModulesKind::Vue;
        } else {
            options = options.allow_css_modules();
        }
    }

    let metavariables = if test_case.contains("grit_metavariable") {
        grit_metavariable_ranges(&content)
    } else if file_name.ends_with(".styled.css") {
        template_interpolation_ranges(&content)
    } else {
        Vec::new()
    };
    let parsed = parse_css_with_metavariables(&content, source_type, options, &metavariables);

    if matches!(outcome, ExpectedOutcome::Pass)
        && extension == "css"
        && !CSS_REJECTED_BY_SASS.contains(&file_name)
    {
        let scss_source =
            CssFileSource::scss().with_embedding_kind(*source_type.as_embedding_kind());
        let scss = parse_css_with_metavariables(&content, scss_source, options, &metavariables);
        assert!(
            !scss.has_errors(),
            "Valid CSS must also parse as SCSS, but parsing {file_name} as SCSS reported:\n{:#?}",
            scss.diagnostics()
        );
    }
    validate_eof_token(parsed.syntax());
    validate_text_trimmed_ranges(&parsed.syntax());
    validate_borrowed_tokens_with_comments(&parsed.syntax());

    let formatted_ast = format!("{:#?}", parsed.tree());

    let mut snapshot = String::new();
    writeln!(snapshot, "\n## Input\n\n```css\n{content}\n```\n\n").unwrap();

    writeln!(
        snapshot,
        r#"## AST

```
{formatted_ast}
```

## CST

```
{:#?}
```
"#,
        parsed.syntax()
    )
    .unwrap();

    let diagnostics = parsed.diagnostics();
    if !diagnostics.is_empty() {
        let mut diagnostics_buffer = termcolor::Buffer::no_color();

        let termcolor = &mut Termcolor(&mut diagnostics_buffer);
        let mut formatter = Formatter::new(termcolor);

        for diagnostic in diagnostics {
            let error = diagnostic
                .clone()
                .with_file_path(file_name)
                .with_file_source_code(&content);

            formatter
                .write_markup(markup! {
                    {PrintDiagnostic::verbose(&error)}
                })
                .expect("failed to emit diagnostic");
        }

        let formatted_diagnostics =
            std::str::from_utf8(diagnostics_buffer.as_slice()).expect("non utf8 in error buffer");

        if matches!(outcome, ExpectedOutcome::Pass) {
            panic!(
                "Expected no errors to be present in a test case that is expected to pass but the following diagnostics are present:\n{formatted_diagnostics}"
            )
        }

        writeln!(snapshot, "## Diagnostics\n\n```").unwrap();
        snapshot.write_str(formatted_diagnostics).unwrap();

        writeln!(snapshot, "```\n").unwrap();
    }

    match outcome {
        ExpectedOutcome::Pass => {
            let missing_required = formatted_ast.contains("missing (required)");
            if missing_required
                || parsed
                    .syntax()
                    .descendants()
                    .any(|node| node.kind().is_bogus())
            {
                panic!(
                    "Parsed tree of a 'OK' test case should not contain any missing required children or bogus nodes: \n {formatted_ast:#?} \n\n {formatted_ast}"
                );
            }

            let syntax = parsed.syntax();
            if has_bogus_nodes_or_empty_slots(&syntax) {
                panic!("modified tree has bogus nodes or empty slots:\n{syntax:#?} \n\n {syntax}")
            }
        }
        ExpectedOutcome::Fail if parsed.diagnostics().is_empty() => {
            panic!("Failing test must have diagnostics");
        }
        _ => {}
    }

    insta::with_settings!({
        prepend_module_to_snapshot => false,
        snapshot_path => &test_directory,
    }, {
        insta::assert_snapshot!(file_name, snapshot);
    });
}

/// Returns the ranges of the template interpolations in a styled fixture, such
/// as `${props.color}`.
fn template_interpolation_ranges(source: &str) -> Vec<TextRange> {
    let mut ranges = Vec::new();
    let mut position = 0;
    while let Some(offset) = source[position..].find("${") {
        let start = position + offset;
        let mut depth = 0usize;
        let end = source[start..]
            .char_indices()
            .find_map(|(index, chr)| {
                match chr {
                    '{' => depth += 1,
                    '}' => {
                        depth -= 1;
                        if depth == 0 {
                            return Some(start + index + 1);
                        }
                    }
                    _ => {}
                }
                None
            })
            .unwrap_or(source.len());

        ranges.push(TextRange::new(
            TextSize::from(start as u32),
            TextSize::from(end as u32),
        ));
        position = end;
    }

    ranges
}
