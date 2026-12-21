use super::{
    eslint, eslint_eslint::AnyConfigData, eslint_to_biome::to_biome_includes,
    ignorefile::IgnorePatterns,
};
use biome_fs::FileSystem;
use biome_glob::{CandidatePath, NormalizedGlob};
use camino::Utf8Path;
use ignore::gitignore::{Gitignore, GitignoreBuilder};
use std::ops::Range;

pub(super) enum SourceIncludes {
    Legacy(Gitignore),
    Flat {
        globs: Vec<SourceGlob>,
        selectors: Vec<FlatSelector>,
    },
}

pub(super) fn included_by_eslint_config(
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
    match includes {
        SourceIncludes::Legacy(ignores) => {
            !ignores.matched(relative, is_dir).is_ignore()
                && relative
                    .ancestors()
                    .skip(1)
                    .take_while(|parent| !parent.as_str().is_empty())
                    .all(|parent| !ignores.matched(parent, true).is_ignore())
        }
        SourceIncludes::Flat { globs, selectors } => {
            let candidate = CandidatePath::new(relative);
            let included = if is_dir {
                candidate.matches_directory_with_exceptions(globs.iter().map(|entry| &entry.glob))
            } else {
                matches_file_ignores(&candidate, globs)
                    && (matches!(relative.extension(), Some("js" | "mjs" | "cjs"))
                        || selectors
                            .iter()
                            .any(|selector| selector.matches(&candidate)))
            };
            included
                && relative
                    .ancestors()
                    .skip(1)
                    .take_while(|parent| !parent.as_str().is_empty())
                    .all(|parent| {
                        CandidatePath::new(parent).matches_directory_with_exceptions(
                            globs.iter().map(|entry| &entry.glob),
                        )
                    })
        }
    }
}

pub(super) fn source_includes(
    fs: &dyn FileSystem,
    config: &AnyConfigData,
    package_ignore_range: Range<usize>,
    ignore_file: Result<&IgnorePatterns, &std::io::Error>,
) -> Option<SourceIncludes> {
    if let AnyConfigData::Legacy(config) = config {
        let mut builder = legacy_builder(config, package_ignore_range)?;
        match ignore_file {
            Ok(ignore_patterns) => {
                for pattern in ignore_patterns.original.lines() {
                    add_legacy_pattern(&mut builder, pattern)?;
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                let package = eslint::read_package_json(fs, Utf8Path::new(""))?;
                if let Some(patterns) = package.get("eslintIgnore") {
                    for pattern in patterns.as_array()? {
                        add_legacy_pattern(&mut builder, pattern.as_str()?)?;
                    }
                }
            }
            Err(_) => return None,
        }
        return Some(SourceIncludes::Legacy(builder.build().ok()?));
    }
    config_includes(config, package_ignore_range)
}

fn legacy_builder(
    config: &super::eslint_eslint::LegacyConfigData,
    package_ignore_range: Range<usize>,
) -> Option<GitignoreBuilder> {
    if config.no_inline_config
        || config
            .overrides
            .iter()
            .any(|config| config.no_inline_config)
    {
        return None;
    }
    let mut builder = GitignoreBuilder::new(".");
    builder.case_insensitive(true).ok()?;
    for pattern in [".*", "!.eslintrc.*"] {
        add_legacy_pattern(&mut builder, pattern)?;
    }
    for (index, pattern) in config.ignore_patterns.iter().enumerate() {
        if !package_ignore_range.contains(&index) {
            add_legacy_pattern(&mut builder, &pattern.original)?;
        }
    }
    Some(builder)
}

fn add_legacy_pattern(builder: &mut GitignoreBuilder, pattern: &str) -> Option<()> {
    if pattern.starts_with('#') {
        return Some(());
    }
    if pattern.contains(['{', '}', '\n', '\r']) {
        return None;
    }
    builder.add_line(None, pattern).ok()?;
    Some(())
}

fn config_includes(
    config: &AnyConfigData,
    package_ignore_range: Range<usize>,
) -> Option<SourceIncludes> {
    match config {
        AnyConfigData::Legacy(config) => Some(SourceIncludes::Legacy(
            legacy_builder(config, package_ignore_range)?.build().ok()?,
        )),
        AnyConfigData::Flat(config) => {
            let ignores: Vec<_> = config
                .0
                .iter()
                .filter(|config| config.is_global_ignores())
                .flat_map(|config| config.ignores.iter().map(AsRef::as_ref))
                .collect();
            let globs = flat_ignores(&ignores)?;
            let mut selectors = Vec::new();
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
                    selectors.push(FlatSelector {
                        files,
                        ignores: flat_ignores(&config.ignores)?,
                    });
                }
            }
            Some(SourceIncludes::Flat { globs, selectors })
        }
    }
}

pub(super) struct SourceGlob {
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

pub(super) struct FlatSelector {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::execute::migrate::eslint_eslint::{IgnorePattern, LegacyConfigData};

    #[test]
    fn eslint_ignores_are_relative_to_the_working_directory() {
        let config = AnyConfigData::Legacy(LegacyConfigData {
            ignore_patterns: IgnorePattern::new("dist/**").into(),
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
                ignore_patterns: IgnorePattern::new("/input.js").into(),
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
                ignore_patterns: IgnorePattern::new("generated").into(),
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
                ignore_patterns: IgnorePattern::new("input.js/").into(),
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
    fn legacy_inline_config_disabled() {
        let config = AnyConfigData::Legacy(LegacyConfigData {
            no_inline_config: true,
            ..Default::default()
        });
        assert!(config_includes(&config, 0..0).is_none());
    }

    #[test]
    fn gitignore_comments_can_contain_braces() {
        let mut builder = GitignoreBuilder::new(".");
        assert!(add_legacy_pattern(&mut builder, "# Ignore {generated} files").is_some());
        assert!(add_legacy_pattern(&mut builder, "file{1,2}.js").is_none());
    }

    #[test]
    fn gitignore_character_classes() {
        let config = AnyConfigData::Legacy(LegacyConfigData {
            ignore_patterns: IgnorePattern::new("dist/file[0-9].js").into(),
            ..Default::default()
        });
        let includes = config_includes(&config, 0..0).unwrap();
        let root = Utf8Path::new("/project");
        assert!(!included_by_eslint_config(
            root,
            &root.join("dist/file1.js"),
            false,
            &includes
        ));
        assert!(included_by_eslint_config(
            root,
            &root.join("dist/filex.js"),
            false,
            &includes
        ));
    }
}
