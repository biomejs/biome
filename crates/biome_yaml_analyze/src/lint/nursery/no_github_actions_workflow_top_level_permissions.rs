use crate::github_actions::{Permissions, Workflow, is_github_workflow};
use biome_analyze::{
    Ast, Rule, RuleDiagnostic, RuleDomain, context::RuleContext, declare_lint_rule,
};
use biome_console::markup;
use biome_diagnostics::Severity;
use biome_rowan::{AstNode, TextRange};
use biome_rule_options::no_github_actions_workflow_top_level_permissions::NoGithubActionsWorkflowTopLevelPermissionsOptions;
use biome_yaml_syntax::YamlRoot;

declare_lint_rule! {
    /// Require permissions for a GitHub Actions workflow to be set per job.
    ///
    /// The `permissions` key controls what the `GITHUB_TOKEN` is allowed to do. Permissions set at
    /// the top of a workflow are inherited by every job, including jobs that are added later and
    /// don't need that access. If a step in one of those jobs is compromised, the attacker
    /// inherits all of those permissions.
    ///
    /// Without a top-level `permissions` key, jobs that don't set their own inherit the default
    /// permissions from the repository or organization settings, which are often broader than the
    /// job needs.
    ///
    /// This rule requires the top level to explicitly grant no permissions, and requires each job to
    /// declare the permissions it needs. Use `permissions: {}` to disable every permission by
    /// default. A map in which every scope is set to `none`, such as `{ contents: none }`, is also
    /// allowed.
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```yaml,file=.github/workflows/missing.yml,expect_diagnostic
    /// name: CI
    /// on: push
    /// jobs:
    ///   build:
    ///     name: Build
    ///     runs-on: ubuntu-latest
    ///     permissions:
    ///       contents: read
    ///     steps:
    ///       - run: echo "Hello"
    /// ```
    ///
    /// ```yaml,file=.github/workflows/scoped.yml,expect_diagnostic
    /// name: CI
    /// on: push
    /// permissions:
    ///   contents: read
    /// jobs:
    ///   build:
    ///     name: Build
    ///     runs-on: ubuntu-latest
    ///     steps:
    ///       - run: echo "Hello"
    /// ```
    ///
    /// ### Valid
    ///
    /// ```yaml,file=.github/workflows/ci.yml
    /// name: CI
    /// on: push
    /// permissions: {}
    /// jobs:
    ///   build:
    ///     name: Build
    ///     runs-on: ubuntu-latest
    ///     permissions:
    ///       contents: read
    ///     steps:
    ///       - run: echo "Hello"
    /// ```
    ///
    pub NoGithubActionsWorkflowTopLevelPermissions {
        version: "next",
        name: "noGithubActionsWorkflowTopLevelPermissions",
        language: "yaml",
        recommended: false,
        severity: Severity::Warning,
        domains: &[RuleDomain::Github],
    }
}

impl Rule for NoGithubActionsWorkflowTopLevelPermissions {
    type Query = Ast<YamlRoot>;
    type State = IssueKind;
    type Signals = Option<Self::State>;
    type Options = NoGithubActionsWorkflowTopLevelPermissionsOptions;

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        if !is_github_workflow(ctx.file_path()) {
            return None;
        }

        let root = ctx.query();
        match Workflow::from_root(root)?.permissions {
            None => Some(IssueKind::Missing(root.range())),
            Some(Permissions::Scopes { scopes, range, .. }) => {
                if scopes.is_empty() || scopes.values().all(|access| access == "none") {
                    return None;
                }

                Some(IssueKind::Granted(range))
            }
            Some(Permissions::Wildcard { value, range }) => Some(match value.as_str() {
                "read-all" | "write-all" => IssueKind::Granted(range),
                _ => IssueKind::Unrecognized(range),
            }),
        }
    }

    fn diagnostic(_ctx: &RuleContext<Self>, state: &Self::State) -> Option<RuleDiagnostic> {
        Some(match state {
            IssueKind::Missing(range) => RuleDiagnostic::new(
                rule_category!(),
                range,
                markup! {
                    "This workflow doesn't explicitly disable the top-level permissions."
                },
            )
            .note(markup! {
                "Jobs that don't set their own "<Emphasis>"permissions"</Emphasis>" inherit the default permissions from the repository or organization settings, which are often broader than the job needs."
            })
            .note(markup! {
                "Add "<Emphasis>"permissions: {}"</Emphasis>" at the top of the workflow to explicitly disable all permissions, then set permissions per job."
            }),
            IssueKind::Granted(range) => RuleDiagnostic::new(
                rule_category!(),
                range,
                markup! {
                    "These top-level permissions are granted to every job in the workflow."
                },
            )
            .note(markup! {
                "Every job inherits these permissions, including jobs added later that don't need them, so a compromised step in any job gets the same access."
            })
            .note(markup! {
                "Replace the top-level permissions with "<Emphasis>"permissions: {}"</Emphasis>" to explicitly disable all permissions, then set permissions per job."
            }),
            IssueKind::Unrecognized(range) => RuleDiagnostic::new(
                rule_category!(),
                range,
                markup! {
                    "Invalid top-level "<Emphasis>"permissions"</Emphasis>" value."
                },
            )
            .note(markup! {
                "Accepted values are "<Emphasis>"read-all"</Emphasis>", "<Emphasis>"write-all"</Emphasis>", or a map of scopes, so this value doesn't disable the top-level permissions."
            })
            .note(markup! {
                "Replace the value with "<Emphasis>"{}"</Emphasis>", without quotes, to explicitly disable all permissions, then set permissions per job."
            }),
        })
    }
}

pub enum IssueKind {
    /// The workflow has no top-level `permissions` key.
    Missing(TextRange),
    /// The workflow grants permissions at the top level.
    Granted(TextRange),
    /// The top-level `permissions` is a string other than `read-all` or `write-all`.
    Unrecognized(TextRange),
}
