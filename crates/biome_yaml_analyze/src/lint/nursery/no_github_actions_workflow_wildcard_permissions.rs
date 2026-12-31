use crate::github_actions::{Permissions, Workflow, is_github_workflow};
use biome_analyze::{
    Ast, Rule, RuleDiagnostic, RuleDomain, context::RuleContext, declare_lint_rule,
};
use biome_console::markup;
use biome_diagnostics::Severity;
use biome_rowan::TextRange;
use biome_rule_options::no_github_actions_workflow_wildcard_permissions::NoGithubActionsWorkflowWildcardPermissionsOptions;
use biome_yaml_syntax::YamlRoot;

declare_lint_rule! {
    /// Disallow wildcard permissions in a GitHub Actions workflow.
    ///
    /// The `permissions` key controls what the `GITHUB_TOKEN` of a workflow or job is allowed to
    /// do. `write-all` grants write access to every scope and `read-all` grants read access to
    /// every scope, including ones the workflow never uses. If a step is compromised, for
    /// example through a malicious dependency or an injected command, the attacker inherits all
    /// of that access. Granting only the scopes a workflow needs limits the damage.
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
    pub NoGithubActionsWorkflowWildcardPermissions {
        version: "2.6.13",
        name: "noGithubActionsWorkflowWildcardPermissions",
        language: "yaml",
        recommended: false,
        severity: Severity::Warning,
        domains: &[RuleDomain::Github],
    }
}

impl Rule for NoGithubActionsWorkflowWildcardPermissions {
    type Query = Ast<YamlRoot>;
    type State = (TextRange, &'static str);
    type Signals = Vec<Self::State>;
    type Options = NoGithubActionsWorkflowWildcardPermissionsOptions;

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        if is_github_workflow(ctx.file_path())
            && let Some(workflow) = Workflow::from_root(ctx.query())
        {
            let job_permissions = workflow
                .jobs
                .into_iter()
                .flat_map(|jobs| jobs.0)
                .filter_map(|entry| entry.job.permissions);
            workflow
                .permissions
                .into_iter()
                .chain(job_permissions)
                .filter_map(|permissions| match permissions {
                    Permissions::Wildcard { value, range } => match value.as_str() {
                        "write-all" => Some((range, "write-all")),
                        "read-all" => Some((range, "read-all")),
                        _ => None,
                    },
                    Permissions::Scopes { .. } => None,
                })
                .collect()
        } else {
            Vec::new()
        }
    }

    fn diagnostic(_ctx: &RuleContext<Self>, state: &Self::State) -> Option<RuleDiagnostic> {
        let (range, wildcard) = *state;
        let access = if wildcard == "write-all" {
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
                "Replace "<Emphasis>{wildcard}</Emphasis>" with a map of only the scopes that need access, for example "<Emphasis>"contents: "{access}""</Emphasis>"."
            }),
        )
    }
}
