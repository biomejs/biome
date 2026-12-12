use crate::github_actions::{Workflow, is_github_workflow};
use biome_analyze::{
    Ast, Rule, RuleDiagnostic, RuleDomain, context::RuleContext, declare_lint_rule,
};
use biome_console::markup;
use biome_diagnostics::Severity;
use biome_rowan::TextRange;
use biome_rule_options::use_github_actions_workflow_scoped_permissions::UseGithubActionsWorkflowScopedPermissionsOptions;
use biome_yaml_syntax::YamlRoot;

declare_lint_rule! {
    /// Disallow `permissions: write-all` and `permissions: read-all` in GitHub Actions workflows.
    ///
    /// The `permissions` key controls what the `GITHUB_TOKEN` of a workflow or job is allowed to
    /// do. `write-all` grants write access to every scope and `read-all` grants read access to
    /// every scope, including ones the workflow never uses. If a step is compromised, for
    /// example through a malicious dependency or an injected command, the attacker inherits all
    /// of that access. Granting only the scopes a workflow needs limits the damage.
    ///
    /// The rule only checks files in a `.github/workflows` directory that end in `.yml` or
    /// `.yaml`. It reports `permissions: write-all` and `permissions: read-all` at the top level
    /// of a workflow and in jobs.
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```yaml,file=.github/workflows/ci.yml,expect_diagnostic
    /// name: CI
    /// on: push
    /// permissions: write-all
    /// jobs:
    ///   build:
    ///     name: Build
    ///     runs-on: ubuntu-latest
    ///     steps:
    ///       - run: echo "Hello"
    /// ```
    ///
    /// ```yaml,file=.github/workflows/job.yml,expect_diagnostic
    /// name: CI
    /// on: push
    /// jobs:
    ///   build:
    ///     name: Build
    ///     runs-on: ubuntu-latest
    ///     permissions: write-all
    ///     steps:
    ///       - run: echo "Hello"
    /// ```
    ///
    /// ```yaml,file=.github/workflows/read.yml,expect_diagnostic
    /// name: CI
    /// on: push
    /// permissions: read-all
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
    pub UseGithubActionsWorkflowScopedPermissions {
        version: "next",
        name: "useGithubActionsWorkflowScopedPermissions",
        language: "yaml",
        recommended: false,
        severity: Severity::Warning,
        domains: &[RuleDomain::Github],
    }
}

impl Rule for UseGithubActionsWorkflowScopedPermissions {
    type Query = Ast<YamlRoot>;
    type State = (TextRange, &'static str);
    type Signals = Vec<Self::State>;
    type Options = UseGithubActionsWorkflowScopedPermissionsOptions;

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        if !is_github_workflow(ctx.file_path()) {
            return Vec::new();
        }

        let Some(workflow) = Workflow::from_root(ctx.query()) else {
            return Vec::new();
        };
        let job_permissions = workflow
            .jobs
            .into_iter()
            .flat_map(|jobs| jobs.0)
            .filter_map(|entry| entry.job.permissions);
        workflow
            .permissions
            .into_iter()
            .chain(job_permissions)
            .filter_map(|permissions| {
                let shorthand = match permissions.shorthand.as_deref()? {
                    "write-all" => "write-all",
                    "read-all" => "read-all",
                    _ => return None,
                };
                Some((permissions.range, shorthand))
            })
            .collect()
    }

    fn diagnostic(_ctx: &RuleContext<Self>, state: &Self::State) -> Option<RuleDiagnostic> {
        let (range, shorthand) = *state;
        let access = if shorthand == "write-all" {
            "write"
        } else {
            "read"
        };
        Some(
            RuleDiagnostic::new(
                rule_category!(),
                range,
                markup! {
                    "This "<Emphasis>"permissions"</Emphasis>" key grants "{access}" access to every scope."
                },
            )
            .note(markup! {
                "If a step is compromised, it can use the token to reach everything the token has access to, including scopes the workflow doesn't need."
            })
            .note(markup! {
                "Replace "<Emphasis>{shorthand}</Emphasis>" with a map of only the scopes that need access, for example "<Emphasis>"contents: read"</Emphasis>"."
            }),
        )
    }
}
