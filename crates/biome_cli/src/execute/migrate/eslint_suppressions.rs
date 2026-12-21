use super::{
    eslint,
    eslint_eslint::AnyConfigData,
    eslint_to_biome::to_biome_includes,
    ignorefile::{self, IgnorePatterns},
};
use crate::CliDiagnostic;
use crate::diagnostics::MigrationDiagnostic;
use crate::runner::diagnostics::ContentDiffAdvice;
use crate::runner::handler::TRAVERSAL_IGNORE_ENTRIES;
use biome_analyze::{GroupCategory, Queryable, RegistryVisitor, Rule, RuleCategory, RuleKey};
use biome_console::{Console, ConsoleExt, markup};
use biome_diagnostics::{Diagnostic, Error, PrintDescription, PrintDiagnostic, Severity};
use biome_fs::{BiomePath, FileSystem, OpenOptions, PathInterner, PathKind, TraversalContext};
use biome_glob::{CandidatePath, NormalizedGlob};
use biome_js_parser::{JsParserOptions, parse};
use biome_js_syntax::JsLanguage;
use biome_languages::JsFileSource;
use biome_languages::javascript::LanguageVariant;
use biome_rowan::AstNode;
use biome_service::Workspace;
use biome_service::projects::ProjectKey;
use biome_service::workspace::{FeaturesBuilder, IgnoreKind, PathIsIgnoredParams};
use biome_string_case::StrLikeExtension;
use biome_suppression::parse_suppression_comment;
use camino::{Utf8Path, Utf8PathBuf};
use papaya::{HashSet, HashSetRef, LocalGuard};
use rustc_hash::FxHashMap;
use std::borrow::Cow;
use std::hash::RandomState;
use std::ops::Range;
use std::sync::Mutex;

pub(super) fn migrate(
    workspace: &dyn Workspace,
    project_key: ProjectKey,
    console: &mut dyn Console,
    write: bool,
    include_nursery: bool,
    source_includes: Option<&SourceIncludes>,
) -> Result<(), CliDiagnostic> {
    let Some(source_includes) = source_includes else {
        console.log(markup! { "Skipped ESLint suppression migration because the ignore settings could not be read or represented." });
        return Ok(());
    };
    let fs = workspace.fs();
    let (interner, _receiver) = PathInterner::new();
    let root = fs.working_directory().unwrap_or_default();
    let context = SourceFiles {
        workspace,
        project_key,
        source_includes,
        root: &root,
        interner,
        paths: HashSet::default(),
        diagnostics: Mutex::new(Vec::new()),
        nested_configs: Mutex::new(FxHashMap::default()),
    };
    fs.traversal(Box::new(|scope| scope.evaluate(&context, root.clone())));
    for diagnostic in context.diagnostics.lock().unwrap().drain(..) {
        if diagnostic.severity() >= Severity::Error {
            return Err(CliDiagnostic::MigrateError(MigrationDiagnostic {
                reason: PrintDescription(&diagnostic).to_string(),
            }));
        }
        console.error(markup! {{PrintDiagnostic::simple(&diagnostic)}});
    }
    let mut paths: Vec<_> = context.evaluated_paths().iter().cloned().collect();
    paths.sort_unstable();
    let mut mappings = RuleMappings::default();
    biome_js_analyze::visit_registry(&mut mappings);
    for path in paths {
        let Some(source_type) = source_type(path.as_path()) else {
            continue;
        };
        let mut file = fs.open_with_options(path.as_path(), OpenOptions::default().read(true))?;
        let mut source = String::new();
        file.read_to_string(&mut source)?;
        let Some(updated) = migrate_source(&source, source_type, &mappings, include_nursery) else {
            continue;
        };
        if write {
            drop(file);
            fs.open_with_options(path.as_path(), OpenOptions::default().write(true))?
                .set_content(updated.as_bytes())?;
            console.log(markup! { "Migrated ESLint suppressions in "{path.as_str()}"." });
        } else {
            let diagnostic = SuppressionDiff {
                file_name: path.to_string(),
                diff: ContentDiffAdvice {
                    old: source,
                    new: updated,
                },
            };
            console.log(markup! {{PrintDiagnostic::simple(&diagnostic)}});
        }
    }
    Ok(())
}

#[derive(Debug, Diagnostic)]
#[diagnostic(category = "migrate", severity = Information, message = "ESLint suppressions can be migrated. Use --write to apply the changes.")]
struct SuppressionDiff {
    #[location(resource)]
    file_name: String,
    #[advice]
    diff: ContentDiffAdvice,
}

struct SourceFiles<'a> {
    workspace: &'a dyn Workspace,
    project_key: ProjectKey,
    source_includes: &'a SourceIncludes,
    root: &'a Utf8Path,
    interner: PathInterner,
    paths: HashSet<BiomePath>,
    diagnostics: Mutex<Vec<Error>>,
    nested_configs: Mutex<FxHashMap<Utf8PathBuf, bool>>,
}

impl TraversalContext for SourceFiles<'_> {
    fn interner(&self) -> &PathInterner {
        &self.interner
    }

    fn push_diagnostic(&self, error: Error) {
        self.diagnostics.lock().unwrap().push(error);
    }

    fn can_handle_with_kind(
        &self,
        path: &BiomePath,
        kind: PathKind,
        ancestors_checked: bool,
    ) -> bool {
        if kind.is_symlink()
            || path
                .as_path()
                .components()
                .any(|component| TRAVERSAL_IGNORE_ENTRIES.contains(&component.as_str().as_bytes()))
            || (kind.is_file() && source_type(path.as_path()).is_none())
        {
            return false;
        }
        if !included_by_eslint_config(
            self.root,
            path.as_path(),
            kind.is_dir(),
            self.source_includes,
        ) {
            return false;
        }
        let directory = if kind.is_dir() {
            Some(path.as_path())
        } else if !ancestors_checked {
            path.parent()
        } else {
            None
        };
        if let Some(directory) = directory
            && is_nested_eslint_path(
                self.workspace.fs(),
                self.root,
                directory,
                ancestors_checked,
                &mut self.nested_configs.lock().unwrap(),
            )
        {
            return false;
        }
        match self.workspace.is_path_ignored(PathIsIgnoredParams {
            project_key: self.project_key,
            path: path.clone(),
            is_dir: kind.is_dir(),
            features: FeaturesBuilder::new().with_linter().build(),
            ignore_kind: if ancestors_checked {
                IgnoreKind::Path
            } else {
                IgnoreKind::Ancestors
            },
        }) {
            Ok(ignored) => !ignored,
            Err(error) => {
                self.push_diagnostic(Error::from(error));
                false
            }
        }
    }

    fn handle_path(&self, path: BiomePath) {
        self.store_path(path);
    }

    fn store_path(&self, path: BiomePath) {
        self.paths.pin().insert(path);
    }

    fn evaluated_paths(&self) -> HashSetRef<'_, BiomePath, RandomState, LocalGuard<'_>> {
        self.paths.pin()
    }
}

fn is_nested_eslint_path(
    fs: &dyn FileSystem,
    root: &Utf8Path,
    directory: &Utf8Path,
    ancestors_checked: bool,
    nested_configs: &mut FxHashMap<Utf8PathBuf, bool>,
) -> bool {
    directory
        .ancestors()
        .take_while(|ancestor| *ancestor != root)
        .take(if ancestors_checked { 1 } else { usize::MAX })
        .any(|directory| {
            *nested_configs
                .entry(directory.to_path_buf())
                .or_insert_with(|| eslint::has_nested_config(fs, directory))
        })
}

fn included_by_eslint_config(
    root: &Utf8Path,
    path: &Utf8Path,
    is_dir: bool,
    includes: &SourceIncludes,
) -> bool {
    let Ok(relative) = path.strip_prefix(root) else {
        return false;
    };
    if relative.as_str().is_empty() {
        return true;
    }
    let relative = if includes.case_insensitive {
        relative.as_str().to_ascii_lowercase_cow()
    } else {
        Cow::Borrowed(relative.as_str())
    };
    let relative = Utf8Path::new(relative.as_ref());
    let candidate = CandidatePath::new(relative);
    let included = if is_dir {
        candidate.matches_directory_with_exceptions(includes.globs.iter().map(|entry| &entry.glob))
    } else {
        matches_file_ignores(&candidate, &includes.globs)
            && (includes.case_insensitive
                || matches!(relative.extension(), Some("js" | "mjs" | "cjs"))
                || includes
                    .flat_selectors
                    .iter()
                    .any(|selector| selector.matches(&candidate)))
    };
    included
        && relative
            .ancestors()
            .skip(1)
            .take_while(|ancestor| !ancestor.as_str().is_empty())
            .all(|ancestor| {
                CandidatePath::new(ancestor).matches_directory_with_exceptions(
                    includes.globs.iter().map(|entry| &entry.glob),
                )
            })
}

struct SourceGlob {
    glob: NormalizedGlob,
    directory_only: bool,
}

fn matches_file_ignores(candidate: &CandidatePath<'_>, globs: &[SourceGlob]) -> bool {
    candidate.matches_with_exceptions(
        globs
            .iter()
            .filter(|entry| !entry.directory_only)
            .map(|entry| &entry.glob),
    )
}

struct FlatSelector {
    files: Vec<Vec<NormalizedGlob>>,
    ignores: Vec<SourceGlob>,
}

impl FlatSelector {
    fn matches(&self, candidate: &CandidatePath<'_>) -> bool {
        self.files
            .iter()
            .any(|group| group.iter().all(|glob| candidate.matches(glob)))
            && matches_file_ignores(candidate, &self.ignores)
    }
}

pub(super) struct SourceIncludes {
    globs: Vec<SourceGlob>,
    flat_selectors: Vec<FlatSelector>,
    case_insensitive: bool,
}

pub(super) fn source_includes(
    fs: &dyn FileSystem,
    config: &AnyConfigData,
    package_ignore_range: Range<usize>,
    ignore_file: Result<&IgnorePatterns, &std::io::Error>,
) -> Option<SourceIncludes> {
    let mut includes = config_includes(config, package_ignore_range)?;
    if includes.case_insensitive {
        match ignore_file {
            Ok(ignore_patterns) => includes
                .globs
                .extend(ignore_file_includes(ignore_patterns)?),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                let package = eslint::read_package_json(fs, Utf8Path::new(""))?;
                if let Some(patterns) = package.get("eslintIgnore") {
                    for pattern in patterns.as_array()? {
                        let pattern = pattern.as_str()?;
                        let trimmed = pattern.trim_end();
                        if pattern.contains(['\r', '\n'])
                            || (trimmed.len() != pattern.len() && trimmed.ends_with('\\'))
                        {
                            return None;
                        }
                        if trimmed.is_empty() || trimmed.starts_with('#') {
                            continue;
                        }
                        includes.globs.push(parse_legacy_source_glob(
                            &ignorefile::convert_pattern(trimmed),
                        )?);
                    }
                }
            }
            Err(_) => return None,
        }
    }
    Some(includes)
}

fn config_includes(
    config: &AnyConfigData,
    package_ignore_range: Range<usize>,
) -> Option<SourceIncludes> {
    match config {
        AnyConfigData::Legacy(config) => {
            let globs = ["**", "!**/.*", "**/.eslintrc.*"]
                .into_iter()
                .chain(
                    config
                        .ignore_patterns
                        .iter()
                        .enumerate()
                        .filter(|(index, _)| !package_ignore_range.contains(index))
                        .map(|(_, pattern)| pattern.as_ref()),
                )
                .map(parse_legacy_source_glob)
                .collect::<Option<Vec<_>>>()?;
            Some(SourceIncludes {
                globs,
                flat_selectors: Vec::new(),
                case_insensitive: true,
            })
        }
        AnyConfigData::Flat(config) => {
            let ignores: Vec<_> = config
                .0
                .iter()
                .filter(|config| config.is_global_ignores())
                .flat_map(|config| config.ignores.iter().map(AsRef::as_ref))
                .collect();
            let globs = flat_ignores(&ignores)?;
            let mut flat_selectors = Vec::new();
            for config in &config.0 {
                let files = config
                    .files
                    .iter()
                    .filter(|group| {
                        group
                            .iter()
                            .any(|pattern| is_specific_flat_pattern(pattern))
                    })
                    .map(|group| {
                        group
                            .iter()
                            .map(|pattern| pattern.parse().ok())
                            .collect::<Option<Vec<_>>>()
                    })
                    .collect::<Option<Vec<_>>>()?;
                if !files.is_empty() {
                    flat_selectors.push(FlatSelector {
                        files,
                        ignores: flat_ignores(&config.ignores)?,
                    });
                }
            }
            Some(SourceIncludes {
                globs,
                flat_selectors,
                case_insensitive: false,
            })
        }
    }
}

fn is_specific_flat_pattern(pattern: &str) -> bool {
    pattern != "*"
        && !pattern.starts_with('!')
        && !pattern.ends_with("/*")
        && !pattern.ends_with("/**")
}

fn flat_ignores(ignores: &[impl AsRef<str>]) -> Option<Vec<SourceGlob>> {
    if ignores.is_empty() {
        return Some(vec![parse_source_glob("**")?]);
    }
    let includes = to_biome_includes(&[] as &[&str], ignores);
    if includes.len() != ignores.len() + 1 {
        return None;
    }
    includes
        .iter()
        .map(|pattern| parse_source_glob(&pattern.to_string()))
        .collect()
}

fn ignore_file_includes(ignore_patterns: &IgnorePatterns) -> Option<Vec<SourceGlob>> {
    if ignore_patterns.has_unsupported_patterns {
        return None;
    }
    ignore_patterns
        .patterns
        .iter()
        .skip(1)
        .map(|pattern| parse_legacy_source_glob(&pattern.to_string()))
        .collect()
}

fn parse_legacy_source_glob(pattern: &str) -> Option<SourceGlob> {
    if !pattern.is_ascii() || pattern.contains(['{', '}']) || pattern.trim_end() != pattern {
        return None;
    }
    parse_source_glob(&pattern.to_ascii_lowercase_cow())
}

fn parse_source_glob(pattern: &str) -> Option<SourceGlob> {
    let directory_only = pattern.ends_with('/');
    let pattern = pattern.trim_end_matches('/');
    let glob = if let Some(rest) = pattern.strip_prefix("!./") {
        format!("!{}", rest.trim_start_matches("./")).parse().ok()?
    } else {
        pattern.parse().ok()?
    };
    Some(SourceGlob {
        glob,
        directory_only,
    })
}

fn source_type(path: &Utf8Path) -> Option<JsFileSource> {
    let extension = path.extension()?;
    if ["js", "jsx", "mjs", "cjs", "ts", "tsx", "mts", "cts"]
        .iter()
        .any(|supported| extension.eq_ignore_ascii_case(supported))
    {
        JsFileSource::try_from(path).ok()
    } else {
        None
    }
}

fn migrate_source(
    source: &str,
    source_type: JsFileSource,
    mappings: &RuleMappings,
    include_nursery: bool,
) -> Option<String> {
    if !source.contains("eslint-disable-next-line")
        || source.contains(['\u{2028}', '\u{2029}'])
        || source
            .match_indices('\r')
            .any(|(index, _)| !source[index..].starts_with("\r\n"))
    {
        return None;
    }
    let parsed = parse(source, source_type, JsParserOptions::default());
    let parsed = if parsed.has_errors() && !source_type.is_typescript() && !source_type.is_jsx() {
        parse(
            source,
            source_type.with_variant(LanguageVariant::Jsx),
            JsParserOptions::default(),
        )
    } else {
        parsed
    };
    if parsed.has_errors() {
        return None;
    }
    let root = parsed.tree();
    let mut classic_ends = Vec::new();
    let mut edits = Vec::new();
    for token in root.syntax().borrowed_tokens_with_comments() {
        for piece in token
            .leading_trivia_pieces()
            .chain(token.trailing_trivia_pieces())
        {
            if piece.kind().is_comment()
                && parse_suppression_comment(piece.text()).any(|suppression| {
                    suppression.is_ok_and(|suppression| suppression.kind.is_classic())
                })
            {
                classic_ends.push(usize::from(piece.text_range().end()));
            }
        }
        for piece in token
            .leading_trivia_pieces()
            .filter(|piece| piece.kind().is_comment())
        {
            let range = piece.text_range();
            let start = usize::from(range.start());
            let end = usize::from(range.end());
            let target = usize::from(token.text_trimmed_range().start());
            if target == source.len() {
                continue;
            }
            let line_start = source[..start].rfind('\n').map_or(0, |index| index + 1);
            if !source[line_start..start].chars().all(is_js_whitespace) {
                continue;
            }
            let Some((before, after)) = source[end..target].split_once('\n') else {
                continue;
            };
            if !before.chars().all(is_js_whitespace)
                || after.contains('\n')
                || !after.chars().all(is_js_whitespace)
            {
                continue;
            }
            let Some(replacement) = migrate_next_line(piece.text(), mappings, include_nursery)
            else {
                continue;
            };
            let previous_start = source[..line_start.saturating_sub(1)]
                .rfind('\n')
                .map_or(0, |index| index + 1);
            let target_end = source[target..]
                .find('\n')
                .map_or(source.len(), |index| target + index);
            edits.push((range, replacement, previous_start, target_end));
        }
    }
    let mut updated = source.to_owned();
    for (range, replacement, previous_start, target_end) in edits.into_iter().rev() {
        let index = classic_ends.partition_point(|end| *end <= previous_start);
        if classic_ends
            .get(index)
            .is_some_and(|end| *end <= target_end)
        {
            continue;
        }
        updated.replace_range(
            usize::from(range.start())..usize::from(range.end()),
            &replacement,
        );
    }
    (updated != source).then_some(updated)
}

fn is_js_whitespace(c: char) -> bool {
    (c.is_whitespace() && c != '\u{85}') || c == '\u{feff}'
}

fn migrate_next_line(
    comment: &str,
    mappings: &RuleMappings,
    include_nursery: bool,
) -> Option<String> {
    if comment.contains(['\n', '\r']) {
        return None;
    }
    let body = comment
        .strip_prefix("//")
        .or_else(|| comment.strip_prefix("/*")?.strip_suffix("*/"))?
        .trim_start_matches(is_js_whitespace);
    let rest = body.strip_prefix("eslint-disable-next-line")?;
    if !rest.starts_with(is_js_whitespace) {
        return None;
    }
    let rest = rest.trim_start_matches(is_js_whitespace);
    let delimiter = rest.match_indices("--").find(|(index, _)| {
        (*index == 0
            || rest[..*index]
                .chars()
                .next_back()
                .is_some_and(is_js_whitespace))
            && rest[*index..]
                .trim_start_matches('-')
                .starts_with(is_js_whitespace)
    });
    let (rules, reason) = match delimiter {
        Some((index, _)) => (
            &rest[..index],
            rest[index..]
                .trim_start_matches('-')
                .trim_matches(is_js_whitespace),
        ),
        None => (rest, ""),
    };
    let mut mapped = Vec::new();
    for rule in rules.split(',') {
        let name = rule.trim_matches(is_js_whitespace);
        let name = name
            .strip_prefix('"')
            .and_then(|name| name.strip_suffix('"'))
            .or_else(|| {
                name.strip_prefix('\'')
                    .and_then(|name| name.strip_suffix('\''))
            })
            .unwrap_or(name);
        if name.is_empty() {
            continue;
        }
        let key = mappings.0.get(name).copied().flatten()?;
        if key.group() == "nursery" && !include_nursery {
            return None;
        }
        if !mapped.contains(&key) {
            mapped.push(key);
        }
    }
    if mapped.is_empty() {
        return None;
    }
    let categories = mapped
        .iter()
        .map(|key| format!("lint/{key}"))
        .collect::<Vec<_>>()
        .join(" ");
    let reason = if reason.trim().is_empty() {
        "migrated from ESLint"
    } else {
        reason
    };
    if comment.starts_with("//") {
        Some(format!("// biome-ignore {categories}: {reason}"))
    } else {
        Some(format!("/* biome-ignore {categories}: {reason} */"))
    }
}

#[derive(Default)]
struct RuleMappings(FxHashMap<String, Option<RuleKey>>);

impl RegistryVisitor<JsLanguage> for RuleMappings {
    fn record_category<C: GroupCategory<Language = JsLanguage>>(&mut self) {
        if matches!(C::CATEGORY, RuleCategory::Lint) {
            C::record_groups(self);
        }
    }

    fn record_rule<R>(&mut self)
    where
        R: Rule<Query: Queryable<Language = JsLanguage, Output: Clone>> + 'static,
    {
        let key = RuleKey::rule::<R>();
        for mapping in R::METADATA.sources {
            let source = &mapping.source;
            if mapping.kind.is_inspired() || !(source.is_eslint() || source.is_eslint_plugin()) {
                continue;
            }
            self.0
                .entry(source.to_namespaced_rule_name())
                .and_modify(|existing| {
                    if *existing != Some(key) {
                        *existing = None;
                    }
                })
                .or_insert(Some(key));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::execute::migrate::eslint_eslint::{IgnorePattern, LegacyConfigData};

    #[test]
    fn eslint_ignores_are_relative_to_the_working_directory() {
        let config = AnyConfigData::Legacy(LegacyConfigData {
            ignore_patterns: IgnorePattern("!dist/**".into()).into(),
            ..Default::default()
        });
        let includes = config_includes(&config, 0..0).unwrap();
        let root = Utf8Path::new("/project");
        assert!(!included_by_eslint_config(
            root,
            &root.join("DIST/nested/generated.js"),
            false,
            &includes,
        ));
        assert!(included_by_eslint_config(
            root,
            &root.join("src/input.js"),
            false,
            &includes,
        ));
    }

    #[test]
    fn eslint_root_anchored_ignores() {
        let root = Utf8Path::new("/project");
        let includes = config_includes(
            &AnyConfigData::Legacy(LegacyConfigData {
                ignore_patterns: IgnorePattern("!./input.js".into()).into(),
                ..Default::default()
            }),
            0..0,
        )
        .unwrap();
        assert!(!included_by_eslint_config(
            root,
            &root.join("input.js"),
            false,
            &includes
        ));
        assert!(included_by_eslint_config(
            root,
            &root.join("src/input.js"),
            false,
            &includes
        ));
    }

    #[test]
    fn eslint_ignored_directories_are_pruned() {
        let root = Utf8Path::new("/project");
        let includes = config_includes(
            &AnyConfigData::Legacy(LegacyConfigData {
                ignore_patterns: IgnorePattern("!**/generated".into()).into(),
                ..Default::default()
            }),
            0..0,
        )
        .unwrap();
        assert!(included_by_eslint_config(root, root, true, &includes));
        assert!(!included_by_eslint_config(
            root,
            &root.join("src/generated"),
            true,
            &includes
        ));
        assert!(!included_by_eslint_config(
            root,
            &root.join("src/.cache"),
            true,
            &includes
        ));
        assert!(included_by_eslint_config(
            root,
            &root.join("src"),
            true,
            &includes
        ));
    }

    #[test]
    fn eslint_directory_only_patterns_leave_regular_files_included() {
        let root = Utf8Path::new("/project");
        let includes = config_includes(
            &AnyConfigData::Legacy(LegacyConfigData {
                ignore_patterns: IgnorePattern("!**/input.js/".into()).into(),
                ..Default::default()
            }),
            0..0,
        )
        .unwrap();
        assert!(included_by_eslint_config(
            root,
            &root.join("input.js"),
            false,
            &includes
        ));
        assert!(!included_by_eslint_config(
            root,
            &root.join("input.js"),
            true,
            &includes
        ));
        assert!(!included_by_eslint_config(
            root,
            &root.join("input.js/child.js"),
            false,
            &includes
        ));
    }

    #[test]
    fn nested_eslint_configs_are_pruned_before_traversal() {
        let fs = biome_fs::MemoryFileSystem::default();
        let root = Utf8Path::new("/project");
        fs.insert(root.join("nested/.eslintrc.json"), b"{}");
        let mut cache = FxHashMap::default();
        assert!(!is_nested_eslint_path(&fs, root, root, false, &mut cache));
        assert!(is_nested_eslint_path(
            &fs,
            root,
            &root.join("nested"),
            true,
            &mut cache
        ));
        assert!(is_nested_eslint_path(
            &fs,
            root,
            &root.join("nested/private"),
            false,
            &mut cache
        ));
        assert!(!is_nested_eslint_path(
            &fs,
            root,
            &root.join("src"),
            true,
            &mut cache
        ));
    }

    #[test]
    fn flat_config_file_selectors() {
        use crate::execute::migrate::eslint_eslint::FlatConfigData;
        use biome_deserialize::json::deserialize_from_json_str;
        use biome_json_parser::JsonParserOptions;
        let config = deserialize_from_json_str::<FlatConfigData>(
            r#"[
                {"files":["**/*.js"]},
                {"files":[["src/**","**/*.ts"],"**/*.tsx"],"ignores":["**/*.test.ts"]},
                {"files":["**/*"]},
                {"ignores":["dist/"]}
            ]"#,
            JsonParserOptions::default(),
            "",
        )
        .into_deserialized()
        .unwrap();
        let includes = config_includes(&config.into(), 0..0).unwrap();
        let root = Utf8Path::new("/project");
        for path in ["a.js", "a.mjs", "a.cjs", "src/a.ts", "a.tsx"] {
            assert!(
                included_by_eslint_config(root, &root.join(path), false, &includes),
                "{path} should be included"
            );
        }
        for path in [
            "a.ts",
            "src/a.jsx",
            "src/a.test.ts",
            "dist/a.js",
            "dist/a.tsx",
        ] {
            assert!(
                !included_by_eslint_config(root, &root.join(path), false, &includes),
                "{path} should be ignored"
            );
        }
    }

    #[test]
    fn unsupported_eslint_ignore_patterns_prevent_migration() {
        let config = AnyConfigData::Legacy(LegacyConfigData {
            ignore_patterns: IgnorePattern("!dist/file[0-9].js".into()).into(),
            ..Default::default()
        });
        assert!(config_includes(&config, 0..0).is_none());
        assert!(ignore_file_includes(&IgnorePatterns::from("dist/file[0-9].js")).is_none());
        assert!(ignore_file_includes(&IgnorePatterns::from("!ignored-{a,b}.js")).is_none());
        assert!(parse_legacy_source_glob("!**/dist/file.js ").is_none());
    }
}
