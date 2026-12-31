use biome_analyze::{
    ActionFilter, AnalysisFilter, AnalyzerAction, AnalyzerPluginSlice, ControlFlow, Never,
    Queryable, RegistryVisitor, Rule, RuleDomain, RuleFilter, RuleGroup,
};
use biome_css_analyze::CssAnalyzerServices;
use biome_css_parser::{CssParse, CssParserOptions, parse_css};
use biome_css_syntax::CssLanguage;
use biome_diagnostics::advice::CodeSuggestionAdvice;
use biome_fs::OsFileSystem;
use biome_languages::CssFileSource;
use biome_plugin_loader::AnalyzerGritPlugin;
use biome_rowan::AstNode;
use biome_test_utils::{
    CheckActionType, analyze_with_workspace, assert_diagnostics_expectation_comment,
    assert_errors_are_absent, code_fix_to_string, create_analyzer_options, create_parser_options,
    diagnostic_to_string, has_bogus_nodes_or_empty_slots, module_graph_for_css_test_file,
    parse_test_path, project_layout_for_test_file, register_leak_checker, scripts_from_json,
    write_analyzer_snapshot,
};
use camino::Utf8Path;
use std::ops::Deref;
use std::sync::Arc;
use std::{fs::read_to_string, slice};

tests_macros::gen_tests! {"tests/specs/**/*.{css,scss,json,jsonc,svelte,vue,html,astro}", crate::run_test, "module"}
tests_macros::gen_tests! {"tests/suppression/**/*.{css,json,jsonc}", crate::run_suppression_test, "module"}
tests_macros::gen_tests! {"tests/plugin/*.grit", crate::run_plugin_test, "module"}

/// Runs the CSS fixtures as SCSS. SCSS is a superset of CSS, but the parser gives some values a
/// different syntax tree in SCSS files, so a rule can support the CSS tree and miss the SCSS one.
mod scss_parity {
    tests_macros::gen_tests! {"tests/specs/**/*.css", crate::run_scss_parity_test, "module"}
}

/// A CSS fixture whose results differ in SCSS on purpose.
struct ScssDifference {
    /// The path relative to `tests/specs`.
    fixture: &'static str,
    /// The number of diagnostics and code fixes that SCSS lacks.
    only_in_css: usize,
    /// The number of diagnostics and code fixes that CSS lacks.
    only_in_scss: usize,
    reason: &'static str,
}

/// The intentional differences that [`run_scss_parity_test`] accepts. Don't add a fixture because a
/// rule doesn't handle the SCSS syntax tree: that is a bug in the rule, and the test must fail.
///
/// The counts must be exact, so a new difference in a listed fixture still fails, and so does an
/// entry that is no longer needed.
const SCSS_DIFFERENCES: &[ScssDifference] = &[
    ScssDifference {
        fixture: "correctness/noInvalidPositionAtImportRule/invalid.css",
        only_in_css: 2,
        only_in_scss: 2,
        reason: "the diagnostic highlights one import, because an SCSS `@import` can have several",
    },
    ScssDifference {
        fixture: "correctness/noInvalidPositionAtImportRule/invalidBetweenImport.css",
        only_in_css: 4,
        only_in_scss: 4,
        reason: "the diagnostic highlights one import, because an SCSS `@import` can have several",
    },
    ScssDifference {
        fixture: "correctness/noInvalidPositionAtImportRule/invalidMediaImport.css",
        only_in_css: 1,
        only_in_scss: 1,
        reason: "the diagnostic highlights one import, because an SCSS `@import` can have several",
    },
    ScssDifference {
        fixture: "correctness/noInvalidPositionAtImportRule/invalidMediaImportUpperCase.css",
        only_in_css: 1,
        only_in_scss: 1,
        reason: "the diagnostic highlights one import, because an SCSS `@import` can have several",
    },
    ScssDifference {
        fixture: "nursery/noUnknownMediaFeatureValue/invalid.css",
        only_in_css: 3,
        only_in_scss: 0,
        reason: "Sass may evaluate the functions",
    },
    ScssDifference {
        fixture: "nursery/noZeroLengthUnit/invalid.css",
        only_in_css: 38,
        only_in_scss: 38,
        reason: "the fix is unsafe, because Sass treats `0px` and `0` differently",
    },
    ScssDifference {
        fixture: "suspicious/noDuplicateAtImportRules/invalid.css",
        only_in_css: 1,
        only_in_scss: 1,
        reason: "the diagnostic highlights one import, because an SCSS `@import` can have several",
    },
    ScssDifference {
        fixture: "suspicious/noDuplicateAtImportRules/invalidMedia.css",
        only_in_css: 1,
        only_in_scss: 1,
        reason: "the diagnostic highlights one import, because an SCSS `@import` can have several",
    },
    ScssDifference {
        fixture: "suspicious/noDuplicateAtImportRules/invalidMultipleMedia.css",
        only_in_css: 1,
        only_in_scss: 1,
        reason: "the diagnostic highlights one import, because an SCSS `@import` can have several",
    },
    ScssDifference {
        fixture: "suspicious/noDuplicateAtImportRules/invalidQuotes.css",
        only_in_css: 1,
        only_in_scss: 1,
        reason: "the diagnostic highlights one import, because an SCSS `@import` can have several",
    },
    ScssDifference {
        fixture: "suspicious/noDuplicateAtImportRules/invalidUrls.css",
        only_in_css: 1,
        only_in_scss: 1,
        reason: "the diagnostic highlights one import, because an SCSS `@import` can have several",
    },
    ScssDifference {
        fixture: "suspicious/noIrregularWhitespace/invalid.css",
        only_in_css: 15,
        only_in_scss: 15,
        reason: "irregular whitespace is part of the adjacent identifier",
    },
    ScssDifference {
        fixture: "suspicious/noUselessEscapeInString/invalid.css",
        only_in_css: 1,
        only_in_scss: 0,
        reason: "`\\#{` escapes an interpolation",
    },
];

/// A fixture's own test can't report an entry whose fixture was moved or deleted.
#[test]
fn scss_differences_have_fixtures() {
    let specs = Utf8Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/specs");
    for ScssDifference { fixture, .. } in SCSS_DIFFERENCES {
        assert!(
            specs.join(fixture).is_file(),
            "{fixture} doesn't exist. Update or remove its entry in SCSS_DIFFERENCES."
        );
    }
}

/// Checks if any of the enabled rules is in the project domain and requires the module graph.
struct NeedsModuleGraph<'a> {
    enabled_rules: Option<&'a [RuleFilter<'a>]>,
    needs_module_graph: bool,
}

impl<'a> NeedsModuleGraph<'a> {
    fn new(enabled_rules: Option<&'a [RuleFilter<'a>]>) -> Self {
        Self {
            enabled_rules,
            needs_module_graph: false,
        }
    }

    fn compute(mut self) -> bool {
        biome_css_analyze::visit_registry(&mut self);
        self.needs_module_graph
    }
}

impl RegistryVisitor<CssLanguage> for NeedsModuleGraph<'_> {
    fn record_rule<R>(&mut self)
    where
        R: Rule<Options: Default, Query: Queryable<Language = CssLanguage, Output: Clone>>
            + 'static,
    {
        let filter = RuleFilter::Rule(<R::Group as RuleGroup>::NAME, R::METADATA.name);

        if self
            .enabled_rules
            .is_some_and(|enabled_rules| enabled_rules.contains(&filter))
            && R::METADATA.domains.contains(&RuleDomain::Project)
        {
            self.needs_module_graph = true;
        }
    }
}

/// Finds the `language` in a rule's metadata.
struct RuleLanguage<'a> {
    rule: RuleFilter<'a>,
    language: Option<&'static str>,
}

impl<'a> RuleLanguage<'a> {
    fn new(group: &'a str, rule: &'a str) -> Self {
        Self {
            rule: RuleFilter::Rule(group, rule),
            language: None,
        }
    }

    fn compute(mut self) -> Option<&'static str> {
        biome_css_analyze::visit_registry(&mut self);
        self.language
    }
}

impl RegistryVisitor<CssLanguage> for RuleLanguage<'_> {
    fn record_rule<R>(&mut self)
    where
        R: Rule<Options: Default, Query: Queryable<Language = CssLanguage, Output: Clone>>
            + 'static,
    {
        if self.rule == RuleFilter::Rule(<R::Group as RuleGroup>::NAME, R::METADATA.name) {
            self.language = Some(R::METADATA.language);
        }
    }
}

fn run_test(input: &'static str, _: &str, _: &str, _: &str) {
    register_leak_checker();

    let input_file = Utf8Path::new(input);
    let file_name = input_file.file_name().unwrap();

    let (group, rule) = parse_test_path(input_file);
    if rule == "specs" || rule == "suppression" {
        panic!("the test file must be placed in the {rule}/<group-name>/<rule-name>/ directory");
    }
    if group == "specs" || group == "suppression" {
        panic!("the test file must be placed in the {group}/{rule}/<rule-name>/ directory");
    }
    if biome_css_analyze::METADATA
        .deref()
        .find_rule(group, rule)
        .is_none()
    {
        panic!("could not find rule {group}/{rule}");
    }

    let rule_filter = RuleFilter::Rule(group, rule);
    let filter = AnalysisFilter {
        enabled_rules: Some(slice::from_ref(&rule_filter)),
        ..AnalysisFilter::default()
    };

    let extension = input_file.extension().unwrap_or_default();
    let input_code = read_to_string(input_file)
        .unwrap_or_else(|err| panic!("failed to read {input_file:?}: {err:?}"));

    let snapshot = if matches!(extension, "vue" | "svelte" | "astro" | "html") {
        analyze_with_workspace(input_file, input_code, group, rule)
    } else {
        let mut snapshot = String::new();
        let mut diagnostics = vec![];
        let parser_options = create_parser_options::<CssLanguage>(input_file, &mut diagnostics);

        if let Some(scripts) = scripts_from_json(extension, &input_code) {
            for script in scripts {
                analyze_and_snap(
                    &mut snapshot,
                    &script,
                    CssFileSource::css(),
                    filter,
                    file_name,
                    input_file,
                    CheckActionType::Lint,
                    parser_options.unwrap_or_default(),
                    &[],
                );
            }
        } else {
            let Ok(mut source_type) = CssFileSource::try_from(input_file) else {
                return;
            };

            let parser_options = parser_options.unwrap_or(CssParserOptions::from(&source_type));

            if parser_options.tailwind_directives {
                source_type = source_type.with_tailwind_directives()
            }
            analyze_and_snap(
                &mut snapshot,
                &input_code,
                source_type,
                filter,
                file_name,
                input_file,
                CheckActionType::Lint,
                parser_options,
                &[],
            );
        };
        snapshot
    };

    insta::with_settings!({
        prepend_module_to_snapshot => false,
        snapshot_path => input_file.parent().unwrap(),
    }, {
        insta::assert_snapshot!(file_name, snapshot, file_name);
    });
}

#[expect(clippy::too_many_arguments)]
pub(crate) fn analyze_and_snap(
    snapshot: &mut String,
    input_code: &str,
    source_type: CssFileSource,
    filter: AnalysisFilter,
    file_name: &str,
    input_file: &Utf8Path,
    check_action_type: CheckActionType,
    parser_options: CssParserOptions,
    plugins: AnalyzerPluginSlice,
) {
    let AnalyzedCode {
        parsed,
        diagnostics,
        code_fixes,
    } = analyze_code(
        input_code,
        source_type,
        filter,
        file_name,
        input_file,
        check_action_type,
        parser_options,
        plugins,
    );

    write_analyzer_snapshot(
        snapshot,
        input_code,
        diagnostics.as_slice(),
        code_fixes.as_slice(),
        "css",
        parsed.diagnostics().len(),
    );

    assert_diagnostics_expectation_comment(input_file, parsed.tree().syntax(), diagnostics);
}

struct AnalyzedCode {
    parsed: CssParse,
    /// The rendered diagnostics, including their code suggestions.
    diagnostics: Vec<String>,
    /// The rendered code actions that don't belong to a diagnostic.
    code_fixes: Vec<String>,
}

#[expect(clippy::too_many_arguments)]
fn analyze_code(
    input_code: &str,
    source_type: CssFileSource,
    filter: AnalysisFilter,
    file_name: &str,
    input_file: &Utf8Path,
    check_action_type: CheckActionType,
    parser_options: CssParserOptions,
    plugins: AnalyzerPluginSlice,
) -> AnalyzedCode {
    let mut diagnostics = Vec::new();
    let working_directory = input_file.parent().unwrap_or(input_file);
    let options =
        create_analyzer_options::<CssLanguage>(input_file, working_directory, &mut diagnostics);

    let parsed = parse_css(input_code, source_type, parser_options);
    let root = parsed.tree();

    let mut code_fixes = Vec::new();

    let needs_module_graph = NeedsModuleGraph::new(filter.enabled_rules).compute();
    let project_layout = project_layout_for_test_file(input_file, &mut diagnostics);

    let mut services = CssAnalyzerServices::default()
        .with_file_source(source_type)
        .with_project_layout(project_layout);
    if needs_module_graph {
        let module_db =
            module_graph_for_css_test_file(input_file, &services.project_layout.clone().unwrap());
        services = services.with_module_db(module_db.rc_module_db());
    }

    let (_, errors) =
        biome_css_analyze::analyze(&root, filter, &options, services, plugins, |event| {
            if let Some(mut diag) = event.diagnostic() {
                for action in event.actions(ActionFilter::all()) {
                    if check_action_type.is_suppression() {
                        if action.is_suppression() {
                            check_code_action(
                                input_file,
                                input_code,
                                source_type,
                                &action,
                                parser_options,
                            );
                            diag = diag.add_code_suggestion(CodeSuggestionAdvice::from(action));
                        }
                    } else if !action.is_suppression() {
                        check_code_action(
                            input_file,
                            input_code,
                            source_type,
                            &action,
                            parser_options,
                        );
                        diag = diag.add_code_suggestion(CodeSuggestionAdvice::from(action));
                    }
                }

                diagnostics.push(diagnostic_to_string(file_name, input_code, diag.into()));
                return ControlFlow::Continue(());
            }

            for action in event.actions(ActionFilter::all()) {
                if check_action_type.is_suppression() {
                    if action.category.matches("quickfix.suppressRule") {
                        check_code_action(
                            input_file,
                            input_code,
                            source_type,
                            &action,
                            parser_options,
                        );
                        code_fixes.push(code_fix_to_string(input_code, action));
                    }
                } else if !action.category.matches("quickfix.suppressRule") {
                    check_code_action(input_file, input_code, source_type, &action, parser_options);
                    code_fixes.push(code_fix_to_string(input_code, action));
                }
            }

            ControlFlow::<Never>::Continue(())
        });

    for error in errors {
        diagnostics.push(diagnostic_to_string(file_name, input_code, error));
    }

    AnalyzedCode {
        parsed,
        diagnostics,
        code_fixes,
    }
}

/// Checks that a rule reports the same diagnostics and code fixes when a CSS fixture is analyzed as
/// SCSS, unless [`SCSS_DIFFERENCES`] lists the fixture.
fn run_scss_parity_test(input: &'static str, _: &str, _: &str, _: &str) {
    register_leak_checker();

    let input_file = Utf8Path::new(input);
    let file_name = input_file.file_name().unwrap();
    let (group, rule) = parse_test_path(input_file);

    // The CSS fixtures of SCSS-only rules check that the rule ignores CSS files.
    if RuleLanguage::new(group, rule).compute() == Some("scss") {
        return;
    }

    let rule_filter = RuleFilter::Rule(group, rule);
    let filter = AnalysisFilter {
        enabled_rules: Some(slice::from_ref(&rule_filter)),
        ..AnalysisFilter::default()
    };

    let input_code = read_to_string(input_file)
        .unwrap_or_else(|err| panic!("failed to read {input_file:?}: {err:?}"));
    let css_source_type = CssFileSource::try_from(input_file).unwrap();
    let parser_options = create_parser_options::<CssLanguage>(input_file, &mut vec![])
        .unwrap_or(CssParserOptions::from(&css_source_type));

    let analyze = |mut source_type: CssFileSource| {
        if css_source_type.is_css_modules() {
            source_type = source_type.with_css_modules();
        }
        if parser_options.tailwind_directives {
            source_type = source_type.with_tailwind_directives();
        }
        analyze_code(
            &input_code,
            source_type,
            filter,
            file_name,
            input_file,
            CheckActionType::Lint,
            parser_options,
            &[],
        )
    };
    // For rules that use the module graph, only the analyzed tree differs. The graph is built from the
    // files on disk, so it contains the CSS tree in both runs.
    let css = analyze(CssFileSource::css());
    let scss = analyze(CssFileSource::scss());

    assert!(
        css.parsed.has_errors() || !scss.parsed.has_errors(),
        "{input_file} has syntax errors only in SCSS: {:#?}",
        scss.parsed.diagnostics()
    );

    let only_in_css = [
        results_missing_from(&css.diagnostics, &scss.diagnostics),
        results_missing_from(&css.code_fixes, &scss.code_fixes),
    ]
    .concat();
    let only_in_scss = [
        results_missing_from(&scss.diagnostics, &css.diagnostics),
        results_missing_from(&scss.code_fixes, &css.code_fixes),
    ]
    .concat();

    let known_difference = SCSS_DIFFERENCES.iter().find(|difference| {
        input_file.ends_with(Utf8Path::new("tests/specs").join(difference.fixture))
    });
    let (expected_css, expected_scss, reason) = known_difference.map_or((0, 0, "none"), |known| {
        (known.only_in_css, known.only_in_scss, known.reason)
    });
    assert!(
        (only_in_css.len(), only_in_scss.len()) == (expected_css, expected_scss),
        "{input_file} has {} results only in CSS (expected {expected_css}) and {} only in SCSS (expected {expected_scss}).\n\
        Known difference: {reason}\n\
        Fix the rule. Update SCSS_DIFFERENCES only if the difference is intentional.\n\n\
        Only in CSS:\n{}\n\nOnly in SCSS:\n{}",
        only_in_css.len(),
        only_in_scss.len(),
        only_in_css.join("\n"),
        only_in_scss.join("\n"),
    );
}

/// Returns the entries of `results` that `other` lacks, counting repeated entries separately.
fn results_missing_from(results: &[String], other: &[String]) -> Vec<String> {
    let mut other: Vec<_> = other.iter().collect();
    results
        .iter()
        .filter(|result| {
            let position = other.iter().position(|candidate| candidate == result);
            if let Some(position) = position {
                other.swap_remove(position);
            }
            position.is_none()
        })
        .cloned()
        .collect()
}

fn check_code_action(
    path: &Utf8Path,
    source: &str,
    source_type: CssFileSource,
    action: &AnalyzerAction<CssLanguage>,
    options: CssParserOptions,
) {
    let (new_tree, text_edit) = match action
        .mutation
        .clone()
        .commit_with_text_range_and_edit(true)
    {
        (new_tree, Some((_, text_edit))) => (new_tree, text_edit),
        (new_tree, None) => (new_tree, Default::default()),
    };

    let output = text_edit.new_string(source);

    // Checks that applying the text edits returned by the BatchMutation
    // returns the same code as printing the modified syntax tree
    assert_eq!(new_tree.to_string(), output);

    if has_bogus_nodes_or_empty_slots(&new_tree) {
        panic!("modified tree has bogus nodes or empty slots:\n{new_tree:#?} \n\n {new_tree}")
    }

    // Checks the returned tree contains no missing children node
    if format!("{new_tree:?}").contains("missing (required)") {
        panic!("modified tree has missing children:\n{new_tree:#?}")
    }

    // Re-parse the modified code and panic if the resulting tree has syntax errors
    let re_parse = parse_css(&output, source_type, options);
    assert_errors_are_absent(re_parse.tree().syntax(), re_parse.diagnostics(), path);
}

pub(crate) fn run_suppression_test(input: &'static str, _: &str, _: &str, _: &str) {
    register_leak_checker();

    let input_file = Utf8Path::new(input);
    let file_name = input_file.file_name().unwrap();
    let input_code = read_to_string(input_file)
        .unwrap_or_else(|err| panic!("failed to read {input_file:?}: {err:?}"));

    let (group, rule) = parse_test_path(input_file);

    let rule_filter = RuleFilter::Rule(group, rule);
    let filter = AnalysisFilter {
        enabled_rules: Some(slice::from_ref(&rule_filter)),
        ..AnalysisFilter::default()
    };

    let mut snapshot = String::new();
    analyze_and_snap(
        &mut snapshot,
        &input_code,
        CssFileSource::css(),
        filter,
        file_name,
        input_file,
        CheckActionType::Suppression,
        CssParserOptions::default(),
        &[],
    );

    insta::with_settings!({
        prepend_module_to_snapshot => false,
        snapshot_path => input_file.parent().unwrap(),
    }, {
        insta::assert_snapshot!(file_name, snapshot, file_name);
    });
}

fn run_plugin_test(input: &'static str, _: &str, _: &str, _: &str) {
    register_leak_checker();

    let plugin_path = Utf8Path::new(input);
    let file_name = plugin_path.file_name().unwrap();
    let input_path = plugin_path.with_extension("css");

    let plugin = match AnalyzerGritPlugin::load(
        &OsFileSystem::new(plugin_path.to_owned()),
        Utf8Path::new(plugin_path),
        None,
    ) {
        Ok(plugin) => plugin,
        Err(err) => panic!("Cannot load plugin: {err:?}"),
    };

    let filter = AnalysisFilter {
        enabled_rules: Some(&[]),
        ..AnalysisFilter::default()
    };

    let mut snapshot = String::new();

    let input_code = read_to_string(&input_path)
        .unwrap_or_else(|err| panic!("failed to read {input_path:?}: {err:?}"));
    let Ok(source_type) = input_path.as_path().try_into() else {
        return;
    };
    analyze_and_snap(
        &mut snapshot,
        &input_code,
        source_type,
        filter,
        file_name,
        &input_path,
        CheckActionType::Lint,
        CssParserOptions::default(),
        &[Arc::new(Box::new(plugin))],
    );

    insta::with_settings!({
        prepend_module_to_snapshot => false,
        snapshot_path => plugin_path.parent().unwrap(),
    }, {
        insta::assert_snapshot!(file_name, snapshot, file_name);
    });
}
