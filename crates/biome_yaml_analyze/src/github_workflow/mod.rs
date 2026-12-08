//! GitHub Actions workflow validation.
//!
//! Validation runs in two layers over a span-preserving YAML tree:
//!
//! - [`template_schema`] checks structure against GitHub's own workflow schema and collects the
//!   expressions in the document together with the contexts each one may use.
//! - [`semantics`] checks what the schema cannot express — triggers, cron intervals, concurrency
//!   deadlocks, the job dependency graph, matrix consistency, runner compatibility, step scoping,
//!   uses references, and security sinks — and validates each collected expression against its
//!   static types and job/step scope.

mod cron;
mod expressions;
mod runners;
mod semantics;
mod spanned;
mod template_schema;

use biome_rowan::{AstNode, TextRange};
use biome_yaml_syntax::{YamlRoot, YamlSyntaxKind, YamlTagProperty};
use camino::Utf8Path;
use std::fmt;

/// A diagnostic finding produced while validating a GitHub Actions workflow.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkflowIssue {
    pub range: TextRange,
    pub message: String,
    pub advice: String,
}

impl WorkflowIssue {
    pub fn new(range: TextRange, message: impl Into<String>, advice: impl Into<String>) -> Self {
        Self {
            range,
            message: message.into(),
            advice: advice.into(),
        }
    }
}

/// Returns `true` if `path` points to a workflow file directly under `.github/workflows/`.
pub fn is_github_workflow_path(path: &Utf8Path) -> bool {
    let is_yaml = matches!(path.extension(), Some("yml" | "yaml"));
    if !is_yaml {
        return false;
    }
    let Some(workflows_dir) = path.parent() else {
        return false;
    };
    let Some(github_dir) = workflows_dir.parent() else {
        return false;
    };
    workflows_dir.file_name() == Some("workflows") && github_dir.file_name() == Some(".github")
}

/// Validates a parsed YAML root as a GitHub Actions workflow.
pub fn validate_workflow(root: &YamlRoot) -> Vec<WorkflowIssue> {
    let mut issues = Vec::new();
    let (node, deser_diagnostics) = spanned::deserialize_spanned(root);

    for diagnostic in deser_diagnostics {
        let range = diagnostic
            .location()
            .span
            .unwrap_or_else(|| root.syntax().text_trimmed_range());
        struct DescriptionDisplay<'a>(&'a biome_diagnostics::Error);
        impl fmt::Display for DescriptionDisplay<'_> {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                self.0.description(f)
            }
        }
        let message = DescriptionDisplay(&diagnostic).to_string();
        issues.push(WorkflowIssue::new(
            range,
            if message.is_empty() {
                "Invalid YAML construct in workflow.".to_owned()
            } else {
                message
            },
            "Fix the YAML syntax or anchor reference.",
        ));
    }

    validate_tags(root, &mut issues);

    if let Some(node) = node {
        let sites = template_schema::validate(&node, &mut issues);
        semantics::validate(&node, &sites, &mut issues);
    }

    issues
}

/// Reports YAML tags that GitHub's workflow parser rejects: any tag outside the core schema, and
/// typed core tags applied to quoted scalars.
fn validate_tags(root: &YamlRoot, issues: &mut Vec<WorkflowIssue>) {
    for property in root
        .syntax()
        .descendants()
        .filter_map(YamlTagProperty::cast)
    {
        let Ok(token) = property.value_token() else {
            continue;
        };
        let tag = token.text_trimmed();
        let (is_typed, is_supported) = match tag {
            "!!null"
            | "!!bool"
            | "!!int"
            | "!!float"
            | "!<tag:yaml.org,2002:null>"
            | "!<tag:yaml.org,2002:bool>"
            | "!<tag:yaml.org,2002:int>"
            | "!<tag:yaml.org,2002:float>" => (true, true),
            "!"
            | "!!str"
            | "!!map"
            | "!!seq"
            | "!<tag:yaml.org,2002:str>"
            | "!<tag:yaml.org,2002:map>"
            | "!<tag:yaml.org,2002:seq>" => (false, true),
            _ => (false, false),
        };
        if !is_supported {
            issues.push(WorkflowIssue::new(
                token.text_trimmed_range(),
                format!("Unsupported YAML tag `{tag}`."),
                "GitHub only accepts the YAML core schema tags. Remove the tag and write the value as a plain scalar.",
            ));
            continue;
        }
        // Inspect the parent CST node directly to see whether the tag decorates a quoted scalar
        // without allocating the entire tagged subtree's text.
        let quoted = is_typed
            && property
                .syntax()
                .parent()
                .and_then(|properties| properties.parent())
                .is_some_and(|node| {
                    node.children().any(|child| {
                        matches!(
                            child.kind(),
                            YamlSyntaxKind::YAML_DOUBLE_QUOTED_SCALAR
                                | YamlSyntaxKind::YAML_SINGLE_QUOTED_SCALAR
                        )
                    })
                });
        if quoted {
            issues.push(WorkflowIssue::new(
                token.text_trimmed_range(),
                format!("The tag `{tag}` cannot apply to a quoted scalar."),
                "Remove the quotes or the tag.",
            ));
        }
    }
}
