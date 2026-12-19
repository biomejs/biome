use biome_configuration::Configuration;
use biome_console::fmt::{Formatter, Termcolor};
use biome_console::markup;
use biome_deserialize::json::deserialize_from_str;
use biome_diagnostics::DiagnosticExt;
use biome_diagnostics::display::PrintDiagnostic;
use biome_diagnostics::{print_diagnostic_to_string, termcolor};
use biome_fs::BiomePath;
use biome_js_parser::{JsParserOptions, parse, parse_with_metavariables};
use biome_languages::JsFileSource;
use biome_languages::javascript::{
    JsEmbeddingKind, MdxEmbeddingKind, SvelteEmbeddingKind, SvelteFileKind,
};
use biome_rowan::SyntaxKind;
use biome_service::settings::Settings;
use biome_test_utils::{
    grit_metavariable_ranges, has_bogus_nodes_or_empty_slots,
    validate_borrowed_tokens_with_comments, validate_eof_token, validate_text_trimmed_ranges,
};
use camino::Utf8Path;
use std::fmt::Write;
use std::fs;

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

    let test_case_path = Utf8Path::new(test_case);

    let file_name = test_case_path
        .file_name()
        .expect("File name to be valid UTF8");

    let content = fs::read_to_string(test_case_path)
        .expect("Expected test path to be a readable file in UTF8 encoding");

    let mut options = JsParserOptions::default();

    let options_path = Utf8Path::new(test_case_path).with_extension("options.json");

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

        let settings = settings.languages.javascript.parser;

        if settings
            .parse_class_parameter_decorators
            .unwrap_or_default()
            .into()
        {
            options = options.with_parse_class_parameter_decorators();
        }

        if !diagnostics.is_empty() {
            for diagnostic in diagnostics {
                println!("{:?}", print_diagnostic_to_string(&diagnostic));
            }

            panic!("Configuration is invalid");
        }
    }

    let mut file_source = JsFileSource::try_from(test_case_path).unwrap_or_default();

    // If the file contains "inline_expr" in its name, parse it as a template expression
    // This simulates how template expressions are parsed in frameworks like Vue, Svelte, and Astro
    if file_name.contains(".inline_expr.") {
        // Use Svelte embedding kind for testing (any embedding kind would work)
        file_source = file_source.with_embedding_kind(JsEmbeddingKind::Svelte {
            is_module_script: false,
            is_class_attribute: false,
            file_kind: SvelteFileKind::Component,
            embedding_kind: SvelteEmbeddingKind::Expression,
        });
    } else if file_name.contains(".svelte_const.") {
        file_source = file_source.with_embedding_kind(JsEmbeddingKind::Svelte {
            is_module_script: false,
            is_class_attribute: false,
            file_kind: SvelteFileKind::Component,
            embedding_kind: SvelteEmbeddingKind::LegacyConst,
        });
    } else if file_name.contains(".svelte_snippet.") {
        // Fixture text is the signature of a Svelte `{#snippet}` block.
        file_source = file_source.with_embedding_kind(JsEmbeddingKind::Svelte {
            is_module_script: false,
            is_class_attribute: false,
            file_kind: SvelteFileKind::Component,
            embedding_kind: SvelteEmbeddingKind::SnippetSignature,
        });
    } else if file_name.contains(".svelte_each_binding.") {
        file_source = file_source.with_embedding_kind(JsEmbeddingKind::Svelte {
            is_module_script: false,
            is_class_attribute: false,
            file_kind: SvelteFileKind::Component,
            embedding_kind: SvelteEmbeddingKind::EachBinding,
        });
    } else if file_name.contains(".svelte_await_binding.") {
        file_source = file_source.with_embedding_kind(JsEmbeddingKind::Svelte {
            is_module_script: false,
            is_class_attribute: false,
            file_kind: SvelteFileKind::Component,
            embedding_kind: SvelteEmbeddingKind::AwaitBinding,
        });
    } else if file_name.contains(".svelte_declaration.") {
        file_source = file_source.with_embedding_kind(JsEmbeddingKind::Svelte {
            is_module_script: false,
            is_class_attribute: false,
            file_kind: SvelteFileKind::Component,
            embedding_kind: SvelteEmbeddingKind::Declaration,
        });
    } else if file_name.contains(".vue_slot_props.") {
        // Fixture text is the value of a Vue `v-slot` directive.
        file_source = file_source.with_embedding_kind(JsEmbeddingKind::Vue {
            is_class_attribute: false,
            setup: false,
            is_source: false,
            event_handler: false,
            allow_statements: false,
            slot_props: true,
            generics_list: false,
        });
    } else if file_name.contains(".vue_generics_list.") {
        // Fixture text is the value of the `generic` attribute of a Vue `<script setup>`.
        file_source = file_source.with_embedding_kind(JsEmbeddingKind::Vue {
            is_class_attribute: false,
            setup: false,
            is_source: false,
            event_handler: false,
            allow_statements: false,
            slot_props: false,
            generics_list: true,
        });
    } else if file_name.contains(".astro_expr.") {
        // Fixture text is the brace-less body of an Astro `{...}` expression.
        file_source = file_source.with_embedding_kind(JsEmbeddingKind::Astro {
            frontmatter: false,
            is_class_attribute: false,
        });
    } else if file_name.contains(".mdx_esm.") {
        // Fixture text is an MDX ESM block: top-level imports and exports.
        file_source = file_source.with_embedding_kind(JsEmbeddingKind::Mdx {
            kind: MdxEmbeddingKind::Esm,
        });
    } else if file_name.contains(".mdx_expr.") {
        // Fixture text is the brace-less body of an MDX `{...}` expression.
        file_source = file_source.with_embedding_kind(JsEmbeddingKind::Mdx {
            kind: MdxEmbeddingKind::Expression,
        });
    } else if file_name.contains(".mdx_tag.") {
        // Fixture text is a single JSX tag of an MDX document.
        file_source = file_source.with_embedding_kind(JsEmbeddingKind::Mdx {
            kind: MdxEmbeddingKind::Tag,
        });
    } else if file_name.contains(".astro_frontmatter.") {
        // Fixture text is the TypeScript between the `---` fences of an Astro file.
        file_source = file_source.with_embedding_kind(JsEmbeddingKind::Astro {
            frontmatter: true,
            is_class_attribute: false,
        });
    }

    let extension = file_source.file_extension();
    let metavariables = if test_case.contains("grit_metavariable") {
        grit_metavariable_ranges(&content)
    } else {
        Vec::new()
    };
    let parsed = parse_with_metavariables(&content, file_source, options, &metavariables);
    validate_eof_token(parsed.syntax());
    validate_text_trimmed_ranges(&parsed.syntax());
    validate_borrowed_tokens_with_comments(&parsed.syntax());

    let formatted_ast = format!("{:#?}", parsed.tree());

    let mut snapshot = String::new();
    writeln!(snapshot, "\n## Input\n\n```{extension}\n{content}\n```\n\n").unwrap();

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

#[ignore]
#[test]
pub fn quick_test() {
    let code = r#"
import.defer("foo", { with: { type: 'json' } })
    "#;

    let root = parse(code, JsFileSource::ts(), JsParserOptions::default());
    let syntax = root.syntax();
    dbg!(&syntax, root.diagnostics(), root.has_errors());
    if has_bogus_nodes_or_empty_slots(&syntax) {
        panic!("modified tree has bogus nodes or empty slots:\n{syntax:#?} \n\n {syntax}")
    }
}

#[test]
fn jsx_closing_element_mismatch_diagnostics_are_in_source_order() {
    use biome_diagnostics::Diagnostic;

    let root = parse(
        "<some><nested></some></nested>;",
        JsFileSource::jsx(),
        JsParserOptions::default(),
    );
    let starts: Vec<_> = root
        .diagnostics()
        .iter()
        .map(|diagnostic| diagnostic.location().span.map(|span| span.start()))
        .collect();

    assert_eq!(starts.len(), 2, "expected two mismatch diagnostics");
    assert!(
        starts.is_sorted(),
        "diagnostics are not in source order: {starts:?}"
    );
}

/// `Parser::error` drops a diagnostic that starts where the previous one starts. In
/// these inputs the previous diagnostic is at the closing tag's `<`, so the mismatch
/// diagnostic must start elsewhere to be kept.
#[test]
fn jsx_closing_element_mismatch_is_kept_after_an_error_at_the_closing_tag() {
    for (code, opening_name) in [("<x>{a</y>;", "x"), ("<x><a</y>;", "a")] {
        let root = parse(code, JsFileSource::jsx(), JsParserOptions::default());
        let expected = format!("Expected corresponding JSX closing tag for '{opening_name}'.");
        let found = root.diagnostics().iter().any(|diagnostic| {
            biome_diagnostics::PrintDescription(diagnostic).to_string() == expected
        });
        assert!(found, "missing {expected:?} for {code:?}");
    }
}
