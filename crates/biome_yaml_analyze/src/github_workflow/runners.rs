//! GitHub-hosted runner label validation, OS conflict detection, and container-runner
//! compatibility checks.

use biome_rowan::TextRange;
use biome_string_case::StrLikeExtension;

use super::WorkflowIssue;
use super::spanned::{NodeKind, SpannedNode};

/// Operating system family of a known runner label.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunnerOs {
    Linux,
    MacOs,
    Windows,
}

/// Retired GitHub-hosted runner labels and their recommended replacements.
const RETIRED_RUNNERS: &[(&str, &str)] = &[
    ("ubuntu-16.04", "ubuntu-latest"),
    ("ubuntu-18.04", "ubuntu-latest"),
    ("ubuntu-20.04", "ubuntu-24.04` or `ubuntu-latest"),
    ("macos-10", "macos-latest"),
    ("macos-10.15", "macos-latest"),
    ("macos-11", "macos-latest"),
    ("macos-12", "macos-15` or `macos-latest"),
    ("macos-13", "macos-15` or `macos-latest"),
    ("macos-14", "macos-15` or `macos-latest"),
    ("windows-2016", "windows-latest"),
    ("windows-2019", "windows-2022` or `windows-latest"),
];

/// Current GitHub-hosted runner labels (2026) paired with their OS family.
const HOSTED_RUNNERS: &[(&str, RunnerOs)] = &[
    ("ubuntu-slim", RunnerOs::Linux),
    ("ubuntu-latest", RunnerOs::Linux),
    ("ubuntu-latest-4-cores", RunnerOs::Linux),
    ("ubuntu-latest-8-cores", RunnerOs::Linux),
    ("ubuntu-latest-16-cores", RunnerOs::Linux),
    ("ubuntu-26.04", RunnerOs::Linux),
    ("ubuntu-26.04-arm", RunnerOs::Linux),
    ("ubuntu-24.04", RunnerOs::Linux),
    ("ubuntu-24.04-arm", RunnerOs::Linux),
    ("ubuntu-22.04", RunnerOs::Linux),
    ("ubuntu-22.04-arm", RunnerOs::Linux),
    ("xcode-27", RunnerOs::MacOs),
    ("xcode-27-xlarge", RunnerOs::MacOs),
    ("macos-latest", RunnerOs::MacOs),
    ("macos-latest-large", RunnerOs::MacOs),
    ("macos-latest-xlarge", RunnerOs::MacOs),
    ("macos-26", RunnerOs::MacOs),
    ("macos-26-intel", RunnerOs::MacOs),
    ("macos-26-large", RunnerOs::MacOs),
    ("macos-26-xlarge", RunnerOs::MacOs),
    ("macos-15", RunnerOs::MacOs),
    ("macos-15-intel", RunnerOs::MacOs),
    ("macos-15-large", RunnerOs::MacOs),
    ("macos-15-xlarge", RunnerOs::MacOs),
    ("windows-latest", RunnerOs::Windows),
    ("windows-latest-8-cores", RunnerOs::Windows),
    ("windows-2025", RunnerOs::Windows),
    ("windows-2025-vs2026", RunnerOs::Windows),
    ("windows-2022", RunnerOs::Windows),
    ("windows-11-arm", RunnerOs::Windows),
    ("windows-11-vs2026-arm", RunnerOs::Windows),
];

/// Returns the OS family for a known GitHub-hosted or preset self-hosted OS label.
pub fn runner_os(label: &str) -> Option<RunnerOs> {
    let lower = label.to_ascii_lowercase_cow();
    if let Some((_, os)) = HOSTED_RUNNERS
        .iter()
        .find(|(known, _)| *known == lower.as_ref())
    {
        return Some(*os);
    }
    match lower.as_ref() {
        "linux" => Some(RunnerOs::Linux),
        "macos" => Some(RunnerOs::MacOs),
        "windows" => Some(RunnerOs::Windows),
        label if label.starts_with("ubuntu-") => Some(RunnerOs::Linux),
        label if label.starts_with("macos-") || label.starts_with("xcode-") => {
            Some(RunnerOs::MacOs)
        }
        label if label.starts_with("windows-") => Some(RunnerOs::Windows),
        _ => None,
    }
}

/// Validates a job's `runs-on` value for retired runner images, conflicting OS labels in a list,
/// and returns the inferred static OS when all labels point to a single known OS.
pub fn validate_runs_on(
    runs_on: &SpannedNode,
    matrix_labels: &[(&str, TextRange)],
    issues: &mut Vec<WorkflowIssue>,
) -> Option<RunnerOs> {
    match &runs_on.kind {
        NodeKind::Str(text) => {
            let label = text.text();
            if label.contains("${{") {
                return check_matrix_runner_labels(matrix_labels, issues);
            }
            check_retired_label(label, runs_on.range, issues);
            runner_os(label)
        }
        NodeKind::Seq(items) => {
            let mut first_os: Option<(RunnerOs, &str)> = None;
            let mut has_dynamic = false;
            for item in items {
                let Some(label) = item.as_str() else {
                    has_dynamic = true;
                    continue;
                };
                if label.contains("${{") {
                    has_dynamic = true;
                    continue;
                }
                check_retired_label(label, item.range, issues);
                if let Some(os) = runner_os(label) {
                    if let Some((prev_os, prev_label)) = first_os {
                        if prev_os != os {
                            issues.push(WorkflowIssue::new(
                                item.range,
                                format!(
                                    "Runner label `{label}` conflicts with `{prev_label}`: a single runner cannot satisfy multiple operating systems."
                                ),
                                "Use `strategy.matrix` to run a job on multiple operating systems.",
                            ));
                        }
                    } else {
                        first_os = Some((os, label));
                    }
                }
            }
            // Also check static labels combined with matrix labels, e.g. `[ubuntu-latest, ${{ matrix.os }}]`.
            if let Some((prev_os, prev_label)) = first_os {
                for &(label, range) in matrix_labels {
                    check_retired_label(label, range, issues);
                    if let Some(os) = runner_os(label)
                        && os != prev_os
                    {
                        issues.push(WorkflowIssue::new(
                            range,
                            format!(
                                "Runner label `{label}` conflicts with `{prev_label}`: a single runner cannot satisfy multiple operating systems."
                            ),
                            "Use `strategy.matrix` without combining conflicting OS labels in one `runs-on` list.",
                        ));
                    }
                }
            }
            if has_dynamic {
                None
            } else {
                first_os.map(|(os, _)| os)
            }
        }
        NodeKind::Map(entries) => {
            if let Some((_, labels_node)) =
                entries.iter().find(|(key, _)| key.text.text() == "labels")
            {
                return validate_runs_on(labels_node, matrix_labels, issues);
            }
            None
        }
        _ => None,
    }
}

fn check_matrix_runner_labels(
    matrix_labels: &[(&str, TextRange)],
    issues: &mut Vec<WorkflowIssue>,
) -> Option<RunnerOs> {
    let mut resolved: Option<RunnerOs> = None;
    let mut mixed = false;
    for &(label, range) in matrix_labels {
        check_retired_label(label, range, issues);
        if let Some(os) = runner_os(label) {
            match resolved {
                None => resolved = Some(os),
                Some(prev) if prev != os => mixed = true,
                Some(_) => {}
            }
        } else {
            mixed = true;
        }
    }
    if mixed { None } else { resolved }
}

fn check_retired_label(label: &str, range: TextRange, issues: &mut Vec<WorkflowIssue>) {
    let lower = label.to_ascii_lowercase_cow();
    if let Some((_, replacement)) = RETIRED_RUNNERS
        .iter()
        .find(|(retired, _)| *retired == lower.as_ref())
    {
        issues.push(WorkflowIssue::new(
            range,
            format!("GitHub-hosted runner `{label}` has been retired."),
            format!("Migrate to `{replacement}`."),
        ));
    }
}
