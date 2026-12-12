//! Code-generator that downloads the TypeScript standard library and emits
//! Biome's built-in global type declarations.

use anyhow::bail;
use std::path::Path;

use self::collect::ScopePath;

pub mod collect;
mod emit;
pub use emit::render_global_types;
pub mod lower;
pub mod manifest;
pub mod source;

pub const DEFAULT_TYPESCRIPT_TAG: &str = "v6.0.3";

/// Commit SHA pinned alongside [`DEFAULT_TYPESCRIPT_TAG`].
pub const DEFAULT_TYPESCRIPT_SHA: &str = "050880ce59e30b356b686bd3144efe24f875ebc8";

const DOM_LIBRARY_PATH: &str = "lib/lib.dom.d.ts";

/// A pinned TypeScript release: git tag + commit SHA.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SourcePin {
    tag: String,
    sha: String,
}

impl SourcePin {
    /// Builds a TypeScript source pin from a tag and commit SHA.
    pub fn new(tag: &str, sha: &str) -> Self {
        Self {
            tag: tag.to_owned(),
            sha: sha.to_owned(),
        }
    }

    /// Git tag of the TypeScript release, for example `v6.0.3`.
    pub fn tag(&self) -> &str {
        &self.tag
    }

    /// Commit SHA the tag must resolve to.
    pub fn sha(&self) -> &str {
        &self.sha
    }
}

/// Acquires the pinned TypeScript checkout, parses `libEntries`, walks the
/// reference closure, and emits `crates/biome_js_type_info/src/generated/global_types.rs`.
pub fn run() -> anyhow::Result<()> {
    let workspace_root = xtask_glue::project_root();
    let pin = SourcePin::new(DEFAULT_TYPESCRIPT_TAG, DEFAULT_TYPESCRIPT_SHA);
    let opts = source::SourceOptions::default();
    run_with_workspace_root(&pin, &opts, &workspace_root)
}

/// Runs global-types codegen for an explicit source pin and options, writing the
/// generated module under `workspace_root`.
///
/// Tests drive the real acquire/emit path through this entry point with a
/// fixture pin and an isolated output tree.
pub fn run_with_workspace_root(
    pin: &SourcePin,
    opts: &source::SourceOptions,
    workspace_root: &Path,
) -> anyhow::Result<()> {
    let checkout = source::acquire(pin, opts)?;
    let libs = source::parse_lib_entries(&checkout)?;
    let mut source_files = source::discover(&checkout, &libs, source::PROFILE_ROOTS)?;
    if !source_files
        .iter()
        .any(|source| source.repo_relative == DOM_LIBRARY_PATH)
    {
        source_files.push(source::read_declaration_file(&checkout, DOM_LIBRARY_PATH)?);
    }
    let records = collect_discovered_sources(&source_files)?;
    let manifest = manifest::build_global_manifest(records);
    let lowered = lower::lower_global_types(&manifest, &source_files)?;
    report_gaps(&lowered);

    emit::emit_global_types(checkout.pin(), workspace_root, &lowered)?;
    Ok(())
}

/// Summarizes declaration parts that were lowered to `unknown`, most common first.
fn report_gaps(lowered: &lower::LoweredGlobalTypes) {
    let gaps = lowered.gaps();
    if gaps.is_empty() {
        return;
    }
    let mut counts = std::collections::BTreeMap::<&str, usize>::new();
    for gap in gaps {
        let reason = gap.detail.split(':').next().unwrap_or(&gap.detail);
        *counts.entry(reason).or_default() += 1;
    }
    let mut counts = counts.into_iter().collect::<Vec<_>>();
    counts.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
    eprintln!(
        "{} of {} globals contain parts lowered to unknown ({} parts):",
        gaps.iter()
            .map(|gap| gap.owner.as_str())
            .collect::<std::collections::BTreeSet<_>>()
            .len(),
        lowered.globals().len(),
        gaps.len()
    );
    for (reason, count) in counts {
        eprintln!("  {count:>5}  {reason}");
    }
}

/// Runs the typed declaration collector over every discovered source and
/// fails the run if any pinned file produced a fatal parser diagnostic.
fn collect_discovered_sources(
    source_files: &[source::DiscoveredFile],
) -> anyhow::Result<Vec<collect::DeclarationRecord>> {
    let mut records = Vec::new();
    let mut fatal_diagnostics = Vec::new();

    for source_file in source_files {
        let output = collect::collect(source_file);
        fatal_diagnostics.extend(output.coverage.iter().filter_map(|outcome| {
            let collect::CoverageOutcome::Diagnostic(diagnostic) = outcome else {
                return None;
            };
            is_fatal_collector_diagnostic(diagnostic.category).then(|| {
                format!(
                    "{}: {} at {:?} ({:?}){}",
                    diagnostic.file,
                    diagnostic.category,
                    diagnostic.range,
                    diagnostic.syntax_kind,
                    diagnostic
                        .detail
                        .as_ref()
                        .map_or_default(|detail| format!(": {detail}"))
                )
            })
        }));
        if source_file.repo_relative == DOM_LIBRARY_PATH {
            // The DOM library contributes only the declarations for the URL API.
            records.extend(output.records.into_iter().filter(|record| {
                record.scope == ScopePath::Global
                    && matches!(
                        record.declared_name.text(),
                        "URL" | "URLSearchParams" | "URLSearchParamsIterator"
                    )
            }));
        } else {
            records.extend(output.records);
        }
    }

    if !fatal_diagnostics.is_empty() {
        bail!(
            "global types collector found parser diagnostics in pinned TypeScript sources:\n{}",
            fatal_diagnostics.join("\n")
        );
    }

    Ok(records)
}

/// Categories that should abort codegen instead of being recorded as
/// coverage diagnostics.
fn is_fatal_collector_diagnostic(category: &str) -> bool {
    matches!(
        category,
        "invalid_utf8" | "parser_error" | "unsupported_root"
    )
}
