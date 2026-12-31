use super::*;
use biome_analyze::{ActionFilter, AnalyzerOptions, Never, RuleCategoriesBuilder, RuleFilter};
use biome_db::Source;
use biome_diagnostics::category;
use biome_diagnostics::{Diagnostic, DiagnosticExt, Severity, print_diagnostic_to_string};
use biome_js_parser::{JsParserOptions, Parse, parse};
use biome_js_syntax::{TextRange, TextSize};
use biome_languages::{DocumentFileSource, JsFileSource, LanguageDb};
use biome_package::{Dependencies, PackageJson};
use biome_parser::AnyParse;
use biome_parser::db::{ParseDb, ParseHandle, SourceOutput};
use camino::{Utf8Path, Utf8PathBuf};
use salsa::Storage;
use std::slice;

#[salsa::db]
struct TestDb {
    parsed: Option<Source>,
    parse: ParseHandle,
    storage: Storage<Self>,
}

/// Returns the parse that the test made of the text, which is the tree the
/// analyzer analyzes.
#[salsa::db]
impl ParseDb for TestDb {
    fn parse_source(&self, _source: Source) -> SourceOutput {
        SourceOutput {
            parse: self.parse.clone(),
            document_source_index: 0,
            snippets: Vec::new(),
        }
    }
}

#[salsa::db]
impl LanguageDb for TestDb {
    fn source_from_index(&self, _index: usize) -> Option<DocumentFileSource> {
        Some(DocumentFileSource::Js(JsFileSource::tsx()))
    }
}

#[salsa::db]
impl biome_db::Db for TestDb {
    fn parsed_source_for_path(&self, _path: &Utf8Path) -> Option<Source> {
        self.parsed
    }
}

#[salsa::db]
impl salsa::Database for TestDb {}

fn embedded_db(parsed: &Parse<AnyJsRoot>) -> Rc<dyn LanguageDb> {
    let mut db = TestDb {
        parsed: None,
        parse: AnyParse::from(parsed.syntax().as_send().unwrap()).into(),
        storage: Storage::default(),
    };
    let text = parsed.syntax().text_with_trivia().to_string();
    db.parsed = Some(Source::new(&db, Utf8PathBuf::new(), text.into(), 0));
    Rc::new(db)
}

#[ignore]
#[test]
fn quick_test() {
    const SOURCE: &str = r#"f({ prop: () => {} })"#;

    let parsed = parse(SOURCE, JsFileSource::tsx(), JsParserOptions::default());

    let mut error_ranges: Vec<TextRange> = Vec::new();
    let options = AnalyzerOptions::default();
    let rule_filter = RuleFilter::Rule("nursery", "useExplicitType");

    let dependencies = Dependencies(Box::new([("buffer".into(), "latest".into())]));

    let services = crate::JsAnalyzerServices::default()
        .with_source_type(JsFileSource::tsx())
        .with_project_layout(project_layout_with_top_level_dependencies(dependencies));

    crate::analyze(
        &parsed.tree(),
        AnalysisFilter {
            enabled_rules: Some(slice::from_ref(&rule_filter)),
            ..AnalysisFilter::default()
        },
        &options,
        &[],
        services,
        |signal| {
            if let Some(diag) = signal.diagnostic() {
                error_ranges.push(diag.location().span.unwrap());
                let error = diag
                    .with_severity(Severity::Warning)
                    .with_file_path("dummyFile")
                    .with_file_source_code(SOURCE);
                let text = print_diagnostic_to_string(&error);
                eprintln!("{text}");
            }

            for action in signal.actions(ActionFilter::all()) {
                let new_code = action.mutation.commit();
                eprintln!("new code!!!");
                eprintln!("{new_code}");
            }

            ControlFlow::<Never>::Continue(())
        },
    );

    // assert_eq!(error_ranges.as_slice(), &[]);
}

#[test]
fn quick_test_suppression() {
    const SOURCE: &str = "
            function checkSuppressions1(a, b) {
                // biome-ignore lint/suspicious:whole group
                p == f;
                // biome-ignore lint/suspicious/noDoubleEquals: single rule
                j == k;
            }
        ";

    let parsed = parse(
        SOURCE,
        JsFileSource::js_module(),
        JsParserOptions::default(),
    );

    let services = JsAnalyzerServices::from(&parsed.tree()).with_language_db(embedded_db(&parsed));
    let options = AnalyzerOptions::default();
    crate::analyze(
        &parsed.tree(),
        AnalysisFilter::default(),
        &options,
        &[],
        services,
        |signal| {
            if let Some(diag) = signal.diagnostic() {
                let error = diag
                    .with_severity(Severity::Warning)
                    .with_file_path("example.js")
                    .with_file_source_code(SOURCE);

                let code = error.category().unwrap();
                if code == category!("lint/suspicious/noDoubleEquals") {
                    let text = print_diagnostic_to_string(&error);
                    eprintln!("{text}");
                    panic!("unexpected diagnostic");
                }
            }

            ControlFlow::<Never>::Continue(())
        },
    );
}

#[test]
fn suppression() {
    const SOURCE: &str = "
            function checkSuppressions1(a, b) {
                a == b;
                // biome-ignore lint/suspicious:whole group
                p == f;
                // biome-ignore lint/suspicious/noDoubleEquals: single rule
                j == k;
                /* biome-ignore lint/complexity/useWhile: multiple block comments */ /* biome-ignore lint/suspicious/noDoubleEquals: multiple block comments */
                o == m;
                // biome-ignore lint/complexity/useWhile: multiple line comments
                // biome-ignore lint/suspicious/noDoubleEquals: multiple line comments
                d == x;
                z == v;
            }

            // biome-ignore lint/suspicious/noDoubleEquals: do not suppress warning for the whole function
            function checkSuppressions2(a, b) {
                a == b;
            }

            function checkSuppressions3(a, b) {
                a == b;
                // biome-ignore lint/suspicious: whole group
                a == b;
                // biome-ignore lint/suspicious/noDoubleEquals: single rule
                a == b;
                /* biome-ignore lint/complexity/useWhile: multiple block comments */ /* biome-ignore lint(suspicious/noDoubleEquals): multiple block comments */
                a == b;
                // biome-ignore lint/complexity/useWhile: multiple line comments
                // biome-ignore lint/suspicious/noDoubleEquals: multiple line comments
                a == b;
                a == b;
            }

            // biome-ignore lint(suspicious/noDoubleEquals): do not suppress warning for the whole function
            function checkSuppressions4(a, b) {
                a == b;
            }

            function checkSuppressions5() {
                // biome-ignore format explanation
                // biome-ignore format(:
                // biome-ignore (value): explanation
                // biome-ignore unknown: explanation
            }
        ";

    let parsed = parse(
        SOURCE,
        JsFileSource::js_module(),
        JsParserOptions::default(),
    );

    let mut lint_ranges: Vec<TextRange> = Vec::new();
    let mut parse_ranges: Vec<TextRange> = Vec::new();
    let services = JsAnalyzerServices::from(&parsed.tree()).with_language_db(embedded_db(&parsed));
    let options = AnalyzerOptions::default();
    crate::analyze(
        &parsed.tree(),
        AnalysisFilter::default(),
        &options,
        &[],
        services,
        |signal| {
            if let Some(diag) = signal.diagnostic() {
                let span = diag.get_span();
                let error = diag
                    .with_severity(Severity::Warning)
                    .with_file_path("example.js")
                    .with_file_source_code(SOURCE);

                let code = error.category().unwrap();
                if code == category!("lint/suspicious/noDoubleEquals") {
                    let text = print_diagnostic_to_string(&error);
                    eprintln!("{text}");
                    lint_ranges.push(span.unwrap());
                }

                if code == category!("suppressions/parse") {
                    parse_ranges.push(span.unwrap());
                }
            }

            ControlFlow::<Never>::Continue(())
        },
    );
    assert_eq!(
        lint_ranges.as_slice(),
        &[
            TextRange::new(TextSize::from(67), TextSize::from(69)),
            TextRange::new(TextSize::from(651), TextSize::from(653)),
            TextRange::new(TextSize::from(845), TextSize::from(847)),
            TextRange::new(TextSize::from(932), TextSize::from(934)),
            TextRange::new(TextSize::from(1518), TextSize::from(1520)),
            TextRange::new(TextSize::from(1713), TextSize::from(1715)),
        ]
    );

    assert_eq!(
        parse_ranges.as_slice(),
        &[
            TextRange::new(TextSize::from(1817), TextSize::from(1828)),
            TextRange::new(TextSize::from(1868), TextSize::from(1869)),
            TextRange::new(TextSize::from(1902), TextSize::from(1903)),
            TextRange::new(TextSize::from(1955), TextSize::from(1962)),
        ]
    );
}

#[test]
fn suppression_syntax() {
    const SOURCE: &str = "
            // biome-ignore lint/suspicious/noDoubleEquals: single rule
            a == b;
        ";

    let parsed = parse(
        SOURCE,
        JsFileSource::js_module(),
        JsParserOptions::default(),
    );

    let filter = AnalysisFilter {
        categories: RuleCategoriesBuilder::default().with_syntax().build(),
        ..AnalysisFilter::default()
    };

    let options = AnalyzerOptions::default();
    crate::analyze(
        &parsed.tree(),
        filter,
        &options,
        &[],
        JsAnalyzerServices::default(),
        |signal| {
            if let Some(diag) = signal.diagnostic() {
                let code = diag.category().unwrap();
                if code != category!("suppressions/unused") {
                    panic!("unexpected diagnostic {code:?}");
                }
            }

            ControlFlow::<Never>::Continue(())
        },
    );
}

#[test]
fn top_level_suppression_simple() {
    const SOURCE: &str = "
/**
* biome-ignore-all lint/style/useConst: reason
*/


let foo = 2;
let bar = 33;
        ";

    let parsed = parse(
        SOURCE,
        JsFileSource::js_module(),
        JsParserOptions::default(),
    );

    let filter = AnalysisFilter {
        categories: RuleCategoriesBuilder::default().with_lint().build(),
        enabled_rules: Some(&[RuleFilter::Rule("style", "useConst")]),
        ..AnalysisFilter::default()
    };

    let options = AnalyzerOptions::default();
    crate::analyze(
        &parsed.tree(),
        filter,
        &options,
        &[],
        JsAnalyzerServices::default(),
        |signal| {
            if let Some(diag) = signal.diagnostic() {
                let error = diag
                    .with_file_path("dummyFile")
                    .with_file_source_code(SOURCE);
                let text = print_diagnostic_to_string(&error);
                eprintln!("{text}");
                panic!("Unexpected diagnostic");
            }

            ControlFlow::<Never>::Continue(())
        },
    );
}

#[test]
fn top_level_suppression_multiple() {
    const SOURCE: &str = "
/**
* biome-ignore-all lint/style/useConst: reason
*/

/**
* biome-ignore-all lint/suspicious/noDebugger: reason2
*/


let foo = 2;
let bar = 33;
debugger;
        ";

    let parsed = parse(
        SOURCE,
        JsFileSource::js_module(),
        JsParserOptions::default(),
    );

    let filter = AnalysisFilter {
        categories: RuleCategoriesBuilder::default().with_lint().build(),
        enabled_rules: Some(&[RuleFilter::Rule("style", "useConst")]),
        ..AnalysisFilter::default()
    };

    let options = AnalyzerOptions::default();
    crate::analyze(
        &parsed.tree(),
        filter,
        &options,
        &[],
        JsAnalyzerServices::default(),
        |signal| {
            if let Some(diag) = signal.diagnostic() {
                let error = diag
                    .with_file_path("dummyFile")
                    .with_file_source_code(SOURCE);
                let text = print_diagnostic_to_string(&error);
                eprintln!("{text}");
                panic!("Unexpected diagnostic");
            }

            ControlFlow::<Never>::Continue(())
        },
    );
}

#[test]
fn top_level_suppression_all() {
    const SOURCE: &str = "
/**
* biome-ignore-all lint: reason
*/

let foo = 2;
let bar = 33;
debugger;
        ";

    let parsed = parse(
        SOURCE,
        JsFileSource::js_module(),
        JsParserOptions::default(),
    );

    let filter = AnalysisFilter {
        categories: RuleCategoriesBuilder::default().with_lint().build(),
        enabled_rules: Some(&[RuleFilter::Rule("style", "useConst")]),
        ..AnalysisFilter::default()
    };

    let options = AnalyzerOptions::default();
    crate::analyze(
        &parsed.tree(),
        filter,
        &options,
        &[],
        JsAnalyzerServices::default(),
        |signal| {
            if let Some(diag) = signal.diagnostic() {
                let error = diag
                    .with_file_path("dummyFile")
                    .with_file_source_code(SOURCE);
                let text = print_diagnostic_to_string(&error);
                eprintln!("{text}");
                panic!("Unexpected diagnostic");
            }

            ControlFlow::<Never>::Continue(())
        },
    );
}

#[test]
fn top_level_suppression_multiple2() {
    const SOURCE: &str = "
/**
* biome-ignore-all lint/style/useConst: reason
* biome-ignore-all lint/suspicious/noDebugger: reason2
*/


let foo = 2;
let bar = 33;
debugger;
        ";

    let parsed = parse(
        SOURCE,
        JsFileSource::js_module(),
        JsParserOptions::default(),
    );

    let filter = AnalysisFilter {
        categories: RuleCategoriesBuilder::default().with_lint().build(),
        enabled_rules: Some(&[RuleFilter::Rule("style", "useConst")]),
        ..AnalysisFilter::default()
    };

    let options = AnalyzerOptions::default();
    crate::analyze(
        &parsed.tree(),
        filter,
        &options,
        &[],
        JsAnalyzerServices::default(),
        |signal| {
            if let Some(diag) = signal.diagnostic() {
                let error = diag
                    .with_file_path("dummyFile")
                    .with_file_source_code(SOURCE);
                let text = print_diagnostic_to_string(&error);
                eprintln!("{text}");
                panic!("Unexpected diagnostic");
            }

            ControlFlow::<Never>::Continue(())
        },
    );
}

#[test]
fn top_level_suppression_with_unused() {
    const SOURCE: &str = "
/**
* biome-ignore-all lint/style/useConst: reason
*/


let foo = 2;
/**
* biome-ignore lint/style/useConst: reason
*/
let bar = 33;
        ";

    let parsed = parse(
        SOURCE,
        JsFileSource::js_module(),
        JsParserOptions::default(),
    );

    let filter = AnalysisFilter {
        categories: RuleCategoriesBuilder::default().with_lint().build(),
        enabled_rules: Some(&[RuleFilter::Rule("style", "useConst")]),
        ..AnalysisFilter::default()
    };

    let options = AnalyzerOptions::default();
    crate::analyze(
        &parsed.tree(),
        filter,
        &options,
        &[],
        JsAnalyzerServices::default(),
        |signal| {
            if let Some(diag) = signal.diagnostic() {
                let code = diag.category().unwrap();
                if code != category!("suppressions/unused") {
                    panic!("unexpected diagnostic {code:?}");
                }
            }

            ControlFlow::<Never>::Continue(())
        },
    );
}

#[test]
fn top_level_suppression_with_block_comment() {
    const SOURCE: &str = "
/*
* Top level comment here. It could be a banner or a license comment
* MIT
*/
/**
* biome-ignore-all lint/style/useConst: reason
*/

let foo = 2;
let bar = 33;
        ";

    let parsed = parse(
        SOURCE,
        JsFileSource::js_module(),
        JsParserOptions::default(),
    );

    let filter = AnalysisFilter {
        categories: RuleCategoriesBuilder::default().with_lint().build(),
        enabled_rules: Some(&[RuleFilter::Rule("style", "useConst")]),
        ..AnalysisFilter::default()
    };

    let options = AnalyzerOptions::default();
    crate::analyze(
        &parsed.tree(),
        filter,
        &options,
        &[],
        JsAnalyzerServices::default(),
        |signal| {
            if let Some(diag) = signal.diagnostic() {
                let error = diag
                    .with_file_path("dummyFile")
                    .with_file_source_code(SOURCE);
                let text = print_diagnostic_to_string(&error);
                eprintln!("{text}");
                panic!("Unexpected diagnostic");
            }

            ControlFlow::<Never>::Continue(())
        },
    );
}

#[test]
fn top_level_suppression_with_shebang() {
    const SOURCE: &str = "#!/usr/bin/env bun
/**
* biome-ignore-all lint/style/useConst: reason
*/

let foo = 2;
let bar = 33;
        ";

    let parsed = parse(
        SOURCE,
        JsFileSource::js_module(),
        JsParserOptions::default(),
    );

    let filter = AnalysisFilter {
        categories: RuleCategoriesBuilder::default().with_lint().build(),
        enabled_rules: Some(&[RuleFilter::Rule("style", "useConst")]),
        ..AnalysisFilter::default()
    };

    let options = AnalyzerOptions::default();
    crate::analyze(
        &parsed.tree(),
        filter,
        &options,
        &[],
        JsAnalyzerServices::default(),
        |signal| {
            if let Some(diag) = signal.diagnostic() {
                let error = diag
                    .with_file_path("dummyFile")
                    .with_file_source_code(SOURCE);
                let text = print_diagnostic_to_string(&error);
                eprintln!("{text}");
                panic!("Unexpected diagnostic");
            }

            ControlFlow::<Never>::Continue(())
        },
    );
}

#[test]
fn top_level_suppression_with_shebang_and_comment() {
    const SOURCE: &str = "#!/usr/bin/env bun

/* Arbitrary comment here
 */
/**
* biome-ignore-all lint/style/useConst: reason
*/

let foo = 2;
let bar = 33;
        ";

    let parsed = parse(
        SOURCE,
        JsFileSource::js_module(),
        JsParserOptions::default(),
    );

    let filter = AnalysisFilter {
        categories: RuleCategoriesBuilder::default().with_lint().build(),
        enabled_rules: Some(&[RuleFilter::Rule("style", "useConst")]),
        ..AnalysisFilter::default()
    };

    let options = AnalyzerOptions::default();
    crate::analyze(
        &parsed.tree(),
        filter,
        &options,
        &[],
        JsAnalyzerServices::default(),
        |signal| {
            if let Some(diag) = signal.diagnostic() {
                let error = diag
                    .with_file_path("dummyFile")
                    .with_file_source_code(SOURCE);
                let text = print_diagnostic_to_string(&error);
                eprintln!("{text}");
                panic!("Unexpected diagnostic");
            }

            ControlFlow::<Never>::Continue(())
        },
    );
}

#[test]
fn suppression_range_should_report_after_end() {
    const SOURCE: &str = "
// biome-ignore-start lint/suspicious/noDoubleEquals: single rule
// biome-ignore-start lint/style/useConst: single rule
a == b;
let c;
// biome-ignore-end lint/suspicious/noDoubleEquals: single rule
a == b;
let c;
// biome-ignore-end lint/style/useConst: single rule
        ";

    let parsed = parse(
        SOURCE,
        JsFileSource::js_module(),
        JsParserOptions::default(),
    );

    let filter = AnalysisFilter {
        categories: RuleCategoriesBuilder::default().with_lint().build(),
        enabled_rules: Some(&[
            RuleFilter::Rule("suspicious", "noDoubleEquals"),
            RuleFilter::Rule("style", "useConst"),
        ]),
        ..AnalysisFilter::default()
    };

    let options = AnalyzerOptions::default();
    crate::analyze(
        &parsed.tree(),
        filter,
        &options,
        &[],
        JsAnalyzerServices::default(),
        |signal| {
            if let Some(diag) = signal.diagnostic() {
                let code = diag.category().unwrap();
                if code != category!("lint/suspicious/noDoubleEquals") {
                    panic!("unexpected diagnostic {code:?}");
                }
            }

            ControlFlow::<Never>::Continue(())
        },
    );
}

#[test]
fn suppression_range_should_report_after_end_v2() {
    const SOURCE: &str = "
// biome-ignore-start lint/suspicious/noDoubleEquals: single rule
// biome-ignore-start lint/suspicious/noDebugger: single rule
a == b;
debugger;
// biome-ignore-end lint/suspicious/noDoubleEquals: single rule
a === b;
debugger;
// biome-ignore-end lint/suspicious/noDebugger: single rule
debugger;

        ";

    let parsed = parse(
        SOURCE,
        JsFileSource::js_module(),
        JsParserOptions::default(),
    );

    let filter = AnalysisFilter {
        categories: RuleCategoriesBuilder::default().with_lint().build(),
        enabled_rules: Some(&[
            RuleFilter::Rule("suspicious", "noDoubleEquals"),
            RuleFilter::Rule("suspicious", "noDebugger"),
        ]),
        ..AnalysisFilter::default()
    };

    let options = AnalyzerOptions::default();
    let mut has_diagnostics = false;
    crate::analyze(
        &parsed.tree(),
        filter,
        &options,
        &[],
        JsAnalyzerServices::default(),
        |signal| {
            if let Some(diag) = signal.diagnostic() {
                has_diagnostics = true;
                let code = diag.category().unwrap();
                if code != category!("lint/suspicious/noDebugger") {
                    panic!("unexpected diagnostic {code:?}");
                }
            }

            ControlFlow::<Never>::Continue(())
        },
    );
    assert!(has_diagnostics, "must have diagnostics");
}

#[test]
fn suppression_range_should_not_report_after_end() {
    const SOURCE: &str = "
// biome-ignore-start lint/suspicious/noDoubleEquals: single rule
// biome-ignore-start lint/style/useConst: single rule
a == b;
let c;
// biome-ignore-end lint/suspicious/noDoubleEquals: single rule
a === b;
let f;
// biome-ignore-end lint/style/useConst: single rule
let d;

        ";

    let parsed = parse(
        SOURCE,
        JsFileSource::js_module(),
        JsParserOptions::default(),
    );

    let filter = AnalysisFilter {
        categories: RuleCategoriesBuilder::default().with_lint().build(),
        enabled_rules: Some(&[
            RuleFilter::Rule("suspicious", "noDoubleEquals"),
            RuleFilter::Rule("style", "useConst"),
        ]),
        ..AnalysisFilter::default()
    };

    let options = AnalyzerOptions::default();
    crate::analyze(
        &parsed.tree(),
        filter,
        &options,
        &[],
        JsAnalyzerServices::default(),
        |signal| {
            if let Some(diag) = signal.diagnostic() {
                let error = diag
                    .with_file_path("dummyFile")
                    .with_file_source_code(SOURCE);
                let text = print_diagnostic_to_string(&error);
                eprintln!("{text}");
                panic!("Unexpected diagnostic");
            }

            ControlFlow::<Never>::Continue(())
        },
    );
}

#[test]
fn suppression_range_should_report_when_contains_inner_comment() {
    const SOURCE: &str = "
// biome-ignore lint/complexity/useArrowFunction: single rule
const foo0 = function (bar: string) {
  // biome-ignore lint/style/noParameterAssign: single rule
  bar = 'baz';
};";

    let parsed = parse(SOURCE, JsFileSource::ts(), JsParserOptions::default());

    let enabled_rules = vec![
        RuleFilter::Rule("complexity", "useArrowFunction"),
        RuleFilter::Rule("style", "noParameterAssign"),
    ];

    let filter = AnalysisFilter {
        enabled_rules: Some(enabled_rules.as_slice()),
        ..AnalysisFilter::default()
    };
    let options = AnalyzerOptions::default();
    let root = parsed.tree();

    let services = crate::JsAnalyzerServices::default().with_source_type(JsFileSource::ts());

    crate::analyze(&root, filter, &options, &[], services, |signal| {
        if let Some(diag) = signal.diagnostic() {
            let error = diag
                .with_file_path("dummyFile")
                .with_file_source_code(SOURCE);
            let text = print_diagnostic_to_string(&error);
            eprintln!("{text}");
            panic!("Unexpected diagnostic");
        }

        ControlFlow::<Never>::Continue(())
    });
}

#[test]
fn unused_range_suppression() {
    const SOURCE: &str = "
// biome-ignore-all lint/suspicious/noDoubleEquals: single rule
a == b;
// biome-ignore-start lint/suspicious/noDoubleEquals: single rule
a == b;
a == b;
// biome-ignore-end lint/suspicious/noDoubleEquals: single rule

        ";

    let parsed = parse(
        SOURCE,
        JsFileSource::js_module(),
        JsParserOptions::default(),
    );

    let filter = AnalysisFilter {
        categories: RuleCategoriesBuilder::default().with_lint().build(),
        enabled_rules: Some(&[RuleFilter::Rule("suspicious", "noDoubleEquals")]),
        ..AnalysisFilter::default()
    };

    let options = AnalyzerOptions::default();
    let mut has_diagnostics = false;
    crate::analyze(
        &parsed.tree(),
        filter,
        &options,
        &[],
        JsAnalyzerServices::default(),
        |signal| {
            if let Some(diag) = signal.diagnostic() {
                has_diagnostics = true;
                let code = diag.category().unwrap();
                if code != category!("suppressions/unused") {
                    panic!("unexpected diagnostic {code:?}");
                }
            }

            ControlFlow::<Never>::Continue(())
        },
    );
    assert!(has_diagnostics, "must have diagnostics");
}

#[test]
fn suppression_action() {
    const SOURCE: &str = r#"// biome-ignore lint: tst
var foo = {
	zod: "lorem", // the text range starts at this line, which is missed by the suppression comment
	ipsum: "ipsum",
}
        "#;

    let parsed = parse(
        SOURCE,
        JsFileSource::js_module(),
        JsParserOptions::default(),
    );

    let filter = AnalysisFilter {
        categories: RuleCategoriesBuilder::default()
            .with_assist()
            .with_lint()
            .with_syntax()
            .build(),
        ..AnalysisFilter::default()
    };

    let services = JsAnalyzerServices::from(&parsed.tree()).with_language_db(embedded_db(&parsed));

    let options = AnalyzerOptions::default();
    crate::analyze(&parsed.tree(), filter, &options, &[], services, |signal| {
        if let Some(diag) = signal.diagnostic() {
            let code = diag.category().unwrap();
            if code == category!("suppressions/unused") {
                panic!("unexpected diagnostic {code:?}");
            }
        }

        ControlFlow::<Never>::Continue(())
    });
}

#[test]
fn suppression_issue_5562() {
    const SOURCE: &str = r#"console.log("should error");

// biome-ignore lint/suspicious/noConsole: foo
console.log("should be suppressed");"#;

    let parsed = parse(
        SOURCE,
        JsFileSource::js_module(),
        JsParserOptions::default(),
    );

    let filter = AnalysisFilter {
        categories: RuleCategoriesBuilder::default()
            .with_assist()
            .with_lint()
            .with_syntax()
            .build(),
        ..AnalysisFilter::default()
    };

    let options = AnalyzerOptions::default();
    let services = JsAnalyzerServices::from(&parsed.tree()).with_language_db(embedded_db(&parsed));
    let mut diagnostic_found = false;
    analyze(&parsed.tree(), filter, &options, &[], services, |signal| {
        if let Some(diag) = signal.diagnostic() {
            let code = diag.category().unwrap();
            if code == category!("lint/suspicious/noConsole") {
                diagnostic_found = true
            }
        }

        ControlFlow::<Never>::Continue(())
    });

    assert!(diagnostic_found, "must have diagnostics");
}

#[test]
fn line_suppression_follows_line_breaks_in_tokens_and_comments() {
    const SOURCE: &str = "// biome-ignore lint/suspicious/noDoubleEquals: template spans two lines
a1 == `
` + (b1 == c1);
d1 == e1; // biome-ignore lint/suspicious/noDoubleEquals: trailing comment
f1 == g1;
h1 == /* biome-ignore lint/suspicious/noDoubleEquals: comment spans two lines
*/ i1;
j1 == k1;
";

    let parsed = parse(
        SOURCE,
        JsFileSource::js_module(),
        JsParserOptions::default(),
    );

    let filter = AnalysisFilter {
        categories: RuleCategoriesBuilder::default().with_lint().build(),
        enabled_rules: Some(&[RuleFilter::Rule("suspicious", "noDoubleEquals")]),
        ..AnalysisFilter::default()
    };

    let mut reported = Vec::new();
    let options = AnalyzerOptions::default();
    analyze(
        &parsed.tree(),
        filter,
        &options,
        &[],
        JsAnalyzerServices::default(),
        |signal| {
            if let Some(diag) = signal.diagnostic() {
                let code = diag.category().unwrap();
                if code != category!("lint/suspicious/noDoubleEquals") {
                    panic!("unexpected diagnostic {code:?}");
                }
                let range = diag.get_span().unwrap();
                reported.push(&SOURCE[..usize::from(range.start())]);
            }

            ControlFlow::<Never>::Continue(())
        },
    );

    // Each comment suppresses the line after the one it ends on, and only that line.
    let reported: Vec<_> = reported
        .into_iter()
        .map(|before| before.rsplit(['\n', '(']).next().unwrap().trim_end())
        .collect();
    assert_eq!(reported, ["b1", "d1", "h1"]);
}

fn project_layout_with_top_level_dependencies(dependencies: Dependencies) -> Arc<ProjectLayout> {
    let manifest = PackageJson::default().with_dependencies(dependencies);

    let project_layout = ProjectLayout::default();
    project_layout.insert_node_manifest("/".into(), manifest);

    Arc::new(project_layout)
}

#[test]
fn suppress_no_comment_text_in_jsx_text() {
    use biome_analyze::ActionFilter;

    let cases = [
        (
            "own_line",
            "export const A = () => (\n  <div>\n    // note\n  </div>\n);\n",
            "export const A = () => (\n  <div>\n    {/** biome-ignore lint/suspicious/noCommentText: <explanation> */}\n    // note\n  </div>\n);\n",
        ),
        (
            "own_line_crlf",
            "export const A = () => (\r\n  <div>\r\n    // note\r\n  </div>\r\n);\r\n",
            "export const A = () => (\r\n  <div>\r\n    {/** biome-ignore lint/suspicious/noCommentText: <explanation> */}\r\n    // note\r\n  </div>\r\n);\r\n",
        ),
        (
            "same_line",
            "export const A = () => <div>// note</div>;\n",
            "// biome-ignore lint/suspicious/noCommentText: <explanation>\nexport const A = () => <div>// note</div>;\n",
        ),
        (
            "block_own_line",
            "export const A = () => (\n  <div>\n    /* note */\n  </div>\n);\n",
            "export const A = () => (\n  <div>\n    {/** biome-ignore lint/suspicious/noCommentText: <explanation> */}\n    /* note */\n  </div>\n);\n",
        ),
        (
            "nested_same_line",
            "export const A = () => (\n  <section>\n    <div>// note</div>\n  </section>\n);\n",
            "export const A = () => (\n  <section>\n    {/** biome-ignore lint/suspicious/noCommentText: <explanation> */}\n    <div>// note</div>\n  </section>\n);\n",
        ),
        (
            "two_lines",
            "export const A = () => (\n  <div>\n    // first\n    // second\n  </div>\n);\n",
            "export const A = () => (\n  <div>\n    {/** biome-ignore lint/suspicious/noCommentText: <explanation> */}\n    // first\n    {/** biome-ignore lint/suspicious/noCommentText: <explanation> */}\n    // second\n  </div>\n);\n",
        ),
        (
            "text_then_comment",
            "export const A = () => (\n  <div>\n    hello\n    // note\n  </div>\n);\n",
            "export const A = () => (\n  <div>\n    hello\n    {/** biome-ignore lint/suspicious/noCommentText: <explanation> */}\n    // note\n  </div>\n);\n",
        ),
        (
            "inline_text_before_comment",
            "export const A = () => (\n  <div>\n    hello // note\n  </div>\n);\n",
            "export const A = () => (\n  <div>\n    {/** biome-ignore lint/suspicious/noCommentText: <explanation> */}\n    hello // note\n  </div>\n);\n",
        ),
        (
            "first_line_then_newline",
            "export const A = () => (\n  <div>// note\n    more\n  </div>\n);\n",
            "export const A = () => (\n  <div>{/** biome-ignore lint/suspicious/noCommentText: <explanation> */}\n// note\n    more\n  </div>\n);\n",
        ),
        (
            "first_line_crlf",
            "export const A = () => (\r\n  <div>// note\r\n    more\r\n  </div>\r\n);\r\n",
            "export const A = () => (\r\n  <div>{/** biome-ignore lint/suspicious/noCommentText: <explanation> */}\r\n// note\r\n    more\r\n  </div>\r\n);\r\n",
        ),
        (
            "after_expression_same_line",
            "export const A = ({ foo }: { foo: string }) => (\n  <div>\n    {foo} // note\n  </div>\n);\n",
            "export const A = ({ foo }: { foo: string }) => (\n  <div>\n    {/** biome-ignore lint/suspicious/noCommentText: <explanation> */}\n    {foo} // note\n  </div>\n);\n",
        ),
        (
            "hello_expr_before_comment",
            "export const A = ({ bar }: { bar: string }) => (\n  <div>\n    hello {bar} // note\n  </div>\n);\n",
            "export const A = ({ bar }: { bar: string }) => (\n  <div>\n    {/** biome-ignore lint/suspicious/noCommentText: <explanation> */}\n    hello {bar} // note\n  </div>\n);\n",
        ),
        (
            "after_expression_same_line_crlf",
            "export const A = ({ foo }: { foo: string }) => (\r\n  <div>\r\n    {foo} // note\r\n  </div>\r\n);\r\n",
            "export const A = ({ foo }: { foo: string }) => (\r\n  <div>\r\n    {/** biome-ignore lint/suspicious/noCommentText: <explanation> */}\r\n    {foo} // note\r\n  </div>\r\n);\r\n",
        ),
        (
            "after_expression_same_line_tab",
            "export const A = ({ foo }: { foo: string }) => (\n\t<div>\n\t\t{foo} // note\n\t</div>\n);\n",
            "export const A = ({ foo }: { foo: string }) => (\n\t<div>\n\t\t{/** biome-ignore lint/suspicious/noCommentText: <explanation> */}\n\t\t{foo} // note\n\t</div>\n);\n",
        ),
        (
            "after_comment_expression_same_line",
            "export const A = ({ foo }: { foo: string }) => (\n  <div>\n    {foo} {/* c */} // note\n  </div>\n);\n",
            "export const A = ({ foo }: { foo: string }) => (\n  <div>\n    {/** biome-ignore lint/suspicious/noCommentText: <explanation> */}\n    {foo} {/* c */} // note\n  </div>\n);\n",
        ),
    ];

    for (name, initial, expected) in cases {
        let mut source = initial.to_string();
        let mut converged = false;

        for _ in 0..5 {
            let parsed = parse(&source, JsFileSource::tsx(), JsParserOptions::default());
            assert!(
                parsed.diagnostics().is_empty(),
                "[{name}] unexpected parse diagnostics in:\n{source}\n{:?}",
                parsed.diagnostics()
            );
            let filter = AnalysisFilter {
                categories: RuleCategoriesBuilder::default().with_lint().build(),
                enabled_rules: Some(&[RuleFilter::Rule("suspicious", "noCommentText")]),
                ..AnalysisFilter::default()
            };
            let options = AnalyzerOptions::default();
            let mut action = None;
            analyze(
                &parsed.tree(),
                filter,
                &options,
                &[],
                JsAnalyzerServices::default().with_source_type(JsFileSource::tsx()),
                |signal| {
                    if let Some(a) = signal.actions(ActionFilter::inline_suppression()).next() {
                        action = Some(a);
                        return ControlFlow::Break(());
                    }
                    ControlFlow::Continue(())
                },
            );
            let Some(action) = action else {
                converged = true;
                break;
            };
            source = action.mutation.commit().to_string();
        }

        assert!(
            converged,
            "[{name}] suppression loop did not converge:\n{source}"
        );
        assert_eq!(source, expected, "[{name}] unexpected output");
    }
}

#[test]
fn suppress_no_comment_text_with_reason_leaves_no_diagnostics() {
    use biome_analyze::ActionFilter;

    let initial = "export const A = () => (\n  <div>\n    // note\n  </div>\n);\n";
    let parsed = parse(initial, JsFileSource::tsx(), JsParserOptions::default());
    let filter = AnalysisFilter {
        categories: RuleCategoriesBuilder::default().with_lint().build(),
        enabled_rules: Some(&[RuleFilter::Rule("suspicious", "noCommentText")]),
        ..AnalysisFilter::default()
    };
    let options = AnalyzerOptions::default();
    let mut action = None;
    analyze(
        &parsed.tree(),
        filter,
        &options,
        &[],
        JsAnalyzerServices::default().with_source_type(JsFileSource::tsx()),
        |signal| {
            if let Some(a) = signal.actions(ActionFilter::inline_suppression()).next() {
                action = Some(a);
                return ControlFlow::Break(());
            }
            ControlFlow::Continue(())
        },
    );
    let result = action
        .expect("expected inline suppression action")
        .mutation
        .commit()
        .to_string()
        .replace("<explanation>", "later");

    assert_eq!(
        result,
        "export const A = () => (\n  <div>\n    {/** biome-ignore lint/suspicious/noCommentText: later */}\n    // note\n  </div>\n);\n"
    );

    let reparsed = parse(&result, JsFileSource::tsx(), JsParserOptions::default());
    assert!(reparsed.diagnostics().is_empty());
    let mut remaining = Vec::new();
    analyze(
        &reparsed.tree(),
        filter,
        &options,
        &[],
        JsAnalyzerServices::default().with_source_type(JsFileSource::tsx()),
        |signal| {
            if let Some(diag) = signal.diagnostic() {
                remaining.push(diag.category().unwrap());
            }
            ControlFlow::<Never>::Continue(())
        },
    );
    assert!(
        remaining.is_empty(),
        "expected no remaining diagnostics, found {remaining:?}"
    );
}

#[test]
fn suppress_no_jsx_leaked_dollar_in_jsx_text() {
    use biome_analyze::ActionFilter;

    let initial = "export const A = ({ price }: { price: number }) => (\n  <div>\n    Total ${price}\n  </div>\n);\n";
    let expected = "export const A = ({ price }: { price: number }) => (\n  <div>\n    {/** biome-ignore lint/suspicious/noJsxLeakedDollar: <explanation> */}\n    Total ${price}\n  </div>\n);\n";

    let mut source = initial.to_string();
    let mut converged = false;

    for _ in 0..5 {
        let parsed = parse(&source, JsFileSource::tsx(), JsParserOptions::default());
        assert!(
            parsed.diagnostics().is_empty(),
            "unexpected parse diagnostics in:\n{source}\n{:?}",
            parsed.diagnostics()
        );
        let filter = AnalysisFilter {
            categories: RuleCategoriesBuilder::default().with_lint().build(),
            enabled_rules: Some(&[RuleFilter::Rule("suspicious", "noJsxLeakedDollar")]),
            ..AnalysisFilter::default()
        };
        let options = AnalyzerOptions::default();
        let mut action = None;
        analyze(
            &parsed.tree(),
            filter,
            &options,
            &[],
            JsAnalyzerServices::default().with_source_type(JsFileSource::tsx()),
            |signal| {
                if let Some(a) = signal.actions(ActionFilter::inline_suppression()).next() {
                    action = Some(a);
                    return ControlFlow::Break(());
                }
                ControlFlow::Continue(())
            },
        );
        let Some(action) = action else {
            converged = true;
            break;
        };
        source = action.mutation.commit().to_string();
    }

    assert!(converged, "suppression loop did not converge:\n{source}");
    assert_eq!(source, expected);
}
