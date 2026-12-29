use biome_analyze::{
    ActionFilter, AnalysisFilter, AnalyzerAction, ControlFlow, Never, Queryable, RegistryVisitor,
    Rule, RuleDomain, RuleFilter, RuleGroup,
};
use biome_diagnostics::{Diagnostic, advice::CodeSuggestionAdvice};
use biome_languages::MdFileSource;
use biome_markdown_parser::{MarkdownParserOptions, parse_markdown};
use biome_markdown_syntax::{MarkdownLanguage, MdRoot};
use biome_rowan::AstNode;
use biome_test_utils::{
    CheckActionType, analyzer, assert_diagnostics_expectation_comment, assert_errors_are_absent,
    code_fix_to_string, diagnostic_to_string, has_bogus_nodes_or_empty_slots, parse_test_path,
    register_leak_checker, scripts_from_json, write_analyzer_snapshot,
};
use camino::Utf8Path;
use std::ops::Deref;
use std::{fs::read_to_string, slice};

tests_macros::gen_tests! {
    "tests/specs/**/*.{md,mdx,json,jsonc}",
    crate::run_test,
    "module"
}
tests_macros::gen_tests! {
    "tests/suppression/**/*.{md,mdx,json,jsonc}",
    crate::run_suppression_test,
    "module"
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
        biome_markdown_analyze::visit_registry(&mut self);
        self.needs_module_graph
    }
}

impl RegistryVisitor<MarkdownLanguage> for NeedsModuleGraph<'_> {
    fn record_rule<R>(&mut self)
    where
        R: Rule<Options: Default, Query: Queryable<Language = MarkdownLanguage, Output: Clone>>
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

fn run_test(input: &'static str, _: &str, _: &str, _: &str) {
    register_leak_checker();

    let input_file = Utf8Path::new(input);
    let file_name = input_file.file_name().unwrap();
    if file_name.ends_with(".options.json") || file_name.ends_with(".options.jsonc") {
        return;
    }

    let (group, rule) = parse_test_path(input_file);
    if rule == "specs" || rule == "suppression" {
        panic!("the test file must be placed in the {rule}/<group-name>/<rule-name>/ directory");
    }
    if group == "specs" || group == "suppression" {
        panic!("the test file must be placed in the {group}/{rule}/<rule-name>/ directory");
    }
    if biome_markdown_analyze::METADATA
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

    let mut snapshot = String::new();
    let mut diagnostics = Vec::new();
    let extension = input_file.extension().unwrap_or_default();
    let parser = analyzer::read_options(input_file, &mut diagnostics)
        .and_then(|options| options.markdown)
        .and_then(|markdown| markdown.parser)
        .unwrap_or_default();
    let parser_options = MarkdownParserOptions::default()
        .with_frontmatter(parser.frontmatter.unwrap_or_default().into())
        .with_gfm(parser.gfm.unwrap_or_default().into())
        .with_cjk_friendly_emphasis(parser.cjk_friendly_emphasis.unwrap_or_default().into())
        .with_mdx(extension == "mdx");
    let input_code = read_to_string(input_file)
        .unwrap_or_else(|err| panic!("failed to read {input_file:?}: {err:?}"));

    if let Some(scripts) = scripts_from_json(extension, &input_code) {
        for script in scripts {
            analyze_and_snap(
                &mut snapshot,
                &script,
                filter,
                file_name,
                input_file,
                CheckActionType::Lint,
                parser_options.clone(),
            );
        }
    } else {
        analyze_and_snap(
            &mut snapshot,
            &input_code,
            filter,
            file_name,
            input_file,
            CheckActionType::Lint,
            parser_options,
        );
    };

    insta::with_settings!({
        prepend_module_to_snapshot => false,
        snapshot_path => input_file.parent().unwrap(),
    }, {
        insta::assert_snapshot!(file_name, snapshot, file_name);
    });
}

pub(crate) fn analyze_and_snap(
    snapshot: &mut String,
    input_code: &str,
    filter: AnalysisFilter,
    file_name: &str,
    input_file: &Utf8Path,
    check_action_type: CheckActionType,
    parser_options: MarkdownParserOptions,
) {
    let mut diagnostics = Vec::new();
    let options = analyzer::options(
        input_file,
        &biome_markdown_analyze::METADATA,
        &mut diagnostics,
    );
    let parsed = parse_markdown(input_code, parser_options.clone());
    let root = parsed.tree();

    let mut code_fixes = Vec::new();

    let needs_module_graph = NeedsModuleGraph::new(filter.enabled_rules).compute();

    let (_, errors) = biome_markdown_analyze::analyze(
        &root,
        filter,
        &options,
        file_source(input_file),
        |event| {
            if let Some(mut diag) = event.diagnostic() {
                for action in event.actions(ActionFilter::all()) {
                    if check_action_type.is_suppression() {
                        if action.is_suppression() {
                            check_code_action(
                                input_file,
                                input_code,
                                &action,
                                &parser_options,
                                filter,
                                &options,
                            );
                            diag = diag.add_code_suggestion(CodeSuggestionAdvice::from(action));
                        }
                    } else if !action.is_suppression() {
                        check_code_action(
                            input_file,
                            input_code,
                            &action,
                            &parser_options,
                            filter,
                            &options,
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
                            &action,
                            &parser_options,
                            filter,
                            &options,
                        );
                        code_fixes.push(code_fix_to_string(input_code, action));
                    }
                } else if !action.category.matches("quickfix.suppressRule") {
                    check_code_action(
                        input_file,
                        input_code,
                        &action,
                        &parser_options,
                        filter,
                        &options,
                    );
                    code_fixes.push(code_fix_to_string(input_code, action));
                }
            }

            ControlFlow::<Never>::Continue(())
        },
    );

    for error in errors {
        diagnostics.push(diagnostic_to_string(file_name, input_code, error));
    }

    write_analyzer_snapshot(
        snapshot,
        input_code,
        diagnostics.as_slice(),
        code_fixes.as_slice(),
        "md",
        parsed.diagnostics().len(),
    );

    if needs_module_graph {
        // Normalize Windows paths.
        *snapshot = snapshot.replace('\\', "/");
    }

    assert_diagnostics_expectation_comment(input_file, root.syntax(), diagnostics);
}

/// Returns the file source of the fixture at `path`: MDX for `.mdx` files,
/// matching the parser options of the fixture.
fn file_source(path: &Utf8Path) -> MdFileSource {
    if path.extension().is_some_and(|extension| extension == "mdx") {
        MdFileSource::mdx()
    } else {
        MdFileSource::markdown()
    }
}

fn check_code_action(
    path: &Utf8Path,
    source: &str,
    action: &AnalyzerAction<MarkdownLanguage>,
    parser_options: &MarkdownParserOptions,
    filter: AnalysisFilter,
    options: &biome_analyze::AnalyzerOptions,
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
    let re_parse = parse_markdown(&output, parser_options.clone());
    assert_errors_are_absent(re_parse.tree().syntax(), re_parse.diagnostics(), path);

    if action.is_suppression() {
        let count_diagnostics = |root: &MdRoot| {
            let mut count = 0;
            biome_markdown_analyze::analyze(root, filter, options, file_source(path), |event| {
                if event
                    .diagnostic()
                    .and_then(|diagnostic| diagnostic.category())
                    .is_some_and(|category| category.name().starts_with("lint/"))
                {
                    count += 1;
                }
                ControlFlow::<Never>::Continue(())
            });
            count
        };
        let remaining = count_diagnostics(&re_parse.tree());
        if action.is_top_level_suppression() {
            assert_eq!(
                remaining, 0,
                "file suppression did not suppress the rule:\n{output}"
            );
        } else {
            let original = parse_markdown(source, parser_options.clone());
            let before = count_diagnostics(&original.tree());
            assert!(
                remaining < before,
                "inline suppression did not reduce the rule's diagnostics:\n{output}"
            );
        }
    }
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
        filter,
        file_name,
        input_file,
        CheckActionType::Suppression,
        MarkdownParserOptions::default().with_mdx(
            input_file
                .extension()
                .is_some_and(|extension| extension == "mdx"),
        ),
    );

    insta::with_settings!({
        prepend_module_to_snapshot => false,
        snapshot_path => input_file.parent().unwrap(),
    }, {
        insta::assert_snapshot!(file_name, snapshot, file_name);
    });
}
