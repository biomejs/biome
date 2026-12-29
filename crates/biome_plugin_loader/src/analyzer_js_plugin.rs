use std::fmt::{Debug, Formatter};
use std::ops::DerefMut;
use std::sync::Arc;

use boa_engine::{JsError, JsNativeError, JsResult, JsValue};
use camino::{Utf8Path, Utf8PathBuf};

use biome_analyze::{
    AnalyzerPlugin, PluginDiagnosticEntry, PluginEvalResult, PluginTargetLanguage, RuleDiagnostic,
    ServiceBag,
};
use biome_console::markup;
use biome_diagnostics::{Severity, category};
use biome_grit_patterns::{
    CompilePatternOptions, GritQuery, GritTargetFile, GritTargetLanguage, GritTargetLanguageNode,
    compile_pattern_with_options,
};
use biome_js_runtime::{JsExecContext, JsModuleSources, JsPluginRule};
use biome_js_syntax::{JsSyntaxElement, JsSyntaxNode};
use biome_languages::JsFileSource;
use biome_parser::{AnyParse, NodeParse};
use biome_resolver::FsWithResolverProxy;
use biome_rowan::{AnySyntaxNode, RawSyntaxKind, SyntaxKind};
use biome_text_size::TextRange;

use crate::PluginDiagnostic;
use crate::PluginIncludes;
use crate::thread_local::ThreadLocalCell;

/// Already loaded plugin in a thread.
/// These values can't be shared with another threads.
struct LoadedPlugin {
    ctx: JsExecContext,
    rules: Vec<LoadedRule>,
}

struct LoadedRule {
    rule: JsPluginRule,
    grit: Option<GritQuery>,
}

fn load_plugin(
    sources: Arc<JsModuleSources>,
    path: &Utf8Path,
) -> Result<LoadedPlugin, PluginDiagnostic> {
    let mut ctx = JsExecContext::new(sources)?;
    let module = ctx.import_module(path)?;
    let rules = ctx.load_rules(&module)?;

    if rules.is_empty() {
        return Err(JsError::from(
            JsNativeError::typ()
                .with_message("The plugin must export at least one rule created with defineRule()"),
        )
        .into());
    }

    let mut loaded_rules = Vec::with_capacity(rules.len());
    for rule in rules {
        let grit = match &rule.grit {
            Some(pattern) => {
                let options = CompilePatternOptions::default()
                    .as_node_selector()
                    .with_path(path);
                let query = compile_pattern_with_options(pattern, options)?;
                if !matches!(query.language, GritTargetLanguage::JsTargetLanguage(_)) {
                    return Err(PluginDiagnostic::unsupported_rule_format(markup! {
                        "The Grit query of rule "<Emphasis>{&rule.name}</Emphasis>" targets a language other than JavaScript."
                    }));
                }
                Some(query)
            }
            None => None,
        };

        loaded_rules.push(LoadedRule { rule, grit });
    }

    Ok(LoadedPlugin {
        ctx,
        rules: loaded_rules,
    })
}

fn collect_rule_entries(
    ctx: &mut JsExecContext,
    name: &str,
    result: JsResult<JsValue>,
    entries: &mut Vec<PluginDiagnosticEntry>,
) {
    // Drain the diagnostics even on errors, so a failed rule can't leak its
    // diagnostics into the next one.
    let mut diagnostics = ctx.pull_diagnostics();

    if let Err(err) = result {
        diagnostics.push(PluginDiagnosticEntry {
            diagnostic: RuleDiagnostic::new(
                category!("plugin"),
                None::<TextRange>,
                markup!("Rule "<Emphasis>{name}</Emphasis>" errored: "<Error>{err.to_string()}</Error>),
            )
            .with_severity(Severity::Error),
            action: None,
        });
    }

    entries.extend(diagnostics.into_iter().map(|entry| PluginDiagnosticEntry {
        diagnostic: entry.diagnostic.subcategory(name.to_string()),
        action: entry.action,
    }));
}

/// A JS analyzer plugin.
/// As the JS engine is intended to run in single thread, plugins are lazily loaded in each thread
/// just before executing it.
pub struct AnalyzerJsPlugin {
    sources: Arc<JsModuleSources>,
    path: Utf8PathBuf,
    name: Option<Box<str>>,
    loaded: ThreadLocalCell<LoadedPlugin>,

    /// The union of the syntax kinds queried by the rules of the plugin.
    /// Extracted once at load time, since `query()` can be called from threads
    /// that haven't loaded the plugin yet.
    kinds: Vec<RawSyntaxKind>,
    requires_semantic_model: bool,

    /// Glob patterns that restrict which files this plugin runs on.
    /// `None` means the plugin runs on all files.
    includes: Option<PluginIncludes>,
}

impl Debug for AnalyzerJsPlugin {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AnalyzerJsPlugin")
            .field("path", &self.path)
            .finish_non_exhaustive()
    }
}

impl AnalyzerJsPlugin {
    pub fn load(
        fs: Arc<dyn FsWithResolverProxy>,
        path: &Utf8Path,
        includes: Option<PluginIncludes>,
    ) -> Result<Self, PluginDiagnostic> {
        Self::load_from_sources(Arc::new(JsModuleSources::new(fs)), path, includes)
    }

    /// Loads the plugin at `path`, reading its modules from `sources`.
    pub(crate) fn load_from_sources(
        sources: Arc<JsModuleSources>,
        path: &Utf8Path,
        includes: Option<PluginIncludes>,
    ) -> Result<Self, PluginDiagnostic> {
        // Load the plugin in the main thread here to catch errors while loading,
        // and to extract the queried kinds.
        let plugin = load_plugin(sources.clone(), path)?;

        let mut kinds: Vec<RawSyntaxKind> = plugin
            .rules
            .iter()
            .flat_map(|rule| &rule.rule.kinds)
            .map(|kind| kind.to_raw())
            .collect();
        kinds.sort_unstable_by_key(|kind| kind.0);
        kinds.dedup();

        Ok(Self {
            sources,
            path: path.to_owned(),
            name: None,
            loaded: ThreadLocalCell::new(),
            kinds,
            requires_semantic_model: plugin.rules.iter().any(|rule| rule.rule.requires_semantic),
            includes,
        })
    }

    pub(crate) fn with_name(mut self, name: impl Into<Box<str>>) -> Self {
        self.name = Some(name.into());
        self
    }
}

impl AnalyzerPlugin for AnalyzerJsPlugin {
    fn name(&self) -> &str {
        self.name
            .as_deref()
            .or_else(|| self.path.file_stem())
            .unwrap_or("anonymous")
    }

    fn language(&self) -> PluginTargetLanguage {
        PluginTargetLanguage::JavaScript
    }

    fn applies_to_file(&self, path: &Utf8Path) -> bool {
        self.includes
            .as_ref()
            .is_none_or(|includes| includes.matches(path))
    }

    fn query(&self) -> Vec<RawSyntaxKind> {
        self.kinds.clone()
    }

    fn requires_semantic_model(&self) -> bool {
        self.requires_semantic_model
    }

    fn evaluate(
        &self,
        node: AnySyntaxNode,
        path: Utf8PathBuf,
        services: &ServiceBag,
    ) -> PluginEvalResult {
        let Some(source_type) = services.get_service::<JsFileSource>() else {
            return PluginEvalResult {
                entries: vec![PluginDiagnosticEntry {
                    diagnostic: RuleDiagnostic::new(
                        category!("plugin"),
                        None::<TextRange>,
                        markup!(
                            "Could not run the plugin because the analyzed file's source type is unavailable."
                        ),
                    )
                    .with_severity(Severity::Error),
                    action: None,
                }],
            };
        };
        let mut plugin = match self
            .loaded
            .get_mut_or_try_init(|| load_plugin(self.sources.clone(), &self.path))
        {
            Ok(plugin) => plugin,
            Err(err) => {
                return PluginEvalResult {
                    entries: vec![PluginDiagnosticEntry {
                        diagnostic: RuleDiagnostic::new(
                            category!("plugin"),
                            None::<TextRange>,
                            markup!("Could not load the plugin: "<Error>{err.to_string()}</Error>),
                        )
                        .with_severity(Severity::Error),
                        action: None,
                    }],
                };
            }
        };

        let LoadedPlugin { ctx, rules } = plugin.deref_mut();

        let Some(node) = node.downcast_ref::<JsSyntaxNode>().cloned() else {
            return PluginEvalResult {
                entries: vec![PluginDiagnosticEntry {
                    diagnostic: RuleDiagnostic::new(
                        category!("plugin"),
                        None::<TextRange>,
                        markup!("Could not pass the AST to the plugin"),
                    )
                    .with_severity(Severity::Error),
                    action: None,
                }],
            };
        };

        let kind = node.kind();
        let mut entries = Vec::new();

        for loaded_rule in rules.iter().filter(|rule| rule.rule.kinds.contains(&kind)) {
            let name = self.name.as_deref().unwrap_or(&loaded_rule.rule.name);

            if let Some(query) = &loaded_rule.grit {
                // Grit rules query the file root because the pattern searches the
                // whole tree, and the analyzer invokes us once per root kind.
                let Some(root) = node.as_send() else {
                    continue;
                };
                let file = GritTargetFile::new(
                    path.clone(),
                    AnyParse::Node(NodeParse::new(root, Vec::new())),
                );
                match query.find_matches(file) {
                    Ok(matches) => {
                        for matched in matches {
                            let GritTargetLanguageNode::JsLanguage(element) = matched else {
                                continue;
                            };
                            let result = ctx.call_rule(
                                &loaded_rule.rule,
                                element,
                                &path,
                                *source_type,
                                services,
                            );
                            collect_rule_entries(ctx, name, result, &mut entries);
                        }
                    }
                    Err(err) => entries.push(PluginDiagnosticEntry {
                        diagnostic: RuleDiagnostic::new(
                            category!("plugin"),
                            None::<TextRange>,
                            markup!(
                                "The Grit query of rule "<Emphasis>{name}</Emphasis>" failed: "<Error>{err.to_string()}</Error>
                            ),
                        )
                        .with_severity(Severity::Error),
                        action: None,
                    }),
                }
            } else {
                let result = ctx.call_rule(
                    &loaded_rule.rule,
                    JsSyntaxElement::Node(node.clone()),
                    &path,
                    *source_type,
                    services,
                );
                collect_rule_entries(ctx, name, result, &mut entries);
            }
        }

        PluginEvalResult { entries }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_utils::snapshot_content;
    use biome_diagnostics::advice::CodeSuggestionAdvice;
    use biome_diagnostics::{
        Diagnostic, DiagnosticExt, Error, PrintDescription, print_diagnostic_to_string,
    };
    use biome_fs::MemoryFileSystem;
    use biome_glob::NormalizedGlob;
    use biome_js_parser::JsParserOptions;
    use biome_js_syntax::JsSyntaxKind;
    use boa_engine::JsValue;

    pub(super) fn services(source_type: JsFileSource) -> ServiceBag {
        let mut services = ServiceBag::default();
        services.insert_service(source_type);
        services
    }

    #[test]
    fn throwing_rule_reports_error_severity() {
        let plugin = load_test_plugin_from_source(
            "/plugin.js",
            r#"import { ast, defineRule } from "@biomejs/runtime/plugin";
            export const boom = defineRule({
                query: ast("JS_MODULE"),
                run() {
                    throw new Error("boom");
                },
            });"#,
            None,
        );
        let parse = biome_js_parser::parse(
            "console.log('hello');",
            JsFileSource::js_module(),
            JsParserOptions::default(),
        );
        let result = plugin.evaluate(
            parse.syntax().into(),
            "/file.js".into(),
            &services(JsFileSource::js_module()),
        );
        let [entry] = result.entries.as_slice() else {
            panic!("{result:?}");
        };
        assert!(
            PrintDescription(&entry.diagnostic)
                .to_string()
                .contains("Rule boom errored: Error: boom")
        );
        assert_eq!(entry.diagnostic.severity(), Severity::Error);
    }

    #[test]
    fn missing_source_type_reports_error_severity() {
        let plugin = load_test_plugin_from_source(
            "/plugin.js",
            r#"import { ast, defineRule } from "@biomejs/runtime/plugin";
            export const noop = defineRule({
                query: ast("JS_MODULE"),
                run() {},
            });"#,
            None,
        );
        let parse = biome_js_parser::parse(
            "console.log('hello');",
            JsFileSource::js_module(),
            JsParserOptions::default(),
        );
        let result = plugin.evaluate(
            parse.syntax().into(),
            "/file.js".into(),
            &ServiceBag::default(),
        );
        let [entry] = result.entries.as_slice() else {
            panic!("{result:?}");
        };
        assert_eq!(entry.diagnostic.severity(), Severity::Error);
    }

    #[test]
    fn rule_context_represents_source_type() {
        use biome_languages::javascript::{
            JsEmbeddingKind, LanguageVersion, SvelteEmbeddingKind, SvelteFileKind,
        };

        let plugin = load_test_plugin_from_source(
            "/plugin.js",
            r#"import { ast, defineRule, registerDiagnostic } from "@biomejs/runtime/plugin";
            export const sourceMode = defineRule({
                query: ast("JS_MODULE", "JS_SCRIPT", "TS_DECLARATION_MODULE"),
                run(root, context) {
                    const source = context.sourceType;
                    registerDiagnostic(root, "information", JSON.stringify([
                        source.language, source.variant, source.moduleKind,
                        source.version, source.embeddingKind,
                    ]));
                },
            });"#,
            None,
        );
        for (source, expected) in [
            (
                JsFileSource::js_module(),
                r#"[{"kind":"javascript"},"standard","module","es2022",{"kind":"none"}]"#,
            ),
            (
                JsFileSource::js_script(),
                r#"[{"kind":"javascript"},"standard","script","es2022",{"kind":"none"}]"#,
            ),
            (
                JsFileSource::jsx(),
                r#"[{"kind":"javascript"},"jsx","module","es2022",{"kind":"none"}]"#,
            ),
            (
                JsFileSource::ts(),
                r#"[{"kind":"typescript","definitionFile":false},"standard","module","es2022",{"kind":"none"}]"#,
            ),
            (
                JsFileSource::ts_restricted(),
                r#"[{"kind":"typescript","definitionFile":false},"standardRestricted","module","es2022",{"kind":"none"}]"#,
            ),
            (
                JsFileSource::tsx(),
                r#"[{"kind":"typescript","definitionFile":false},"jsx","module","es2022",{"kind":"none"}]"#,
            ),
            (
                JsFileSource::d_ts(),
                r#"[{"kind":"typescript","definitionFile":true},"standard","module","es2022",{"kind":"none"}]"#,
            ),
            (
                JsFileSource::js_module().with_version(LanguageVersion::ESNext),
                r#"[{"kind":"javascript"},"standard","module","esNext",{"kind":"none"}]"#,
            ),
            (
                JsFileSource::js_module().with_embedding_kind(JsEmbeddingKind::Astro {
                    frontmatter: true,
                    is_class_attribute: false,
                }),
                r#"[{"kind":"javascript"},"standard","module","es2022",{"kind":"astro","frontmatter":true,"isClassAttribute":false}]"#,
            ),
            (
                JsFileSource::js_module().with_embedding_kind(JsEmbeddingKind::Astro {
                    frontmatter: false,
                    is_class_attribute: true,
                }),
                r#"[{"kind":"javascript"},"standard","module","es2022",{"kind":"astro","frontmatter":false,"isClassAttribute":true}]"#,
            ),
            (
                JsFileSource::js_module().with_embedding_kind(JsEmbeddingKind::Vue {
                    is_class_attribute: false,
                    setup: true,
                    is_source: true,
                    event_handler: false,
                    allow_statements: true,
                    slot_props: false,
                    generics_list: false,
                }),
                r#"[{"kind":"javascript"},"standard","module","es2022",{"kind":"vue","setup":true,"isSource":true,"eventHandler":false}]"#,
            ),
            (
                JsFileSource::js_module().with_embedding_kind(JsEmbeddingKind::Vue {
                    is_class_attribute: false,
                    setup: false,
                    is_source: false,
                    event_handler: true,
                    allow_statements: false,
                    slot_props: false,
                    generics_list: false,
                }),
                r#"[{"kind":"javascript"},"standard","module","es2022",{"kind":"vue","setup":false,"isSource":false,"eventHandler":true}]"#,
            ),
            (
                JsFileSource::js_module().with_embedding_kind(JsEmbeddingKind::Svelte {
                    is_module_script: false,
                    is_class_attribute: false,
                    file_kind: SvelteFileKind::SourceModule,
                    embedding_kind: SvelteEmbeddingKind::Source,
                }),
                r#"[{"kind":"javascript"},"standard","module","es2022",{"kind":"svelte","fileKind":"sourceModule","embeddingKind":"source"}]"#,
            ),
            (
                JsFileSource::js_module().with_embedding_kind(JsEmbeddingKind::Svelte {
                    is_module_script: false,
                    is_class_attribute: false,
                    file_kind: SvelteFileKind::Component,
                    embedding_kind: SvelteEmbeddingKind::Expression,
                }),
                r#"[{"kind":"javascript"},"standard","module","es2022",{"kind":"svelte","fileKind":"component","embeddingKind":"expression"}]"#,
            ),
            (
                JsFileSource::js_module().with_embedding_kind(JsEmbeddingKind::Svelte {
                    is_module_script: false,
                    is_class_attribute: false,
                    file_kind: SvelteFileKind::Component,
                    embedding_kind: SvelteEmbeddingKind::TextInterpolation,
                }),
                r#"[{"kind":"javascript"},"standard","module","es2022",{"kind":"svelte","fileKind":"component","embeddingKind":"textInterpolation"}]"#,
            ),
            (
                JsFileSource::js_module().with_embedding_kind(JsEmbeddingKind::Svelte {
                    is_module_script: false,
                    is_class_attribute: false,
                    file_kind: SvelteFileKind::Component,
                    embedding_kind: SvelteEmbeddingKind::SnippetSignature,
                }),
                r#"[{"kind":"javascript"},"standard","module","es2022",{"kind":"svelte","fileKind":"component","embeddingKind":"snippetSignature"}]"#,
            ),
            (
                JsFileSource::js_module().with_embedding_kind(JsEmbeddingKind::Svelte {
                    is_module_script: false,
                    is_class_attribute: false,
                    file_kind: SvelteFileKind::Component,
                    embedding_kind: SvelteEmbeddingKind::LegacyConst,
                }),
                r#"[{"kind":"javascript"},"standard","module","es2022",{"kind":"svelte","fileKind":"component","embeddingKind":"legacyConst"}]"#,
            ),
            (
                JsFileSource::js_module().with_embedding_kind(JsEmbeddingKind::Svelte {
                    is_module_script: false,
                    is_class_attribute: false,
                    file_kind: SvelteFileKind::Component,
                    embedding_kind: SvelteEmbeddingKind::Declaration,
                }),
                r#"[{"kind":"javascript"},"standard","module","es2022",{"kind":"svelte","fileKind":"component","embeddingKind":"declaration"}]"#,
            ),
            (
                JsFileSource::ts().with_embedding_kind(JsEmbeddingKind::Svelte {
                    is_module_script: false,
                    is_class_attribute: false,
                    file_kind: SvelteFileKind::Component,
                    embedding_kind: SvelteEmbeddingKind::Generics,
                }),
                r#"[{"kind":"typescript","definitionFile":false},"standard","module","es2022",{"kind":"svelte","fileKind":"component","embeddingKind":"generics"}]"#,
            ),
        ] {
            let parse = biome_js_parser::parse(
                "",
                source.with_embedding_kind(JsEmbeddingKind::None),
                JsParserOptions::default(),
            );
            let result =
                plugin.evaluate(parse.syntax().into(), "/file.js".into(), &services(source));
            let [entry] = result.entries.as_slice() else {
                panic!("expected one diagnostic for {source:?}: {result:?}");
            };
            assert_eq!(PrintDescription(&entry.diagnostic).to_string(), expected);
        }
    }

    #[test]
    fn rule_context_is_readonly_and_retains_its_file() {
        let plugin = load_test_plugin_from_source(
            "/plugin.js",
            r#"import { ast, defineRule, registerDiagnostic } from "@biomejs/runtime/plugin";
            let saved;
            export const contextValues = defineRule({
                query: ast("JS_MODULE"),
                run(root, context) {
                    const objects = [context, context.sourceType,
                        context.sourceType.language, context.sourceType.embeddingKind];
                    const readonly = objects.every(object => Object.keys(object).every(key =>
                        !Reflect.set(object, key, null) &&
                        !Reflect.deleteProperty(object, key) &&
                        !Reflect.defineProperty(object, key, { value: null })
                    ));
                    registerDiagnostic(root, "information", JSON.stringify([
                        context, saved, readonly,
                    ]));
                    saved = context;
                },
            });"#,
            None,
        );
        let mut previous = serde_json::Value::Null;
        for (path, source, language) in [
            (
                "/src/café.js",
                JsFileSource::js_module(),
                serde_json::json!({"kind": "javascript"}),
            ),
            (
                "relative/文件.ts",
                JsFileSource::ts(),
                serde_json::json!({"kind": "typescript", "definitionFile": false}),
            ),
        ] {
            let parse = biome_js_parser::parse("", source, JsParserOptions::default());
            let result = plugin.evaluate(parse.syntax().into(), path.into(), &services(source));
            let [entry] = result.entries.as_slice() else {
                panic!("expected one diagnostic: {result:?}");
            };
            let current = serde_json::json!({
                "filePath": path,
                "sourceType": {
                    "language": language, "variant": "standard", "moduleKind": "module",
                    "version": "es2022", "embeddingKind": { "kind": "none" },
                },
            });
            let actual: serde_json::Value =
                serde_json::from_str(&PrintDescription(&entry.diagnostic).to_string()).unwrap();
            assert_eq!(actual, serde_json::json!([current, previous, true]));
            previous = current;
        }
    }

    #[test]
    fn rule_context_receives_analyzer_services_for_descendants() {
        use biome_analyze::{AnalysisFilter, AnalyzerOptions, ControlFlow, Never};
        use biome_js_analyze::JsAnalyzerServices;

        let plugin = load_test_plugin_from_source(
            "/plugin.js",
            r#"import { ast, defineRule, registerDiagnostic } from "@biomejs/runtime/plugin";
            export const contextValues = defineRule({
                query: ast("JS_VARIABLE_STATEMENT"),
                run(node, context) {
                    registerDiagnostic(node, "information",
                        `${context.filePath}|${context.sourceType.language.kind}|${context.sourceType.variant}`);
                },
            });"#,
            None,
        );
        let source = JsFileSource::tsx();
        let parse =
            biome_js_parser::parse("let value: number;", source, JsParserOptions::default());
        assert!(!parse.has_errors());
        let mut options = AnalyzerOptions::default();
        options.file_path = "/component.js".into();
        let plugins: Vec<Arc<Box<dyn AnalyzerPlugin>>> = vec![Arc::new(Box::new(plugin))];
        let mut messages = Vec::new();
        let (_, diagnostics) = biome_js_analyze::analyze(
            &parse.tree(),
            AnalysisFilter {
                enabled_rules: Some(&[]),
                ..AnalysisFilter::default()
            },
            &options,
            &plugins,
            JsAnalyzerServices::default().with_source_type(source),
            |signal| {
                if let Some(diagnostic) = signal.diagnostic() {
                    messages.push(PrintDescription(&diagnostic).to_string());
                }
                ControlFlow::<Never>::Continue(())
            },
        );
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        assert_eq!(messages, ["/component.js|typescript|jsx"]);
    }

    /// Renders the diagnostics of a single evaluation the same way the CLI does, by attaching the
    /// path and the content of the analyzed file so the code frame can be printed.
    pub(super) fn render_diagnostics(path: &str, source: &str, result: PluginEvalResult) -> String {
        result
            .entries
            .into_iter()
            .map(|entry| {
                let mut diagnostic = entry.diagnostic;
                if let Some(action) = entry.action {
                    diagnostic = diagnostic.with_advices(CodeSuggestionAdvice {
                        applicability: action.applicability,
                        msg: markup!({ action.message }).to_owned(),
                        suggestion: action.text_edit,
                    });
                }
                print_diagnostic_to_string(
                    &Error::from(diagnostic)
                        .with_file_path(path)
                        .with_file_source_code(source.to_string()),
                )
            })
            .collect()
    }

    pub(super) fn snap_diagnostics(
        test_name: &str,
        plugin_path: &str,
        plugin_source: &str,
        inputs: &[(&str, &str)],
        mut diagnostics: String,
    ) {
        for path in std::iter::once(plugin_path).chain(inputs.iter().map(|(path, _)| *path)) {
            diagnostics = diagnostics.replace(&path.replace('/', "\\"), &path.replace('\\', "/"));
        }
        let content = snapshot_content(&[(plugin_path, plugin_source)], inputs, &diagnostics);

        insta::with_settings!({
            prepend_module_to_snapshot => false,
        }, {
            insta::assert_snapshot!(test_name, content);
        });
    }

    pub(super) fn load_test_plugin_from_source(
        path: &str,
        source: &str,
        includes: Option<&[NormalizedGlob]>,
    ) -> AnalyzerJsPlugin {
        let fs = MemoryFileSystem::default();
        fs.insert(path.into(), source);
        let fs = Arc::new(fs) as Arc<dyn FsWithResolverProxy>;
        let includes = includes.map(|globs| PluginIncludes::new(Utf8Path::new("/project"), globs));
        AnalyzerJsPlugin::load(fs, path.into(), includes).unwrap()
    }

    fn load_test_plugin(includes: Option<&[NormalizedGlob]>) -> AnalyzerJsPlugin {
        load_test_plugin_from_source(
            "/plugin.js",
            r#"import { ast, defineRule, registerDiagnostic } from "@biomejs/runtime/plugin";
            export const useMyPlugin = defineRule({
                query: ast("JS_MODULE"),
                run(root) {
                    registerDiagnostic(root, "information", "Hello, world!");
                },
            });"#,
            includes,
        )
    }

    #[test]
    fn name_is_derived_from_the_plugin_file() {
        let plugin = load_test_plugin(None);
        assert_eq!(plugin.name(), "plugin");
    }

    #[test]
    fn applies_to_all_files_without_includes() {
        let plugin = load_test_plugin(None);
        assert!(plugin.applies_to_file(Utf8Path::new("src/main.ts")));
        assert!(plugin.applies_to_file(Utf8Path::new("test/foo.js")));
    }

    #[test]
    fn applies_to_matching_files_with_includes() {
        let globs: Vec<NormalizedGlob> = vec!["src/**/*.ts".parse().unwrap()];
        let plugin = load_test_plugin(Some(&globs));
        assert!(plugin.applies_to_file(Utf8Path::new("src/main.ts")));
        assert!(plugin.applies_to_file(Utf8Path::new("src/nested/file.ts")));
    }

    #[test]
    fn rejects_non_matching_files_with_includes() {
        let globs: Vec<NormalizedGlob> = vec!["src/**/*.ts".parse().unwrap()];
        let plugin = load_test_plugin(Some(&globs));
        assert!(!plugin.applies_to_file(Utf8Path::new("test/foo.ts")));
        assert!(!plugin.applies_to_file(Utf8Path::new("src/main.js")));
    }

    #[test]
    fn matches_globs_relative_to_base_path() {
        let globs: Vec<NormalizedGlob> = vec!["src/**/*.ts".parse().unwrap()];
        let plugin = load_test_plugin(Some(&globs));
        assert!(plugin.applies_to_file(Utf8Path::new("/project/src/main.ts")));
        assert!(!plugin.applies_to_file(Utf8Path::new("/project/packages/src/main.ts")));
        assert!(!plugin.applies_to_file(Utf8Path::new("/other/src/main.ts")));
    }

    /// The AST is exposed through lazy getters installed on the prototype of each kind, so the
    /// fields are only cast when the plugin accesses them.
    #[test]
    fn passes_the_matched_node_to_run() {
        let plugin = load_test_plugin_from_source(
            "/plugin.js",
            r#"import { ast, defineRule, registerDiagnostic } from "@biomejs/runtime/plugin";
            export const useMyPlugin = defineRule({
                query: ast("JS_MODULE"),
                run(root) {
                    const descriptor = Object.getOwnPropertyDescriptor(
                        Object.getPrototypeOf(root),
                        "items",
                    );
                    const hasUnknownField = "unknownField" in root;
                    registerDiagnostic(
                        root,
                        "information",
                        `${root.kind}|${typeof descriptor.get}|${Object.prototype.hasOwnProperty.call(root, "items")}|${hasUnknownField}`,
                    );
                },
            });"#,
            None,
        );
        let parse = biome_js_parser::parse(
            "let foo;",
            JsFileSource::js_module(),
            JsParserOptions::default(),
        );

        let result = plugin.evaluate(
            parse.syntax().into(),
            "/file.js".into(),
            &services(JsFileSource::js_module()),
        );

        let [entry] = result.entries.as_slice() else {
            panic!("expected a single diagnostic, got {result:?}");
        };

        assert_eq!(
            PrintDescription(&entry.diagnostic).to_string(),
            // kind | the `items` field is a getter | it isn't an own property | unknown fields
            // aren't exposed
            "JS_MODULE|function|false|false"
        );
    }

    #[test]
    fn traverses_parents_and_ancestors_of_queried_descendants() {
        let plugin = load_test_plugin_from_source(
            "/plugin.js",
            r#"import { ast, defineRule, registerDiagnostic } from "@biomejs/runtime/plugin";
            export const ancestry = defineRule({
                query: ast("JS_EXPRESSION_STATEMENT", "JS_NUMBER_LITERAL_EXPRESSION", "JS_YIELD_ARGUMENT"),
                run(node) {
                    const ancestors = node.ancestors();
                    if (!Array.isArray(ancestors)) throw new Error("Expected an array");
                    const kinds = ancestors.map(ancestor => ancestor.kind).join(",");
                    let parent = node.parent;
                    for (const ancestor of ancestors) {
                        if (parent?.kind !== ancestor.kind || parent.text !== ancestor.text) {
                            throw new Error("Parent chain differs from ancestors");
                        }
                        parent = parent.parent;
                    }
                    if (parent !== undefined) throw new Error("Parent chain must end at the root");
                    const fresh = node.ancestors();
                    if (fresh === ancestors) throw new Error("Expected a fresh array");
                    ancestors.length = 0;
                    if (fresh.map(ancestor => ancestor.kind).join(",") !== kinds ||
                        node.ancestors().map(ancestor => ancestor.kind).join(",") !== kinds) {
                        throw new Error("Mutating an array changed the ancestry");
                    }
                    registerDiagnostic(node, "information", kinds);
                },
            });"#,
            None,
        );

        for (content, kind, malformed, expected) in [
            (
                "{ call(); }",
                JsSyntaxKind::JS_EXPRESSION_STATEMENT,
                false,
                "JS_STATEMENT_LIST,JS_BLOCK_STATEMENT,JS_MODULE_ITEM_LIST,JS_MODULE",
            ),
            (
                "call(1, 2);",
                JsSyntaxKind::JS_NUMBER_LITERAL_EXPRESSION,
                false,
                "JS_CALL_ARGUMENT_LIST,JS_CALL_ARGUMENTS,JS_CALL_EXPRESSION,JS_EXPRESSION_STATEMENT,JS_MODULE_ITEM_LIST,JS_MODULE",
            ),
            (
                "call((1));",
                JsSyntaxKind::JS_NUMBER_LITERAL_EXPRESSION,
                false,
                "JS_PARENTHESIZED_EXPRESSION,JS_CALL_ARGUMENT_LIST,JS_CALL_ARGUMENTS,JS_CALL_EXPRESSION,JS_EXPRESSION_STATEMENT,JS_MODULE_ITEM_LIST,JS_MODULE",
            ),
            (
                "yield 10;",
                JsSyntaxKind::JS_YIELD_ARGUMENT,
                true,
                "JS_BOGUS_EXPRESSION,JS_EXPRESSION_STATEMENT,JS_MODULE_ITEM_LIST,JS_MODULE",
            ),
        ] {
            let parse = biome_js_parser::parse(
                content,
                JsFileSource::js_module(),
                JsParserOptions::default(),
            );
            assert_eq!(parse.has_errors(), malformed, "{content}");
            let node = parse
                .syntax()
                .descendants()
                .find(|node| node.kind() == kind)
                .unwrap();
            let result = plugin.evaluate(
                node.into(),
                "/file.js".into(),
                &services(JsFileSource::js_module()),
            );
            let [entry] = result.entries.as_slice() else {
                panic!("expected a single diagnostic for {content}, got {result:?}");
            };
            assert_eq!(
                PrintDescription(&entry.diagnostic).to_string(),
                expected,
                "{content}"
            );
        }
    }

    #[test]
    fn reports_ancestor_ranges_from_child_access() {
        let plugin = load_test_plugin_from_source(
            "/plugin.js",
            r#"import { ast, defineRule, registerDiagnostic } from "@biomejs/runtime/plugin";
            export const ancestry = defineRule({
                query: ast("JS_MODULE"),
                run(root) {
                    const node = root.items[0].expression.arguments.args[1].expression;
                    registerDiagnostic(node.parent, "information", node.parent.kind);
                    for (const ancestor of node.ancestors()) {
                        registerDiagnostic(ancestor, "information", ancestor.kind);
                    }
                },
            });"#,
            None,
        );
        let parse = biome_js_parser::parse(
            "  call(1, (2));  ",
            JsFileSource::js_module(),
            JsParserOptions::default(),
        );
        assert!(!parse.has_errors());
        let result = plugin.evaluate(
            parse.syntax().into(),
            "/file.js".into(),
            &services(JsFileSource::js_module()),
        );
        let expected = [
            ("JS_PARENTHESIZED_EXPRESSION", 10, 13),
            ("JS_PARENTHESIZED_EXPRESSION", 10, 13),
            ("JS_CALL_ARGUMENT_LIST", 7, 13),
            ("JS_CALL_ARGUMENTS", 6, 14),
            ("JS_CALL_EXPRESSION", 2, 14),
            ("JS_EXPRESSION_STATEMENT", 2, 15),
            ("JS_MODULE_ITEM_LIST", 2, 15),
            ("JS_MODULE", 2, 15),
        ];
        assert_eq!(result.entries.len(), expected.len(), "{result:?}");
        for (entry, (kind, start, end)) in result.entries.iter().zip(expected) {
            assert_eq!(PrintDescription(&entry.diagnostic).to_string(), kind);
            assert_eq!(
                entry.diagnostic.span(),
                Some(TextRange::new(start.into(), end.into())),
                "{kind}"
            );
        }
    }

    #[test]
    fn roots_have_no_parent_or_ancestors() {
        let plugin = load_test_plugin_from_source(
            "/plugin.js",
            r#"import { ast, defineRule, registerDiagnostic } from "@biomejs/runtime/plugin";
            export const ancestry = defineRule({
                query: ast("JS_MODULE", "JS_SCRIPT", "TS_DECLARATION_MODULE"),
                run(root) {
                    const ancestors = root.ancestors();
                    if (root.parent !== undefined || !Array.isArray(ancestors) || ancestors.length !== 0) {
                        throw new Error("Expected a root without a parent or ancestors");
                    }
                    const fresh = root.ancestors();
                    if (fresh === ancestors) throw new Error("Expected a fresh root array");
                    ancestors.push(root);
                    if (fresh.length !== 0 || root.ancestors().length !== 0) {
                        throw new Error("Mutating an array changed the root ancestry");
                    }
                    const [directives, list] = root.children();
                    const listKind = root.kind === "JS_SCRIPT" ? "JS_STATEMENT_LIST" : "JS_MODULE_ITEM_LIST";
                    if (root.children().length !== 2 || directives.kind !== "JS_DIRECTIVE_LIST" ||
                        directives.children().length !== 0 || list.kind !== listKind) {
                        throw new Error("Expected root list nodes, including empty directives");
                    }
                    for (const child of [directives, list]) {
                        if (Array.isArray(child) || child.parent.kind !== root.kind ||
                            child.ancestors().map(ancestor => ancestor.kind).join(",") !== root.kind) {
                            throw new Error("Expected the root as the list's only ancestor");
                        }
                    }
                    const items = root.items ?? root.statements;
                    const child = items[0];
                    if (!Array.isArray(items) || child.text !== list.children()[0].text ||
                        child.parent.kind !== listKind ||
                        child.ancestors().map(ancestor => ancestor.kind).join(",") !== `${listKind},${root.kind}`) {
                        throw new Error("Expected the list between the child and root");
                    }
                    registerDiagnostic(root, "information", root.kind);
                },
            });"#,
            None,
        );
        for (content, source, expected) in [
            ("let value;", JsFileSource::js_module(), "JS_MODULE"),
            ("let value;", JsFileSource::js_script(), "JS_SCRIPT"),
            (
                "declare const value: number;",
                JsFileSource::d_ts(),
                "TS_DECLARATION_MODULE",
            ),
        ] {
            let parse = biome_js_parser::parse(content, source, JsParserOptions::default());
            assert!(!parse.has_errors(), "{content}");
            let result =
                plugin.evaluate(parse.syntax().into(), "/file.js".into(), &services(source));
            let [entry] = result.entries.as_slice() else {
                panic!("expected a single diagnostic for {expected}, got {result:?}");
            };
            assert_eq!(PrintDescription(&entry.diagnostic).to_string(), expected);
        }
    }

    #[test]
    fn traversal_members_are_shared_non_enumerable_and_validate_receivers() {
        let plugin = load_test_plugin_from_source(
            "/plugin.js",
            r#"import { ast, defineRule, registerDiagnostic } from "@biomejs/runtime/plugin";
            export const ancestry = defineRule({
                query: ast("JS_MODULE"),
                run(root) {
                    const child = root.items[0];
                    const list = child.parent;
                    for (const name of ["parent", "ancestors", "children"]) {
                        let owner = Object.getPrototypeOf(root);
                        while (owner && !Object.prototype.hasOwnProperty.call(owner, name)) {
                            owner = Object.getPrototypeOf(owner);
                        }
                        if (!owner || !owner.isPrototypeOf(child) || !owner.isPrototypeOf(list)) {
                            throw new Error(`${name} must belong to a shared prototype`);
                        }
                        const descriptor = Object.getOwnPropertyDescriptor(owner, name);
                        const member = name === "parent" ? descriptor.get : descriptor.value;
                        if (descriptor.enumerable || typeof member !== "function") {
                            throw new Error(`${name} has the wrong descriptor`);
                        }
                        for (const node of [root, child, list]) {
                            if (Object.prototype.hasOwnProperty.call(node, name)) {
                                throw new Error(`${name} must not be an own property`);
                            }
                            for (const key in node) {
                                if (key === name) throw new Error(`${name} must not be enumerable`);
                            }
                        }
                        for (const receiver of [undefined, null, 1, "node", {}, [], Object.create(child)]) {
                            let threw = false;
                            try {
                                member.call(receiver);
                            } catch (error) {
                                if (!(error instanceof TypeError)) throw error;
                                threw = true;
                            }
                            if (!threw) throw new Error(`${name} accepted an invalid receiver`);
                        }
                    }
                    registerDiagnostic(root, "information", "Traversal prototype contract holds");
                },
            });"#,
            None,
        );
        let parse = biome_js_parser::parse(
            "let value;",
            JsFileSource::js_module(),
            JsParserOptions::default(),
        );
        let result = plugin.evaluate(
            parse.syntax().into(),
            "/file.js".into(),
            &services(JsFileSource::js_module()),
        );
        let [entry] = result.entries.as_slice() else {
            panic!("expected a single diagnostic, got {result:?}");
        };
        assert_eq!(
            PrintDescription(&entry.diagnostic).to_string(),
            "Traversal prototype contract holds"
        );
    }

    #[test]
    fn children_return_fresh_raw_nodes_in_source_order() {
        let plugin = load_test_plugin_from_source(
            "/plugin.js",
            r#"import { ast, defineRule, registerDiagnostic } from "@biomejs/runtime/plugin";
            export const children = defineRule({
                query: ast("JS_MODULE", "JS_BLOCK_STATEMENT", "JS_CALL_EXPRESSION", "JS_CALL_ARGUMENTS",
                    "JS_PARENTHESIZED_EXPRESSION", "JS_NUMBER_LITERAL_EXPRESSION", "JS_EXPRESSION_STATEMENT",
                    "JS_BOGUS_EXPRESSION", "JSX_ELEMENT", "JSX_EXPRESSION_CHILD",
                    "JS_DIRECTIVE_LIST", "JS_MODULE_ITEM_LIST", "JS_STATEMENT_LIST", "JS_CALL_ARGUMENT_LIST", "JSX_CHILD_LIST"),
                run(node) {
                    const children = node.children();
                    if (!Array.isArray(children)) throw new Error("Expected an array");
                    const describe = nodes => nodes.map(child => `${child.kind}:${child.text}`).join("|");
                    const description = describe(children);
                    for (const child of children) {
                        if (Array.isArray(child)) throw new Error("Expected a syntax node, not an array");
                        if (child.parent?.kind !== node.kind || child.parent.text !== node.text) {
                            throw new Error("Expected the immediate syntax parent");
                        }
                        if (describe(child.ancestors()) !== describe([node, ...node.ancestors()])) {
                            throw new Error("Expected the raw ancestor chain");
                        }
                        if (!Array.isArray(child.children())) throw new Error("Child cannot traverse children");
                    }
                    if (node.kind === "JSX_ELEMENT") {
                        if (!Array.isArray(node.elements) || children[1].kind !== "JSX_CHILD_LIST" ||
                            describe(node.elements) !== describe(children[1].children()) ||
                            describe([node.openingElement, children[1], node.closingElement]) !== description) {
                            throw new Error("JSX fields must remain separate from generic children");
                        }
                    }
                    const fresh = node.children();
                    if (fresh === children) throw new Error("Expected a fresh array");
                    children.length = 0;
                    children.push(node);
                    if (describe(fresh) !== description || describe(node.children()) !== description) {
                        throw new Error("Mutating an array changed the children");
                    }
                    registerDiagnostic(node, "information", description);
                },
            });"#,
            None,
        );
        for (content, kind, malformed, expected) in [
            (
                "\"use strict\"; \"custom\"; let a; call();",
                JsSyntaxKind::JS_MODULE,
                false,
                "JS_DIRECTIVE_LIST:\"use strict\"; \"custom\";|JS_MODULE_ITEM_LIST:let a; call();",
            ),
            (
                "\"use strict\"; \"custom\"; let a; call();",
                JsSyntaxKind::JS_DIRECTIVE_LIST,
                false,
                "JS_DIRECTIVE:\"use strict\";|JS_DIRECTIVE:\"custom\";",
            ),
            (
                "let a; call();",
                JsSyntaxKind::JS_MODULE_ITEM_LIST,
                false,
                "JS_VARIABLE_STATEMENT:let a;|JS_EXPRESSION_STATEMENT:call();",
            ),
            (
                "{ first(); { second(); } }",
                JsSyntaxKind::JS_BLOCK_STATEMENT,
                false,
                "JS_STATEMENT_LIST:first(); { second(); }",
            ),
            (
                "{ first(); { second(); } }",
                JsSyntaxKind::JS_STATEMENT_LIST,
                false,
                "JS_EXPRESSION_STATEMENT:first();|JS_BLOCK_STATEMENT:{ second(); }",
            ),
            (
                "call(1, (2), 3);",
                JsSyntaxKind::JS_CALL_EXPRESSION,
                false,
                "JS_IDENTIFIER_EXPRESSION:call|JS_CALL_ARGUMENTS:(1, (2), 3)",
            ),
            (
                "call(1, (2), 3);",
                JsSyntaxKind::JS_CALL_ARGUMENTS,
                false,
                "JS_CALL_ARGUMENT_LIST:1, (2), 3",
            ),
            (
                "call(1, (2), 3);",
                JsSyntaxKind::JS_CALL_ARGUMENT_LIST,
                false,
                "JS_NUMBER_LITERAL_EXPRESSION:1|JS_PARENTHESIZED_EXPRESSION:(2)|JS_NUMBER_LITERAL_EXPRESSION:3",
            ),
            (
                "call((2));",
                JsSyntaxKind::JS_PARENTHESIZED_EXPRESSION,
                false,
                "JS_NUMBER_LITERAL_EXPRESSION:2",
            ),
            (
                "<a>hello{value}<b /></a>;",
                JsSyntaxKind::JSX_ELEMENT,
                false,
                "JSX_OPENING_ELEMENT:<a>|JSX_CHILD_LIST:hello{value}<b />|JSX_CLOSING_ELEMENT:</a>",
            ),
            (
                "<a>hello{value}<b /></a>;",
                JsSyntaxKind::JSX_CHILD_LIST,
                false,
                "JSX_TEXT:hello|JSX_EXPRESSION_CHILD:{value}|JSX_SELF_CLOSING_ELEMENT:<b />",
            ),
            ("1;", JsSyntaxKind::JS_NUMBER_LITERAL_EXPRESSION, false, ""),
            (
                "",
                JsSyntaxKind::JS_MODULE,
                false,
                "JS_DIRECTIVE_LIST:|JS_MODULE_ITEM_LIST:",
            ),
            ("", JsSyntaxKind::JS_DIRECTIVE_LIST, false, ""),
            ("", JsSyntaxKind::JS_MODULE_ITEM_LIST, false, ""),
            (
                "{}",
                JsSyntaxKind::JS_BLOCK_STATEMENT,
                false,
                "JS_STATEMENT_LIST:",
            ),
            ("{}", JsSyntaxKind::JS_STATEMENT_LIST, false, ""),
            (
                "call();",
                JsSyntaxKind::JS_CALL_ARGUMENTS,
                false,
                "JS_CALL_ARGUMENT_LIST:",
            ),
            ("call();", JsSyntaxKind::JS_CALL_ARGUMENT_LIST, false, ""),
            (
                "<a></a>;",
                JsSyntaxKind::JSX_ELEMENT,
                false,
                "JSX_OPENING_ELEMENT:<a>|JSX_CHILD_LIST:|JSX_CLOSING_ELEMENT:</a>",
            ),
            ("<a></a>;", JsSyntaxKind::JSX_CHILD_LIST, false, ""),
            ("<a>{}</a>;", JsSyntaxKind::JSX_EXPRESSION_CHILD, false, ""),
            (
                "yield 10;",
                JsSyntaxKind::JS_EXPRESSION_STATEMENT,
                true,
                "JS_BOGUS_EXPRESSION:yield 10",
            ),
            (
                "yield 10;",
                JsSyntaxKind::JS_BOGUS_EXPRESSION,
                true,
                "JS_YIELD_ARGUMENT:10",
            ),
        ] {
            let parse =
                biome_js_parser::parse(content, JsFileSource::jsx(), JsParserOptions::default());
            assert_eq!(parse.has_errors(), malformed, "{content}");
            let node = parse
                .syntax()
                .descendants()
                .find(|node| node.kind() == kind)
                .unwrap();
            let result = plugin.evaluate(
                node.into(),
                "/file.jsx".into(),
                &services(JsFileSource::jsx()),
            );
            let [entry] = result.entries.as_slice() else {
                panic!("expected a single diagnostic for {content}, got {result:?}");
            };
            assert_eq!(
                PrintDescription(&entry.diagnostic).to_string(),
                expected,
                "{content}: {kind:?}"
            );
        }
    }

    #[test]
    fn queries_lists_and_reports_diagnostics_on_lists_and_their_children() {
        let plugin = load_test_plugin_from_source(
            "/plugin.js",
            r#"import { ast, defineRule, registerDiagnostic } from "@biomejs/runtime/plugin";
            export const children = defineRule({
                query: ast("JS_CALL_ARGUMENT_LIST"),
                run(list) {
                    if (Array.isArray(list) || list.kind !== "JS_CALL_ARGUMENT_LIST" || list.text !== "1, 2" ||
                        list.parent.kind !== "JS_CALL_ARGUMENTS" ||
                        list.ancestors().map(node => node.kind).join(",") !==
                            "JS_CALL_ARGUMENTS,JS_CALL_EXPRESSION,JS_EXPRESSION_STATEMENT,JS_MODULE_ITEM_LIST,JS_MODULE") {
                        throw new Error("Expected a queryable list wrapper with ancestry");
                    }
                    registerDiagnostic(list, "information", list.kind);
                    for (const child of list.children()) {
                        if (child.parent.kind !== list.kind || child.parent.text !== list.text) {
                            throw new Error("Expected the list as the argument's parent");
                        }
                        registerDiagnostic(child, "information", child.valueToken);
                    }
                },
            });"#,
            None,
        );
        assert_eq!(
            plugin.query(),
            [JsSyntaxKind::JS_CALL_ARGUMENT_LIST.to_raw()]
        );
        let parse = biome_js_parser::parse(
            "call(1, 2);",
            JsFileSource::js_module(),
            JsParserOptions::default(),
        );
        assert!(!parse.has_errors());
        let list = parse
            .syntax()
            .descendants()
            .find(|node| plugin.query().contains(&node.kind().to_raw()))
            .unwrap();
        let result = plugin.evaluate(
            list.into(),
            "/file.js".into(),
            &services(JsFileSource::js_module()),
        );
        let expected = [("JS_CALL_ARGUMENT_LIST", 5, 9), ("1", 5, 6), ("2", 8, 9)];
        assert_eq!(result.entries.len(), expected.len(), "{result:?}");
        for (entry, (message, start, end)) in result.entries.iter().zip(expected) {
            assert_eq!(PrintDescription(&entry.diagnostic).to_string(), message);
            assert_eq!(
                entry.diagnostic.span(),
                Some(TextRange::new(start.into(), end.into())),
                "{message}"
            );
        }
    }

    #[test]
    fn reports_children_ranges_and_exposes_normal_fields() {
        let plugin = load_test_plugin_from_source(
            "/plugin.js",
            r#"import { ast, defineRule, registerDiagnostic } from "@biomejs/runtime/plugin";
            export const children = defineRule({
                query: ast("JS_MODULE"),
                run(root) {
                    const items = root.children()[1];
                    const statement = items.children()[0];
                    const call = statement.children()[0];
                    const args = call.children()[1];
                    if (statement.expression.text !== call.text || call.arguments.text !== args.text) {
                        throw new Error("Child fields differ from generic traversal");
                    }
                    const list = args.children()[0];
                    const [first, wrapped] = list.children();
                    const second = wrapped.children()[0];
                    if (first.valueToken !== "1" || wrapped.expression.valueToken !== "2" ||
                        second.valueToken !== "2" || !Array.isArray(args.args) || args.args.length !== 2 ||
                        !Array.isArray(root.items) || root.items[0].text !== statement.text ||
                        args.args[0].text !== first.text || args.args[1].text !== wrapped.text) {
                        throw new Error("Expected normal fields on children");
                    }
                    for (const node of [items, statement, call, args, list, first, wrapped, second]) {
                        registerDiagnostic(node, "information", node.kind);
                    }
                },
            });"#,
            None,
        );
        let parse = biome_js_parser::parse(
            "  call(1, (2));  ",
            JsFileSource::js_module(),
            JsParserOptions::default(),
        );
        assert!(!parse.has_errors());
        let result = plugin.evaluate(
            parse.syntax().into(),
            "/file.js".into(),
            &services(JsFileSource::js_module()),
        );
        let expected = [
            ("JS_MODULE_ITEM_LIST", 2, 15),
            ("JS_EXPRESSION_STATEMENT", 2, 15),
            ("JS_CALL_EXPRESSION", 2, 14),
            ("JS_CALL_ARGUMENTS", 6, 14),
            ("JS_CALL_ARGUMENT_LIST", 7, 13),
            ("JS_NUMBER_LITERAL_EXPRESSION", 7, 8),
            ("JS_PARENTHESIZED_EXPRESSION", 10, 13),
            ("JS_NUMBER_LITERAL_EXPRESSION", 11, 12),
        ];
        assert_eq!(result.entries.len(), expected.len(), "{result:?}");
        for (entry, (kind, start, end)) in result.entries.iter().zip(expected) {
            assert_eq!(PrintDescription(&entry.diagnostic).to_string(), kind);
            assert_eq!(
                entry.diagnostic.span(),
                Some(TextRange::new(start.into(), end.into())),
                "{kind}"
            );
        }
    }

    #[test]
    fn queries_the_kinds_declared_by_the_rules() {
        let plugin = load_test_plugin_from_source(
            "/plugin.js",
            r#"import { ast, defineRule } from "@biomejs/runtime/plugin";
            export const rule1 = defineRule({
                query: ast("JS_VARIABLE_STATEMENT", "JS_CALL_EXPRESSION"),
                run(node) {},
            });
            export const rule2 = defineRule({
                query: ast("JS_CALL_EXPRESSION"),
                run(node) {},
            });
            export const notARule = 42;"#,
            None,
        );

        let mut expected = vec![
            JsSyntaxKind::JS_VARIABLE_STATEMENT.to_raw(),
            JsSyntaxKind::JS_CALL_EXPRESSION.to_raw(),
        ];
        expected.sort_unstable_by_key(|kind| kind.0);

        assert_eq!(plugin.query(), expected);
    }

    #[test]
    fn rejects_a_plugin_without_rules() {
        let fs = MemoryFileSystem::default();
        fs.insert("/plugin.js".into(), "export const helper = () => {};");
        let fs = Arc::new(fs) as Arc<dyn FsWithResolverProxy>;

        let error = AnalyzerJsPlugin::load(fs, "/plugin.js".into(), None).unwrap_err();

        assert!(
            PrintDescription(&error)
                .to_string()
                .contains("at least one rule"),
            "unexpected error: {error:?}"
        );
    }

    #[test]
    fn rejects_a_query_with_an_unknown_kind() {
        let fs = MemoryFileSystem::default();
        fs.insert(
            "/plugin.js".into(),
            r#"import { ast, defineRule } from "@biomejs/runtime/plugin";
            export const myRule = defineRule({
                query: ast("NOT_A_KIND"),
                run(node) {},
            });"#,
        );
        let fs = Arc::new(fs) as Arc<dyn FsWithResolverProxy>;

        let error = AnalyzerJsPlugin::load(fs, "/plugin.js".into(), None).unwrap_err();

        assert!(
            PrintDescription(&error)
                .to_string()
                .contains("Unknown syntax kind"),
            "unexpected error: {error:?}"
        );
    }

    #[test]
    fn reports_top_level_var_declarations_using_ast_fields() {
        let source = r#"import { ast, defineRule, registerDiagnostic } from "@biomejs/runtime/plugin";
            export const noTopLevelVar = defineRule({
                query: ast("JS_MODULE"),
                run(root) {
                    for (const statement of root.items) {
                        if (
                            statement.kind === "JS_VARIABLE_STATEMENT" &&
                            statement.declaration?.kindToken === "var"
                        ) {
                            registerDiagnostic(
                                statement,
                                "warning",
                                "Use let or const instead of a top-level var declaration.",
                            );
                        }
                    }
                },
            });"#;
        let content = "var legacy = 1; const modern = 2;";
        let parse = biome_js_parser::parse(
            content,
            JsFileSource::js_module(),
            JsParserOptions::default(),
        );

        let plugin = load_test_plugin_from_source("/plugin.js", source, None);
        let result = plugin.evaluate(
            parse.syntax().into(),
            "/file.js".into(),
            &services(JsFileSource::js_module()),
        );

        snap_diagnostics(
            "reports_top_level_var_declarations_using_ast_fields",
            "/plugin.js",
            source,
            &[("/file.js", content)],
            render_diagnostics("/file.js", content, result),
        );
    }

    /// Rules only run on the nodes matching their query, and every diagnostic is tagged with the
    /// name of the rule that registered it.
    #[test]
    fn dispatches_nodes_to_the_matching_rules() {
        let source = r#"import { ast, defineRule, registerDiagnostic } from "@biomejs/runtime/plugin";
            export const noVar = defineRule({
                query: ast("JS_VARIABLE_STATEMENT"),
                run(statement) {
                    if (statement.declaration?.kindToken === "var") {
                        registerDiagnostic(statement, "warning", "Use let or const instead.");
                    }
                },
            });
            export const noFoo = defineRule({
                query: ast("JS_VARIABLE_STATEMENT", "JS_CALL_EXPRESSION"),
                run(node) {
                    registerDiagnostic(node, "information", `Seen: ${node.kind}`);
                },
            });"#;
        let content = "var legacy = foo();";
        let parse = biome_js_parser::parse(
            content,
            JsFileSource::js_module(),
            JsParserOptions::default(),
        );

        let plugin = load_test_plugin_from_source("/plugin.js", source, None);
        let content_rendered: String = parse
            .syntax()
            .descendants()
            .filter(|node| plugin.query().contains(&node.kind().to_raw()))
            .map(|node| {
                render_diagnostics(
                    "/file.js",
                    content,
                    plugin.evaluate(
                        node.into(),
                        "/file.js".into(),
                        &services(JsFileSource::js_module()),
                    ),
                )
            })
            .collect();

        snap_diagnostics(
            "dispatches_nodes_to_the_matching_rules",
            "/plugin.js",
            source,
            &[("/file.js", content)],
            content_rendered,
        );
    }

    /// Plugins can be written in TypeScript: the types are erased before the module is
    /// evaluated by the engine.
    #[test]
    fn evaluate_typescript_plugin() {
        let plugin = load_test_plugin_from_source(
            "/plugin.ts",
            r#"import { ast, defineRule, registerDiagnostic } from "@biomejs/runtime/plugin";
            import type { AnyJsRoot, Severity } from "@biomejs/runtime/plugin";
            export const useMyPlugin = defineRule({
                query: ast("JS_MODULE"),
                run(root: AnyJsRoot): void {
                    registerDiagnostic(root, "information" satisfies Severity, "Hello, TypeScript!");
                },
            });"#,
            None,
        );
        let parse = biome_js_parser::parse(
            "let foo;",
            JsFileSource::js_module(),
            JsParserOptions::default(),
        );

        let result = plugin.evaluate(
            parse.syntax().into(),
            "/file.js".into(),
            &services(JsFileSource::js_module()),
        );

        let [entry] = result.entries.as_slice() else {
            panic!("expected a single diagnostic, got {result:?}");
        };
        assert_eq!(
            PrintDescription(&entry.diagnostic).to_string(),
            "Hello, TypeScript!"
        );
    }

    #[test]
    fn reloading_sees_changes_to_typescript_modules() {
        let fs = Arc::new(MemoryFileSystem::default());
        let source = r#"import { ast, defineRule, registerDiagnostic } from "@biomejs/runtime/plugin";
            import { suffix } from "./helper.ts";
            const prefix: string = "A";
            export const rule = defineRule({
                query: ast("JS_MODULE"),
                run(root) { registerDiagnostic(root, "information", prefix + suffix); },
            });"#;
        fs.insert("/plugin.ts".into(), source);
        fs.insert("/helper.ts".into(), "export const suffix: string = '1';");
        let plugin = AnalyzerJsPlugin::load(fs.clone(), "/plugin.ts".into(), None).unwrap();
        let evaluate = |plugin: &AnalyzerJsPlugin| {
            let source_type = JsFileSource::js_module();
            let parse = biome_js_parser::parse("", source_type, JsParserOptions::default());
            let result = plugin.evaluate(
                parse.syntax().into(),
                "/file.js".into(),
                &services(source_type),
            );
            let [entry] = result.entries.as_slice() else {
                panic!("expected one diagnostic: {result:?}");
            };
            PrintDescription(&entry.diagnostic).to_string()
        };
        std::thread::scope(|scope| {
            assert_eq!(scope.spawn(|| evaluate(&plugin)).join().unwrap(), "A1");
            fs.insert("/helper.ts".into(), "export const suffix: string = '2';");
            fs.insert("/plugin.ts".into(), source.replace("\"A\"", "\"B\""));
            assert_eq!(scope.spawn(|| evaluate(&plugin)).join().unwrap(), "A1");

            let reloaded = AnalyzerJsPlugin::load(fs, "/plugin.ts".into(), None).unwrap();
            assert_eq!(evaluate(&reloaded), "B2");
        });
    }

    /// TypeScript syntax that generates runtime code can't be erased, so loading fails instead
    /// of silently evaluating broken code.
    #[test]
    fn reject_typescript_plugin_with_unerasable_syntax() {
        let fs = MemoryFileSystem::default();
        let source = r#"enum Severity { Information }
            export default function useMyPlugin() {}"#;
        fs.insert("/plugin.ts".into(), source);

        let fs = Arc::new(fs) as Arc<dyn FsWithResolverProxy>;
        let error = AnalyzerJsPlugin::load(fs, "/plugin.ts".into(), None)
            .expect_err("`enum` can't be erased");

        snap_diagnostics(
            "reject_typescript_plugin_with_unerasable_syntax",
            "/plugin.ts",
            source,
            &[],
            print_diagnostic_to_string(&Error::from(error)),
        );
    }

    #[test]
    fn evaluate_in_worker_threads() {
        let fs = MemoryFileSystem::default();
        fs.insert("/foo.js".into(), "let foo;");
        fs.insert("/bar.js".into(), "let bar;");
        let source = r#"import { ast, defineRule, registerDiagnostic } from "@biomejs/runtime/plugin";
            export const useMyPlugin = defineRule({
                query: ast("JS_MODULE"),
                run(root) {
                    registerDiagnostic(root, "information", "Hello, world!");
                },
            });"#;
        fs.insert("/plugin.js".into(), source);

        let fs = Arc::new(fs) as Arc<dyn FsWithResolverProxy>;
        let plugin =
            Arc::new(AnalyzerJsPlugin::load(fs.clone(), "/plugin.js".into(), None).unwrap());

        let worker1 = {
            let plugin = plugin.clone();

            std::thread::spawn(move || {
                let parse = biome_js_parser::parse(
                    "let foo;",
                    JsFileSource::js_module(),
                    JsParserOptions::default(),
                );

                plugin.evaluate(
                    parse.syntax().into(),
                    "/foo.js".into(),
                    &services(JsFileSource::js_module()),
                )
            })
        };

        let worker2 = {
            let plugin = plugin.clone();

            std::thread::spawn(move || {
                let parse = biome_js_parser::parse(
                    "let bar;",
                    JsFileSource::js_module(),
                    JsParserOptions::default(),
                );

                plugin.evaluate(
                    parse.syntax().into(),
                    "/bar.js".into(),
                    &services(JsFileSource::js_module()),
                )
            })
        };

        let result1 = worker1.join().unwrap();
        let result2 = worker2.join().unwrap();

        assert_eq!(result1.entries.len(), 1);
        assert_eq!(result2.entries.len(), 1);

        let content = render_diagnostics("/foo.js", "let foo;", result1)
            + &render_diagnostics("/bar.js", "let bar;", result2);

        snap_diagnostics(
            "evaluate_in_worker_threads",
            "/plugin.js",
            source,
            &[("/foo.js", "let foo;"), ("/bar.js", "let bar;")],
            content,
        );
    }

    #[test]
    fn rejects_a_module_that_never_finishes_loading() {
        let fs = MemoryFileSystem::default();
        fs.insert("/plugin.js".into(), "await new Promise(() => {});");
        let error = AnalyzerJsPlugin::load(Arc::new(fs), "/plugin.js".into(), None)
            .expect_err("the module never settles");
        assert!(format!("{error:?}").contains("never settles"), "{error:?}");
    }

    #[test]
    fn manifests_that_affect_imports_are_tracked() {
        let fs = MemoryFileSystem::default();
        fs.insert(
            "/package.json".into(),
            r##"{ "imports": { "#helper": "./helper.js" } }"##,
        );
        fs.insert("/helper.js".into(), "");
        fs.insert(
            "/node_modules/dep/package.json".into(),
            r#"{ "exports": "./a.js" }"#,
        );
        fs.insert("/node_modules/dep/a.js".into(), "");
        fs.insert("/src/plugin.js".into(), "import '#helper'; import 'dep';");
        let sources = Arc::new(JsModuleSources::new(Arc::new(fs)));
        AnalyzerJsPlugin::load_from_sources(sources.clone(), "/src/plugin.js".into(), None)
            .expect_err("the plugin has no rules");

        let mut paths = sources.imported_paths();
        paths.sort();
        assert_eq!(
            paths,
            [
                "/helper.js",
                "/node_modules/dep/a.js",
                "/node_modules/dep/package.json",
                "/package.json",
                "/src/package.json",
                "/tsconfig.json",
            ]
        );
    }

    #[test]
    fn missing_imports_are_tracked_without_their_query() {
        let fs = MemoryFileSystem::default();
        fs.insert("/plugin.js".into(), "import './helper.js?v=1#a';");
        let sources = Arc::new(JsModuleSources::new(Arc::new(fs)));
        AnalyzerJsPlugin::load_from_sources(sources.clone(), "/plugin.js".into(), None)
            .expect_err("the import is missing");
        assert_eq!(sources.imported_paths(), ["/helper.js"]);
    }

    #[test]
    fn worker_threads_run_the_loaded_version_after_files_change() {
        let write_plugin = |fs: &MemoryFileSystem, version: &str| {
            fs.insert(
                "/plugin.js".into(),
                format!(
                    r#"import {{ ast, defineRule, registerDiagnostic }} from "@biomejs/runtime/plugin";
                    import {{ helper }} from "./helper.js";
                    export const versions = defineRule({{
                        query: ast("JS_MODULE"),
                        run(root) {{
                            registerDiagnostic(root, "information", `{version} ${{helper}}`);
                        }},
                    }});"#
                ),
            );
            fs.insert(
                "/helper.js".into(),
                format!(r#"export const helper = "{version}";"#),
            );
        };
        let evaluate_in_new_thread = |plugin: &AnalyzerJsPlugin| {
            std::thread::scope(|scope| {
                scope
                    .spawn(|| {
                        let source_type = JsFileSource::js_module();
                        let parse =
                            biome_js_parser::parse("", source_type, JsParserOptions::default());
                        let result = plugin.evaluate(
                            parse.syntax().into(),
                            "/file.js".into(),
                            &services(source_type),
                        );
                        let [entry] = result.entries.as_slice() else {
                            panic!("expected one diagnostic: {result:?}");
                        };
                        PrintDescription(&entry.diagnostic).to_string()
                    })
                    .join()
                    .unwrap()
            })
        };

        let fs = Arc::new(MemoryFileSystem::default());
        write_plugin(&fs, "old");
        let plugin = AnalyzerJsPlugin::load(fs.clone(), "/plugin.js".into(), None).unwrap();
        assert_eq!(evaluate_in_new_thread(&plugin), "old old");

        write_plugin(&fs, "new");
        assert_eq!(evaluate_in_new_thread(&plugin), "old old");

        fs.remove("/helper.js".into());
        assert_eq!(evaluate_in_new_thread(&plugin), "old old");

        write_plugin(&fs, "new");
        let reloaded = AnalyzerJsPlugin::load(fs, "/plugin.js".into(), None).unwrap();
        assert_eq!(evaluate_in_new_thread(&reloaded), "new new");
    }

    mod mutations {
        use super::*;
        use biome_diagnostics::Applicability;
        use biome_rowan::BatchMutation;

        const API: &str = r#"
            import { ast, createMutation, defineRule, factory, registerDiagnostic } from "@biomejs/runtime/plugin";
        "#;

        fn evaluate(source: &str, body: &str) -> (String, PluginEvalResult) {
            let plugin_source = format!(
                r#"{API}
                    export const fixer = defineRule({{
                        query: ast("JS_MODULE"),
                        run(root) {{
                            const statement = root.items[0];
                            const call = statement.expression;
                            const args = call.arguments;
                            const list = args.children()[0];
                            const [first, second] = args.args;
                            const token = first.token("valueToken");
                            {body}
                        }},
                    }});"#
            );
            let plugin = load_test_plugin_from_source("/plugin.js", &plugin_source, None);
            let parse = biome_js_parser::parse(
                source,
                JsFileSource::js_module(),
                JsParserOptions::default(),
            );
            assert!(!parse.has_errors(), "{source}");
            let result = plugin.evaluate(
                parse.syntax().into(),
                "/file.js".into(),
                &services(JsFileSource::js_module()),
            );
            assert_eq!(parse.syntax().text_with_trivia(), source);
            (plugin_source, result)
        }

        fn assert_action(
            entry: &PluginDiagnosticEntry,
            source: &str,
            expected: &str,
            applicability: Applicability,
        ) {
            let action = entry.action.as_ref().expect("expected a paired action");
            assert_eq!(action.text_edit.new_string(source), expected);
            assert_eq!(action.message, "Apply edit");
            assert_eq!(action.applicability, applicability);
            assert!(action.source_range.end() <= biome_text_size::TextSize::of(source));
        }

        #[test]
        fn imported_mutation_methods_produce_paired_text_edits() {
            let source = "call(1,2);";
            for (case, operation, expected) in [
                (
                    "replace_node",
                    "mutation.replaceNode(first, updated)",
                    "call(9,2);",
                ),
                (
                    "replace_token",
                    "mutation.replaceToken(token, replacement)",
                    "call(9,2);",
                ),
                (
                    "replace_element_node",
                    "mutation.replaceElement(first, updated)",
                    "call(9,2);",
                ),
                (
                    "replace_element_token",
                    "mutation.replaceElement(token, replacement)",
                    "call(9,2);",
                ),
                ("remove_node", "mutation.removeNode(first)", "call(,2);"),
                (
                    "remove_token",
                    "mutation.removeToken(statement.token('semicolonToken'))",
                    "call(1,2)",
                ),
                (
                    "remove_element_node",
                    "mutation.removeElement(first)",
                    "call(,2);",
                ),
                (
                    "remove_element_token",
                    "mutation.removeElement(list.childrenWithTokens()[1])",
                    "call(12);",
                ),
                (
                    "remove_node_and_token",
                    "mutation.removeNode(first); mutation.removeToken(list.childrenWithTokens()[1])",
                    "call(2);",
                ),
            ] {
                for (kind, applicability) in [
                    ("safe", Applicability::Always),
                    ("unsafe", Applicability::MaybeIncorrect),
                ] {
                    let (plugin_source, result) = evaluate(
                        source,
                        &format!(
                            r#"
                            const mutation = createMutation(first);
                            const replacement = factory.token("JS_NUMBER_LITERAL", "9");
                            const updated = first.withValueToken(replacement);
                            {operation};
                            registerDiagnostic(first, "warning", "Change argument", {{
                                mutation, message: "Apply edit", kind: "{kind}",
                            }});
                            "#
                        ),
                    );
                    let [entry] = result.entries.as_slice() else {
                        panic!("{operation} ({kind}): {result:?}");
                    };
                    assert_eq!(
                        PrintDescription(&entry.diagnostic).to_string(),
                        "Change argument"
                    );
                    assert_eq!(
                        entry.diagnostic.span(),
                        Some(TextRange::new(5.into(), 6.into()))
                    );
                    assert_action(entry, source, expected, applicability);
                    snap_diagnostics(
                        &format!("mutations_{case}_{kind}"),
                        "/plugin.js",
                        &plugin_source,
                        &[("/file.js", source)],
                        render_diagnostics("/file.js", source, result),
                    );
                }
            }
        }

        #[test]
        fn derived_field_replacements_preserve_comments_and_source_handles() {
            for (case, source, target, replacement, expected) in [
                (
                    "callee_and_arguments",
                    "call(/* keep */1,2);",
                    "call",
                    "call.withArguments(args.withArgs(list).withLParenToken(factory.token('L_PAREN'))).withCallee(second)",
                    "2(/* keep */1,2);",
                ),
                (
                    "argument_list",
                    "call(/* keep */1,2);other(3);",
                    "args",
                    "args.withArgs(root.items[1].expression.arguments.children()[0])",
                    "call(/* keep */3);other(3);",
                ),
                (
                    "value_token",
                    "call(/* keep */1,2);",
                    "first",
                    "first.withValueToken(factory.token('JS_NUMBER_LITERAL', '9'))",
                    "call(/* keep */9,2);",
                ),
                (
                    "remove_semicolon",
                    "call(/* keep */1,2);",
                    "statement",
                    "statement.withSemicolonToken(undefined)",
                    "call(/* keep */1,2)",
                ),
                (
                    "remove_optional_chain",
                    "call?.(/* keep */1,2);",
                    "call",
                    "call.withOptionalChainToken(undefined).withTypeArguments(undefined)",
                    "call(/* keep */1,2);",
                ),
            ] {
                let (plugin_source, result) = evaluate(
                    source,
                    &format!(
                        r#"
                        const updated = {replacement};
                        const mutation = createMutation(root);
                        mutation.replaceNode({target}, updated);
                        registerDiagnostic(root, "warning", "Updated field", {{
                            mutation, message: "Apply edit", kind: "safe",
                        }});
                        "#
                    ),
                );
                let [entry] = result.entries.as_slice() else {
                    panic!("{replacement}: {result:?}");
                };
                assert_eq!(
                    PrintDescription(&entry.diagnostic).to_string(),
                    "Updated field"
                );
                assert_action(entry, source, expected, Applicability::Always);
                snap_diagnostics(
                    &format!("mutations_derived_field_replacements_{case}"),
                    "/plugin.js",
                    &plugin_source,
                    &[("/file.js", source)],
                    render_diagnostics("/file.js", source, result),
                );
            }
        }

        #[test]
        fn native_tokens_and_field_updates_validate_properties_and_arguments() {
            let source = "call(1,2)";
            let (plugin_source, result) = evaluate(
                source,
                r#"
                registerDiagnostic(root, "information", JSON.stringify([
                    first.valueToken, token.text, token.kind, token.parent.kind,
                    token.parent.valueToken, statement.token("semicolonToken"),
                ]));
                registerDiagnostic(root, "information",
                    list.childrenWithTokens().map(element => element.kind).join(","));
                const detached = factory.token("COMMA");
                registerDiagnostic(root, "information", JSON.stringify([
                    detached.kind, detached.text, detached.parent,
                    factory.token("IDENT", "a b").text,
                    factory.token("JS_NUMBER_LITERAL", "1e").text,
                    factory.token("JSX_TEXT_LITERAL", "a{b}").text,
                ]));
                "#,
            );
            assert_eq!(
                result
                    .entries
                    .iter()
                    .map(|entry| PrintDescription(&entry.diagnostic).to_string())
                    .collect::<Vec<_>>(),
                [
                    r#"["1","1","JS_NUMBER_LITERAL","JS_NUMBER_LITERAL_EXPRESSION","1",null]"#,
                    "JS_NUMBER_LITERAL_EXPRESSION,COMMA,JS_NUMBER_LITERAL_EXPRESSION",
                    r#"["COMMA",",",null,"a b","1e","a{b}"]"#,
                ]
            );
            assert!(result.entries.iter().all(|entry| entry.action.is_none()));
            snap_diagnostics(
                "mutations_native_tokens_and_field_updates_validate_properties_and_arguments",
                "/plugin.js",
                &plugin_source,
                &[("/file.js", source)],
                render_diagnostics("/file.js", source, result),
            );
        }

        #[test]
        fn invalid_fix_descriptors_are_atomic_and_failed_rules_drain_pairs() {
            for (case, descriptor) in [
                ("null", "null"),
                ("empty", "{}"),
                (
                    "invalid_mutation",
                    "{ mutation: {}, message: 'Apply edit', kind: 'safe' }",
                ),
                ("invalid_message", "{ mutation, message: 42, kind: 'safe' }"),
                ("missing_kind", "{ mutation, message: 'Apply edit' }"),
                (
                    "invalid_kind",
                    "{ mutation, message: 'Apply edit', kind: 'invalid' }",
                ),
                (
                    "boxed_kind",
                    "{ mutation, message: 'Apply edit', kind: new String('safe') }",
                ),
                (
                    "throwing_message_getter",
                    "{ mutation, get message() { return factory.token('UNKNOWN'); }, kind: 'safe' }",
                ),
            ] {
                let plugin_source = format!(
                    r#"{API}
                        export const aFailed = defineRule({{
                            query: ast("JS_MODULE"),
                            run(root) {{
                                const first = root.items[0].expression.arguments.args[0];
                                const preserved = createMutation(root);
                                preserved.replaceToken(first.token("valueToken"), factory.token("JS_NUMBER_LITERAL", "9"));
                                registerDiagnostic(root, "warning", "Before failure", {{
                                    mutation: preserved, message: "Apply edit", kind: "safe",
                                }});
                                const mutation = createMutation(root);
                                registerDiagnostic(root, "warning", "Invalid descriptor", {descriptor});
                            }},
                        }});
                        export const bHealthy = defineRule({{
                            query: ast("JS_MODULE"),
                            run(root) {{
                                const second = root.items[0].expression.arguments.args[1];
                                const mutation = createMutation(second);
                                mutation.replaceToken(second.token("valueToken"), factory.token("JS_NUMBER_LITERAL", "8"));
                                registerDiagnostic(second, "warning", "Healthy fix", {{ mutation, message: "Apply edit", kind: "unsafe" }});
                            }},
                        }});"#
                );
                let plugin = load_test_plugin_from_source("/plugin.js", &plugin_source, None);
                let source = "call(1,2);";
                let parse = biome_js_parser::parse(
                    source,
                    JsFileSource::js_module(),
                    JsParserOptions::default(),
                );
                let mut diagnostics = String::new();
                for _ in 0..2 {
                    let result = plugin.evaluate(
                        parse.syntax().into(),
                        "/file.js".into(),
                        &services(JsFileSource::js_module()),
                    );
                    let [before, failure, healthy] = result.entries.as_slice() else {
                        panic!("{descriptor}: {result:?}");
                    };
                    for (entry, message) in [(before, "Before failure"), (healthy, "Healthy fix")] {
                        assert_eq!(
                            PrintDescription(&entry.diagnostic).to_string(),
                            message,
                            "{descriptor}"
                        );
                    }
                    assert!(
                        PrintDescription(&failure.diagnostic)
                            .to_string()
                            .contains("Rule aFailed errored: TypeError:")
                    );
                    assert!(failure.action.is_none());
                    assert_action(before, source, "call(9,2);", Applicability::Always);
                    assert_action(healthy, source, "call(1,8);", Applicability::MaybeIncorrect);
                    diagnostics.push_str(&render_diagnostics("/file.js", source, result));
                }
                snap_diagnostics(
                    &format!("mutations_invalid_fix_descriptors_{case}"),
                    "/plugin.js",
                    &plugin_source,
                    &[("/file.js", source)],
                    diagnostics,
                );
            }
        }

        #[test]
        fn invalid_mutation_operations_report_engine_errors() {
            let source = "call(1,2);";
            for (case, operation) in [
                ("replace_node_type", "mutation.replaceNode(first, token)"),
                ("replace_token_arity", "mutation.replaceToken(token)"),
                (
                    "replace_element_receiver",
                    "mutation.replaceElement.call({}, first, first)",
                ),
                ("remove_node_type", "mutation.removeNode(token)"),
                ("remove_token_arity", "mutation.removeToken(token, token)"),
                (
                    "remove_element_receiver",
                    "mutation.removeElement.call(Object.create(mutation), first)",
                ),
                ("unknown_token_field", "first.token('unknown')"),
                (
                    "wrong_token_field_kind",
                    "first.withValueToken(factory.token('COMMA'))",
                ),
                ("list_field_array", "args.withArgs(args.args)"),
                ("optional_field_null", "statement.withSemicolonToken(null)"),
                ("factory_arity", "factory.token()"),
                ("factory_text_type", "factory.token('IDENT', 1)"),
                ("factory_fixed_spelling", "factory.token('COMMA', ';')"),
                ("forged_anchor", "createMutation(Object.create(root))"),
                ("create_mutation_arity", "createMutation(root, root)"),
                (
                    "consumed_target",
                    r#"
                    mutation.replaceToken(token, factory.token("JS_NUMBER_LITERAL", "9"));
                    registerDiagnostic(first, "warning", "Before failure", {
                        mutation, message: "Apply edit", kind: "safe",
                    });
                    mutation.removeNode(second)
                    "#,
                ),
            ] {
                let (plugin_source, result) = evaluate(
                    source,
                    &format!("const mutation = createMutation(root);\n{operation};"),
                );
                let (failure, before) = result.entries.split_last().expect("expected an error");
                if case == "consumed_target" {
                    let [entry] = before else {
                        panic!("{case}: {result:?}");
                    };
                    assert_eq!(
                        PrintDescription(&entry.diagnostic).to_string(),
                        "Before failure"
                    );
                    assert_action(entry, source, "call(9,2);", Applicability::Always);
                    assert!(PrintDescription(&failure.diagnostic).to_string().contains(
                        "This mutation has already been passed to registerDiagnostic()."
                    ));
                } else {
                    assert!(before.is_empty(), "{case}: {result:?}");
                }
                assert!(failure.action.is_none(), "{case}");
                let message = PrintDescription(&failure.diagnostic).to_string();
                assert!(
                    message.contains("Rule fixer errored: TypeError:"),
                    "{case}: {result:?}"
                );
                assert!(
                    message
                        .lines()
                        .next()
                        .map(|line| line.rsplit_once(" (").map_or(line, |(message, _)| message))
                        .is_some_and(|line| line.ends_with('.')),
                    "{case}: {message}"
                );
                snap_diagnostics(
                    &format!("mutations_invalid_operations_{case}"),
                    "/plugin.js",
                    &plugin_source,
                    &[("/file.js", source)],
                    render_diagnostics("/file.js", source, result),
                );
            }
        }

        #[test]
        fn duplicate_and_ancestor_targets_match_native_batches() {
            let source = "call(1,2);";
            let parse = biome_js_parser::parse(
                source,
                JsFileSource::js_module(),
                JsParserOptions::default(),
            );
            let root = parse.syntax();
            let call = root
                .descendants()
                .find(|node| node.kind() == JsSyntaxKind::JS_CALL_EXPRESSION)
                .unwrap();
            let first = call
                .descendants()
                .find(|node| node.kind() == JsSyntaxKind::JS_NUMBER_LITERAL_EXPRESSION)
                .unwrap();
            for (case, operation) in [
                (
                    "repeated_node_removal",
                    "mutation.removeNode(first); mutation.removeNode(first);",
                ),
                (
                    "ancestor_then_descendant",
                    "mutation.replaceNode(call, call); mutation.removeNode(first);",
                ),
            ] {
                let plugin_source = format!(
                    r#"{API}
                    export const fixer = defineRule({{
                        query: ast("JS_CALL_EXPRESSION"),
                        run(call) {{
                            const first = call.arguments.args[0];
                            const mutation = createMutation(first);
                            {operation}
                            registerDiagnostic(first, "warning", "Native batch parity", {{
                                mutation, message: "Apply edit", kind: "safe",
                            }});
                        }},
                    }});"#
                );
                let plugin = load_test_plugin_from_source("/plugin.js", &plugin_source, None);
                let result = plugin.evaluate(
                    call.clone().into(),
                    "/file.js".into(),
                    &services(JsFileSource::js_module()),
                );
                let mut native = BatchMutation::new(root.clone());
                if case == "repeated_node_removal" {
                    native.remove_element(first.clone().into());
                } else {
                    native.replace_element(call.clone().into(), call.clone().into());
                }
                native.remove_element(first.clone().into());
                let (_, edit) = native.to_text_range_and_edit().unwrap();
                let expected = edit.new_string(source);
                let [entry] = result.entries.as_slice() else {
                    panic!("{case}: {result:?}");
                };
                assert_eq!(
                    PrintDescription(&entry.diagnostic).to_string(),
                    "Native batch parity"
                );
                if expected == source {
                    assert!(entry.action.is_none(), "{case}");
                } else {
                    assert_action(entry, source, &expected, Applicability::Always);
                }
                assert_eq!(root.text_with_trivia(), source);
                snap_diagnostics(
                    &format!("mutations_native_batch_parity_{case}"),
                    "/plugin.js",
                    &plugin_source,
                    &[("/file.js", source)],
                    render_diagnostics("/file.js", source, result),
                );
            }
        }

        #[test]
        fn saved_handles_and_batches_remain_usable_on_the_same_source() {
            let plugin_source = format!(
                r#"{API}
                let saved;
                export const savedHandles = defineRule({{
                    query: ast("JS_MODULE"),
                    run(root) {{
                        const first = root.items[0].expression.arguments.args[0];
                        if (saved) {{
                            saved.mutation.replaceToken(saved.token, factory.token("JS_NUMBER_LITERAL", "9"));
                            registerDiagnostic(saved.first, "warning", "Saved batch", {{
                                mutation: saved.mutation, message: "Apply edit", kind: "safe",
                            }});
                            const mutation = createMutation(saved.first);
                            mutation.replaceNode(saved.first, saved.replacement);
                            registerDiagnostic(saved.first, "warning", "Saved anchor", {{
                                mutation, message: "Apply edit", kind: "safe",
                            }});
                        }}
                        const mutation = createMutation(first);
                        mutation.removeToken(root.items[0].token("semicolonToken"));
                        saved = {{
                            first, mutation, token: first.token("valueToken"),
                            replacement: first.withValueToken(factory.token("JS_NUMBER_LITERAL", "9")),
                        }};
                    }},
                }});"#
            );
            let plugin = load_test_plugin_from_source("/plugin.js", &plugin_source, None);
            let source = "call(1,2);";
            let parse = biome_js_parser::parse(
                source,
                JsFileSource::js_module(),
                JsParserOptions::default(),
            );
            let mut diagnostics = String::new();
            for invocation in 0..3 {
                let result = plugin.evaluate(
                    parse.syntax().into(),
                    "/file.js".into(),
                    &services(JsFileSource::js_module()),
                );
                assert_eq!(result.entries.len(), if invocation == 0 { 0 } else { 2 });
                if invocation > 0 {
                    for (entry, message, expected) in [
                        (&result.entries[0], "Saved batch", "call(9,2)"),
                        (&result.entries[1], "Saved anchor", "call(9,2);"),
                    ] {
                        assert_eq!(PrintDescription(&entry.diagnostic).to_string(), message);
                        assert_action(entry, source, expected, Applicability::Always);
                    }
                }
                diagnostics.push_str(&render_diagnostics("/file.js", source, result));
            }
            snap_diagnostics(
                "mutations_saved_handles_and_batches_remain_usable_on_the_same_source",
                "/plugin.js",
                &plugin_source,
                &[("/file.js", source)],
                diagnostics,
            );

            let fs = MemoryFileSystem::default();
            fs.insert("/plugin.js".into(), plugin_source);
            let LoadedPlugin { mut ctx, rules } = load_plugin(
                Arc::new(JsModuleSources::new(Arc::new(fs))),
                "/plugin.js".into(),
            )
            .unwrap();
            let ast = ctx.create_js_ast(parse.syntax());
            ctx.call_function(
                &rules[0].rule.run,
                &JsValue::undefined(),
                std::slice::from_ref(&ast),
            )
            .unwrap();
            assert!(ctx.pull_diagnostics().is_empty());
            let _current = ctx.create_js_ast(parse.syntax());
            ctx.call_function(
                &rules[0].rule.run,
                &JsValue::undefined(),
                std::slice::from_ref(&ast),
            )
            .unwrap();
            let entries = ctx.pull_diagnostics();
            assert_eq!(entries.len(), 2);
            assert_action(&entries[0], source, "call(9,2)", Applicability::Always);
            assert_action(&entries[1], source, "call(9,2);", Applicability::Always);
            assert!(
                ctx.call_function(&rules[0].rule.run, &JsValue::undefined(), &[ast])
                    .is_err()
            );
            assert!(ctx.pull_diagnostics().is_empty());
        }

        #[test]
        fn replacements_from_another_source_remain_usable() {
            let plugin_source = format!(
                r#"{API}
                let saved;
                export const replacements = defineRule({{
                    query: ast("JS_MODULE"),
                    run(root) {{
                        const [first, second, third] = root.items[0].expression.arguments.args;
                        if (!saved) {{
                            saved = {{
                                first, token: second.token("valueToken"),
                                derived: third.withValueToken(factory.token("JS_NUMBER_LITERAL", "6")),
                            }};
                            return;
                        }}
                        const mutation = createMutation(first);
                        mutation.replaceNode(first, saved.first);
                        mutation.replaceToken(second.token("valueToken"), saved.token);
                        mutation.replaceNode(third, saved.derived);
                        registerDiagnostic(first, "warning", "Foreign replacements", {{
                            mutation, message: "Apply edit", kind: "safe",
                        }});
                    }},
                }});"#
            );
            let plugin = load_test_plugin_from_source("/plugin.js", &plugin_source, None);
            let foreign = biome_js_parser::parse(
                "other(9,8,7);",
                JsFileSource::js_module(),
                JsParserOptions::default(),
            );
            assert!(
                plugin
                    .evaluate(
                        foreign.syntax().into(),
                        "/other.js".into(),
                        &services(JsFileSource::js_module())
                    )
                    .entries
                    .is_empty()
            );
            let source = "call(1,2,3);";
            let parse = biome_js_parser::parse(
                source,
                JsFileSource::js_module(),
                JsParserOptions::default(),
            );
            let result = plugin.evaluate(
                parse.syntax().into(),
                "/file.js".into(),
                &services(JsFileSource::js_module()),
            );
            let [entry] = result.entries.as_slice() else {
                panic!("expected one diagnostic: {result:?}");
            };
            assert_eq!(
                PrintDescription(&entry.diagnostic).to_string(),
                "Foreign replacements"
            );
            assert_action(entry, source, "call(9,8,6);", Applicability::Always);
            assert_eq!(parse.syntax().text_with_trivia(), source);
            assert_eq!(foreign.syntax().text_with_trivia(), "other(9,8,7);");
        }

        #[test]
        fn foreign_batches_and_diagnostics_are_rejected() {
            for (case, operation) in [
                (
                    "batch",
                    "registerDiagnostic(first, 'warning', 'Foreign batch', { mutation: saved.mutation, message: 'Apply edit', kind: 'safe' });",
                ),
                (
                    "diagnostic",
                    "registerDiagnostic(saved.first, 'warning', 'Foreign diagnostic', { mutation, message: 'Apply edit', kind: 'safe' });",
                ),
                (
                    "batch_and_diagnostic",
                    "registerDiagnostic(saved.first, 'warning', 'Foreign pair', { mutation: saved.mutation, message: 'Apply edit', kind: 'safe' });",
                ),
            ] {
                let plugin_source = format!(
                    r#"{API}
                    let saved;
                    export const foreign = defineRule({{
                        query: ast("JS_MODULE"),
                        run(root) {{
                            const first = root.items[0].expression.arguments.args[0];
                            const mutation = createMutation(first);
                            mutation.replaceToken(first.token("valueToken"), factory.token("JS_NUMBER_LITERAL", "9"));
                            if (!saved) {{
                                saved = {{ first, mutation }};
                                return;
                            }}
                            {operation}
                        }},
                    }});"#
                );
                let plugin = load_test_plugin_from_source("/plugin.js", &plugin_source, None);
                let source = "call(1,2);";
                let original = biome_js_parser::parse(
                    source,
                    JsFileSource::js_module(),
                    JsParserOptions::default(),
                );
                assert!(
                    plugin
                        .evaluate(
                            original.syntax().into(),
                            "/file.js".into(),
                            &services(JsFileSource::js_module())
                        )
                        .entries
                        .is_empty()
                );
                let foreign = biome_js_parser::parse(
                    source,
                    JsFileSource::js_module(),
                    JsParserOptions::default(),
                );
                let result = plugin.evaluate(
                    foreign.syntax().into(),
                    "/file.js".into(),
                    &services(JsFileSource::js_module()),
                );
                let [entry] = result.entries.as_slice() else {
                    panic!("{case}: {result:?}");
                };
                assert!(entry.action.is_none(), "{case}");
                assert!(
                    PrintDescription(&entry.diagnostic)
                        .to_string()
                        .contains("Rule foreign errored: TypeError:"),
                    "{case}: {result:?}"
                );
                assert_eq!(original.syntax().text_with_trivia(), source);
                assert_eq!(foreign.syntax().text_with_trivia(), source);
            }
        }

        #[test]
        fn no_op_batches_do_not_publish_actions() {
            for operation in ["", "mutation.replaceNode(first, first);"] {
                let (_, result) = evaluate(
                    "call(1,2);",
                    &format!(
                        r#"
                        const mutation = createMutation(first);
                        {operation}
                        registerDiagnostic(first, "warning", "No change", {{
                            mutation, message: "Apply edit", kind: "safe",
                        }});
                        "#
                    ),
                );
                let [entry] = result.entries.as_slice() else {
                    panic!("{operation}: {result:?}");
                };
                assert_eq!(PrintDescription(&entry.diagnostic).to_string(), "No change");
                assert!(entry.action.is_none());
            }
        }
    }
}

#[cfg(test)]
#[path = "semantic.tests.rs"]
mod semantic_tests;

#[cfg(test)]
#[path = "grit.tests.rs"]
mod grit_tests;

#[cfg(test)]
#[path = "kind_sets.tests.rs"]
mod kind_sets_tests;

#[cfg(test)]
#[path = "traversal.tests.rs"]
mod traversal_tests;

#[cfg(test)]
#[path = "trivia.tests.rs"]
mod trivia_tests;
