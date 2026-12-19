use crate::scanner::ScanKind;
use crate::settings::{
    LanguageSettings, ModuleGraphResolutionKind, ServiceLanguage, Settings, VcsIgnoredPatterns,
    to_json_language_settings,
};
use crate::workspace::IgnoreKind;
use biome_analyze::RuleFilter;
use biome_configuration::analyzer::{GroupPlainConfiguration, SeverityOrGroup, Style};
use biome_configuration::html::{HtmlConfiguration, HtmlParserConfiguration};
use biome_configuration::javascript::{JsResolverConfiguration, JsxRuntime};
use biome_configuration::json::{JsonAssistConfiguration, JsonLinterConfiguration};
#[cfg(feature = "lang_md")]
use biome_configuration::markdown::{
    MarkdownConfiguration, MarkdownFormatterConfiguration, MarkdownLinterConfiguration,
};
use biome_configuration::max_size::MaxSize;
use biome_configuration::{
    Configuration, FormatterConfiguration, JsConfiguration, JsonConfiguration, LinterConfiguration,
    OverrideFilesConfiguration, OverrideGlobs, OverrideLinterConfiguration, OverridePattern,
    Overrides, RuleConfiguration, RulePlainConfiguration, Rules,
};
use biome_fs::BiomePath;
use biome_html_parser::{HtmlParserOptions, parse_html};
use biome_html_syntax::HtmlLanguage;
use biome_js_syntax::JsLanguage;
use biome_languages::DocumentFileSource;
use biome_languages::HtmlFileSource;
#[cfg(feature = "lang_md")]
use biome_markdown_syntax::MarkdownLanguage;
use camino::{Utf8Path, Utf8PathBuf};
use rustc_hash::FxHashSet;
use std::num::NonZeroU64;
use std::str::FromStr;

#[test]
fn correctly_passes_jsx_runtime() {
    let js_conf = JsConfiguration {
        jsx_runtime: Some(JsxRuntime::ReactClassic),
        ..Default::default()
    };

    let settings = LanguageSettings::<JsLanguage>::from(js_conf);

    assert_eq!(
        settings.environment.jsx_runtime,
        Some(JsxRuntime::ReactClassic)
    );
}

#[test]
fn correctly_lookups_environment_settings() {
    let js_conf = JsConfiguration {
        jsx_runtime: Some(JsxRuntime::ReactClassic),
        ..Default::default()
    };
    let configuration = Configuration {
        javascript: Some(js_conf),
        ..Default::default()
    };
    let mut settings = Settings::default();
    settings
        .merge_with_configuration(configuration, None, vec![])
        .expect("valid configuration");
    let environment = JsLanguage::resolve_environment(&settings);

    assert_eq!(
        environment.unwrap().jsx_runtime,
        Some(JsxRuntime::ReactClassic)
    );
}

#[test]
fn correctly_computes_analyzer_options() {
    let js_conf = JsConfiguration {
        jsx_runtime: Some(JsxRuntime::ReactClassic),
        ..Default::default()
    };
    let configuration = Configuration {
        javascript: Some(js_conf),
        ..Default::default()
    };
    let mut settings = Settings::default();
    settings
        .merge_with_configuration(configuration, None, vec![])
        .expect("valid configuration");
    let options = settings.analyzer_options::<JsLanguage>(
        &[],
        &DocumentFileSource::from_language_id("javascript", None),
    );

    assert_eq!(
        options.jsx_runtime(),
        Some(biome_analyze::options::JsxRuntime::ReactClassic)
    );
}

#[test]
fn vue_template_expressions_get_instance_properties() {
    use biome_languages::JsFileSource;
    use biome_languages::javascript::JsEmbeddingKind;

    let settings = Settings::default();
    let template_source = JsFileSource::js_module().with_embedding_kind(JsEmbeddingKind::Vue {
        is_class_attribute: false,
        setup: false,
        is_source: false,
        event_handler: false,
        allow_statements: false,
        slot_props: false,
        generics_list: false,
    });
    let options =
        settings.analyzer_options::<JsLanguage>(&[], &DocumentFileSource::from(template_source));

    assert!(options.globals().contains(&"$slots".into()));
    assert!(!options.globals().contains(&"$event".into()));
}

#[test]
fn vue_event_handlers_get_dollar_event() {
    use biome_languages::JsFileSource;
    use biome_languages::javascript::JsEmbeddingKind;

    let settings = Settings::default();
    let event_handler_source =
        JsFileSource::js_module().with_embedding_kind(JsEmbeddingKind::Vue {
            is_class_attribute: false,
            setup: false,
            is_source: false,
            event_handler: true,
            allow_statements: false,
            slot_props: false,
            generics_list: false,
        });
    let options = settings
        .analyzer_options::<JsLanguage>(&[], &DocumentFileSource::from(event_handler_source));

    assert!(options.globals().contains(&"$event".into()));
    assert!(options.globals().contains(&"$slots".into()));
}

#[test]
fn vue_script_setup_does_not_get_instance_properties() {
    let settings = Settings::default();
    let options = settings.analyzer_options::<JsLanguage>(
        &[],
        &DocumentFileSource::from(biome_languages::JsFileSource::vue_setup()),
    );

    assert!(options.globals().contains(&"defineProps".into()));
    assert!(!options.globals().contains(&"$slots".into()));
    assert!(!options.globals().contains(&"$event".into()));
}

#[test]
fn javascript_resolver_experimental_pnpm_catalogs_is_opt_in() {
    let mut default_settings = Settings::default();
    default_settings
        .merge_with_configuration(Configuration::default(), None, vec![])
        .expect("valid configuration");
    assert!(!default_settings.use_pnpm_workspace_catalogs());

    let configuration = Configuration {
        javascript: Some(JsConfiguration {
            resolver: Some(JsResolverConfiguration {
                experimental_pnpm_catalogs: Some(true.into()),
                ..Default::default()
            }),
            ..Default::default()
        }),
        ..Default::default()
    };
    let mut settings = Settings::default();
    settings
        .merge_with_configuration(configuration, None, vec![])
        .expect("valid configuration");
    assert!(settings.use_pnpm_workspace_catalogs());
}

#[test]
fn merge_override_linter_group_rule() {
    let configuration = Configuration {
        linter: Some(LinterConfiguration {
            rules: Some(Rules {
                nursery: Some(SeverityOrGroup::Plain(GroupPlainConfiguration::On)),
                ..Rules::default()
            }),
            ..LinterConfiguration::default()
        }),
        overrides: Some(Overrides(vec![OverridePattern {
            includes: Some(OverrideGlobs::Globs(Box::new([
                biome_glob::NormalizedGlob::from_str("**/*").unwrap(),
            ]))),
            linter: Some(OverrideLinterConfiguration {
                rules: Some(Rules {
                    style: Some(SeverityOrGroup::Group(Style {
                        no_default_export: Some(RuleConfiguration::Plain(
                            RulePlainConfiguration::Off,
                        )),
                        ..Style::default()
                    })),
                    ..Rules::default()
                }),
                ..OverrideLinterConfiguration::default()
            }),
            ..OverridePattern::default()
        }])),
        ..Default::default()
    };

    let mut settings = Settings::default();

    settings
        .merge_with_configuration(configuration, None, vec![])
        .expect("valid configuration");

    let disabled_rules = settings
        .as_linter_rules(Utf8Path::new("path/to/file.ts"))
        .unwrap()
        .as_disabled_rules();

    assert_eq!(
        disabled_rules,
        FxHashSet::from_iter([RuleFilter::Rule("style", "noDefaultExport")])
    );
}

#[test]
fn merge_override_files_max_size_rule() {
    let configuration = Configuration {
        overrides: Some(Overrides(vec![OverridePattern {
            files: Some(OverrideFilesConfiguration {
                max_size: Some(MaxSize(NonZeroU64::new(1024).unwrap())),
            }),
            ..OverridePattern::default()
        }])),
        ..Default::default()
    };

    let mut settings = Settings::default();

    settings
        .merge_with_configuration(configuration, None, vec![])
        .expect("valid configuration");

    assert_eq!(
        settings.override_settings.patterns[0].files.max_size,
        Some(MaxSize(NonZeroU64::new(1024).unwrap()))
    );
}

#[test]
fn matching_override_indices_preserve_declaration_order() {
    let patterns = ["**/*.js", "**/*.test.js", "**/*.css"].map(|pattern| OverridePattern {
        includes: Some(OverrideGlobs::Globs(Box::new([
            biome_glob::NormalizedGlob::from_str(pattern).unwrap(),
        ]))),
        ..OverridePattern::default()
    });
    let configuration = Configuration {
        overrides: Some(Overrides(patterns.into())),
        ..Configuration::default()
    };
    let mut settings = Settings::default();
    settings
        .merge_with_configuration(configuration, None, vec![])
        .expect("valid configuration");

    assert_eq!(
        settings
            .override_settings
            .matching_indices(Utf8Path::new("src/file.test.js"))
            .collect::<Vec<_>>(),
        [0, 1]
    );
}

#[test]
fn json_to_settings_includes_linter_and_assist() {
    let config = JsonConfiguration {
        linter: Some(JsonLinterConfiguration {
            enabled: Some(true.into()),
        }),
        assist: Some(JsonAssistConfiguration {
            enabled: Some(true.into()),
        }),
        ..Default::default()
    };
    let parent_settings = Settings::default();
    let settings = to_json_language_settings(config, &parent_settings.languages.json);

    assert_eq!(settings.linter.enabled, Some(true.into()));
    assert_eq!(settings.assist.enabled, Some(true.into()));
}

#[cfg(feature = "lang_md")]
#[test]
fn markdown_linter_override_respects_matching_and_language_precedence() {
    for enabled in [true, false] {
        for global_enabled in [None, Some(!enabled)] {
            let configuration = Configuration {
                markdown: Some(MarkdownConfiguration {
                    linter: Some(MarkdownLinterConfiguration {
                        enabled: Some((!enabled).into()),
                    }),
                    ..Default::default()
                }),
                overrides: Some(Overrides(vec![OverridePattern {
                    includes: Some(OverrideGlobs::Globs(Box::new([
                        biome_glob::NormalizedGlob::from_str("special/**").unwrap(),
                    ]))),
                    linter: global_enabled.map(|enabled| OverrideLinterConfiguration {
                        enabled: Some(enabled.into()),
                        ..Default::default()
                    }),
                    markdown: Some(MarkdownConfiguration {
                        linter: Some(MarkdownLinterConfiguration {
                            enabled: Some(enabled.into()),
                        }),
                        ..Default::default()
                    }),
                    ..Default::default()
                }])),
                ..Default::default()
            };
            let mut settings = Settings::default();
            settings
                .merge_with_configuration(configuration, None, vec![])
                .expect("valid configuration");

            assert_eq!(
                settings.override_settings.patterns[0]
                    .languages
                    .markdown
                    .linter
                    .enabled,
                Some(enabled.into())
            );
            assert_eq!(
                MarkdownLanguage::linter_enabled_for_file_path(
                    &settings,
                    Utf8Path::new("special/file.md"),
                ),
                enabled,
                "Markdown {enabled} must take precedence over global {global_enabled:?}"
            );
            assert_eq!(
                MarkdownLanguage::linter_enabled_for_file_path(&settings, Utf8Path::new("file.md")),
                !enabled
            );
        }
    }
}

#[cfg(feature = "lang_md")]
#[test]
fn markdown_linter_override_omission_preserves_earlier_setting() {
    for enabled in [true, false] {
        let overrides = [
            Some(MarkdownLinterConfiguration {
                enabled: Some(enabled.into()),
            }),
            None,
            Some(MarkdownLinterConfiguration::default()),
        ]
        .map(|linter| OverridePattern {
            includes: Some(OverrideGlobs::Globs(Box::new([
                biome_glob::NormalizedGlob::from_str("special/**").unwrap(),
            ]))),
            markdown: Some(MarkdownConfiguration {
                formatter: Some(MarkdownFormatterConfiguration::default()),
                linter,
                ..Default::default()
            }),
            ..Default::default()
        });
        let configuration = Configuration {
            markdown: Some(MarkdownConfiguration {
                linter: Some(MarkdownLinterConfiguration {
                    enabled: Some((!enabled).into()),
                }),
                ..Default::default()
            }),
            overrides: Some(Overrides(overrides.into())),
            ..Default::default()
        };
        let mut settings = Settings::default();
        settings
            .merge_with_configuration(configuration, None, vec![])
            .expect("valid configuration");

        for pattern in &settings.override_settings.patterns[1..] {
            assert_eq!(pattern.languages.markdown.linter.enabled, None);
        }
        assert_eq!(
            MarkdownLanguage::linter_enabled_for_file_path(
                &settings,
                Utf8Path::new("special/file.md"),
            ),
            enabled
        );
    }
}

#[test]
fn override_inherits_global_formatter_when_not_specified() {
    // the formatter should inherit from global settings instead of being disabled
    let configuration = Configuration {
        formatter: Some(FormatterConfiguration {
            enabled: Some(true.into()),
            ..FormatterConfiguration::default()
        }),
        linter: Some(LinterConfiguration {
            enabled: Some(true.into()),
            ..LinterConfiguration::default()
        }),
        overrides: Some(Overrides(vec![OverridePattern {
            includes: Some(OverrideGlobs::Globs(Box::new([
                biome_glob::NormalizedGlob::from_str("*.vue").unwrap(),
            ]))),
            // Override only specifies linter, not formatter
            linter: Some(OverrideLinterConfiguration {
                enabled: Some(false.into()),
                ..OverrideLinterConfiguration::default()
            }),
            ..OverridePattern::default()
        }])),
        ..Default::default()
    };

    let mut settings = Settings::default();
    settings
        .merge_with_configuration(configuration, None, vec![])
        .expect("valid configuration");

    // For .vue files, linter should be disabled (from override)
    let linter_enabled =
        JsLanguage::linter_enabled_for_file_path(&settings, Utf8Path::new("test.vue"));
    assert!(!linter_enabled, "Linter should be disabled for .vue files");

    // For .vue files, formatter should be enabled (inherited from global)
    let formatter_enabled =
        JsLanguage::formatter_enabled_for_file_path(&settings, Utf8Path::new("test.vue"));
    assert!(
        formatter_enabled,
        "Formatter should be enabled for .vue files (inherited from global)"
    );

    // For non .vue files, both should be enabled (from global)
    let linter_enabled_js =
        JsLanguage::linter_enabled_for_file_path(&settings, Utf8Path::new("test.js"));
    assert!(linter_enabled_js, "Linter should be enabled for .js files");

    let formatter_enabled_js =
        JsLanguage::formatter_enabled_for_file_path(&settings, Utf8Path::new("test.js"));
    assert!(
        formatter_enabled_js,
        "Formatter should be enabled for .js files"
    );
}

#[test]
fn html_parser_vue_only_applies_to_html_files() {
    let configuration = Configuration {
        html: Some(HtmlConfiguration {
            parser: Some(HtmlParserConfiguration {
                vue: Some(true.into()),
                ..HtmlParserConfiguration::default()
            }),
            ..HtmlConfiguration::default()
        }),
        ..Default::default()
    };

    let mut settings = Settings::default();
    settings
        .merge_with_configuration(configuration, None, vec![])
        .expect("valid configuration");

    let language = HtmlLanguage::lookup_settings(&settings.languages);

    let html_options = resolve_html_parse_options(
        &settings,
        &language.parser,
        Utf8Path::new("file.html"),
        HtmlFileSource::html(),
    );
    let astro_options = resolve_html_parse_options(
        &settings,
        &language.parser,
        Utf8Path::new("file.astro"),
        HtmlFileSource::astro(),
    );
    let svelte_options = resolve_html_parse_options(
        &settings,
        &language.parser,
        Utf8Path::new("file.svelte"),
        HtmlFileSource::svelte(),
    );

    assert_no_parse_diagnostics("<div v-if=\"show\"></div>", html_options);
    assert_has_parse_diagnostics("<div v-if=\"show\"></div>", astro_options);
    assert_has_parse_diagnostics("<div v-if=\"show\"></div>", svelte_options);
}

#[test]
fn test_module_graph_resolution_kind_from_scan_kind() {
    // Test all ScanKind variants map to correct ModuleGraphResolutionKind
    assert_eq!(
        ModuleGraphResolutionKind::from(&ScanKind::NoScanner),
        ModuleGraphResolutionKind::None
    );

    assert_eq!(
        ModuleGraphResolutionKind::from(&ScanKind::KnownFiles),
        ModuleGraphResolutionKind::None
    );

    assert_eq!(
        ModuleGraphResolutionKind::from(&ScanKind::TargetedKnownFiles {
            target_paths: vec![],
            descend_from_targets: false,
        }),
        ModuleGraphResolutionKind::None
    );

    assert_eq!(
        ModuleGraphResolutionKind::from(&ScanKind::ReferencedFiles),
        ModuleGraphResolutionKind::None
    );

    assert_eq!(
        ModuleGraphResolutionKind::from(&ScanKind::TargetedReferencedFiles {
            target_paths: vec![],
            descend_from_targets: false,
        }),
        ModuleGraphResolutionKind::None
    );

    assert_eq!(
        ModuleGraphResolutionKind::from(&ScanKind::Project),
        ModuleGraphResolutionKind::Modules
    );

    assert_eq!(
        ModuleGraphResolutionKind::from(&ScanKind::TypeAware),
        ModuleGraphResolutionKind::ModulesAndTypes
    );
}

#[test]
fn test_module_graph_resolution_kind_is_modules_and_types() {
    // Test is_modules_and_types predicate
    assert!(!ModuleGraphResolutionKind::None.is_modules_and_types());
    assert!(!ModuleGraphResolutionKind::Modules.is_modules_and_types());
    assert!(ModuleGraphResolutionKind::ModulesAndTypes.is_modules_and_types());
}

#[test]
fn test_type_aware_scan_enables_module_graph_type_inference() {
    // This test verifies that TypeAware scan kind results in type inference being enabled
    let type_aware_kind = ModuleGraphResolutionKind::from(&ScanKind::TypeAware);
    assert!(
        type_aware_kind.is_modules_and_types(),
        "TypeAware scan should enable type inference"
    );
}

#[test]
fn test_project_scan_disables_module_graph_type_inference() {
    // This test verifies that Project scan kind does NOT enable type inference
    let project_kind = ModuleGraphResolutionKind::from(&ScanKind::Project);
    assert!(
        !project_kind.is_modules_and_types(),
        "Project scan should NOT enable type inference"
    );
}

#[test]
fn vcs_ignore_whitelist_patterns_apply_to_child_paths() {
    let root = BiomePath::new("repo");
    let ignored_patterns = VcsIgnoredPatterns::Git {
        root: VcsIgnoredPatterns::git_ignore(
            &root,
            &["/*", "!/src", "!/biome.jsonc", "!/.gitignore"],
        )
        .unwrap(),
        nested: vec![],
    };

    assert!(!ignored_patterns.is_ignored(
        &BiomePath::new("repo/src/file.js"),
        false,
        IgnoreKind::Ancestors
    ));
    assert!(ignored_patterns.is_ignored(
        &BiomePath::new("repo/tests/file.js"),
        false,
        IgnoreKind::Ancestors
    ));
}

#[test]
fn nested_vcs_ignore_patterns_override_parent_patterns() {
    let root = BiomePath::new("repo");
    let mut ignored_patterns = VcsIgnoredPatterns::Git {
        root: VcsIgnoredPatterns::git_ignore(&root, &["*.js"]).unwrap(),
        nested: vec![],
    };
    ignored_patterns.insert_git_match(
        VcsIgnoredPatterns::git_ignore(&BiomePath::new("repo/src/generated"), &["keep.js"])
            .unwrap(),
    );
    ignored_patterns.insert_git_match(
        VcsIgnoredPatterns::git_ignore(&BiomePath::new("repo/src"), &["!keep.js", "dist/"])
            .unwrap(),
    );

    assert!(!ignored_patterns.is_ignored(
        &BiomePath::new("repo/src/keep.js"),
        false,
        IgnoreKind::Ancestors
    ));
    assert!(ignored_patterns.is_ignored(
        &BiomePath::new("repo/src/generated/keep.js"),
        false,
        IgnoreKind::Ancestors
    ));
    assert!(ignored_patterns.is_ignored(
        &BiomePath::new("repo/src/dist/file.css"),
        false,
        IgnoreKind::Ancestors
    ));
    assert!(ignored_patterns.is_ignored(
        &BiomePath::new("repo/other.js"),
        false,
        IgnoreKind::Ancestors
    ));
}

#[test]
fn nested_vcs_whitelist_cannot_reinclude_file_below_ignored_parent() {
    let root = BiomePath::new("repo");
    let mut ignored_patterns = VcsIgnoredPatterns::Git {
        root: VcsIgnoredPatterns::git_ignore(&root, &["ignored/"]).unwrap(),
        nested: vec![],
    };
    ignored_patterns.insert_git_match(
        VcsIgnoredPatterns::git_ignore(&BiomePath::new("repo/ignored"), &["!file.js"]).unwrap(),
    );

    assert!(ignored_patterns.is_ignored(
        &BiomePath::new("repo/ignored/file.js"),
        false,
        IgnoreKind::Ancestors
    ));
}

#[test]
fn nested_vcs_directory_whitelist_does_not_reinclude_files_matched_by_parent_rules() {
    let mut ignored_patterns = VcsIgnoredPatterns::Git {
        root: VcsIgnoredPatterns::git_ignore(&BiomePath::new("/repo"), &["*.js"]).unwrap(),
        nested: vec![],
    };
    ignored_patterns.insert_git_match(
        VcsIgnoredPatterns::git_ignore(&BiomePath::new("/repo/pkg"), &["*.css", "!src/"]).unwrap(),
    );
    ignored_patterns.insert_git_match(
        VcsIgnoredPatterns::git_ignore(&BiomePath::new("/repo/pkg/src"), &["!b/"]).unwrap(),
    );

    assert!(!ignored_patterns.is_ignored(
        &BiomePath::new("/repo/pkg/src"),
        true,
        IgnoreKind::Ancestors
    ));
    assert!(!ignored_patterns.is_ignored(
        &BiomePath::new("/repo/pkg/src/file.json"),
        false,
        IgnoreKind::Ancestors
    ));
    assert!(ignored_patterns.is_ignored(
        &BiomePath::new("/repo/pkg/src/file.js"),
        false,
        IgnoreKind::Ancestors
    ));
    assert!(ignored_patterns.is_ignored(
        &BiomePath::new("/repo/pkg/src/b/file.css"),
        false,
        IgnoreKind::Ancestors
    ));
}

#[test]
fn relative_vcs_root_is_stripped_once() {
    let ignored_patterns = VcsIgnoredPatterns::Git {
        root: VcsIgnoredPatterns::git_ignore(&BiomePath::new("lib"), &["/lib/file.js", "/rary"])
            .unwrap(),
        nested: vec![],
    };

    assert!(ignored_patterns.is_ignored(
        &BiomePath::new("lib/lib/file.js"),
        false,
        IgnoreKind::Ancestors
    ));
    assert!(!ignored_patterns.is_ignored(
        &BiomePath::new("lib/library/file.js"),
        false,
        IgnoreKind::Ancestors
    ));
}

fn resolve_html_parse_options(
    settings: &Settings,
    parser: &<HtmlLanguage as ServiceLanguage>::ParserSettings,
    path: &Utf8Path,
    file_source: HtmlFileSource,
) -> HtmlParserOptions {
    HtmlLanguage::resolve_parse_options(
        &settings.override_settings,
        parser,
        &BiomePath::new(Utf8PathBuf::from(path)),
        &DocumentFileSource::from(file_source),
    )
}

fn assert_has_parse_diagnostics(source: &str, options: HtmlParserOptions) {
    let parse = parse_html(source, options);
    assert!(
        !parse.diagnostics().is_empty(),
        "expected parsing to fail, but it succeeded"
    );
}

fn assert_no_parse_diagnostics(source: &str, options: HtmlParserOptions) {
    let parse = parse_html(source, options);
    assert!(
        parse.diagnostics().is_empty(),
        "expected parsing to succeed, got diagnostics: {:?}",
        parse.diagnostics()
    );
}
