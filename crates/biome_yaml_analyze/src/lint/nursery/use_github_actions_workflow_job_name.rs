use crate::github_actions::{Workflow, WorkflowName, is_github_workflow};
use biome_analyze::{
    Ast, Rule, RuleDiagnostic, RuleDomain, context::RuleContext, declare_lint_rule,
};
use biome_console::markup;
use biome_diagnostics::Severity;
use biome_rowan::TextRange;
use biome_rule_options::use_github_actions_workflow_job_name::UseGithubActionsWorkflowJobNameOptions;
use biome_yaml_syntax::YamlRoot;

declare_lint_rule! {
    /// Require a `name` for the jobs of GitHub Actions workflows.
    ///
    /// GitHub shows the `name` of a job in the workflow run, in pull request checks, and in
    /// notifications. When a job has no `name`, GitHub shows its job ID instead, for example
    /// `build`. A descriptive name makes the job easier to understand, and lets the ID stay short
    /// and stable for use in `needs`.
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```yaml,file=.github/workflows/ci.yml,expect_diagnostic
    /// name: CI
    /// on: push
    /// jobs:
    ///   build:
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
    /// jobs:
    ///   build:
    ///     name: Build
    ///     runs-on: ubuntu-latest
    ///     steps:
    ///       - run: echo "Hello"
    /// ```
    ///
    pub UseGithubActionsWorkflowJobName {
        version: "2.6.12",
        name: "useGithubActionsWorkflowJobName",
        language: "yaml",
        recommended: false,
        severity: Severity::Warning,
        domains: &[RuleDomain::Github],
    }
}

impl Rule for UseGithubActionsWorkflowJobName {
    type Query = Ast<YamlRoot>;
    type State = TextRange;
    type Signals = Vec<Self::State>;
    type Options = UseGithubActionsWorkflowJobNameOptions;

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        if !is_github_workflow(ctx.file_path()) {
            return Vec::new();
        }

        let Some(jobs) = Workflow::from_root(ctx.query()).and_then(|workflow| workflow.jobs) else {
            return Vec::new();
        };
        jobs.0
            .into_iter()
            .filter_map(|entry| match entry.job.name {
                WorkflowName::Missing => Some(entry.range),
                WorkflowName::NotString(range) => Some(range),
                WorkflowName::Named { text, range } => text.trim().is_empty().then_some(range),
            })
            .collect()
    }

    fn diagnostic(_ctx: &RuleContext<Self>, state: &Self::State) -> Option<RuleDiagnostic> {
        Some(
            RuleDiagnostic::new(
                rule_category!(),
                state,
                markup! {
                    "This GitHub Actions workflow job doesn't have a valid "<Emphasis>"name"</Emphasis>"."
                },
            )
            .note(markup! {
                "Without a name, GitHub shows the job ID in the workflow run and in pull request checks, which makes jobs harder to understand."
            })
            .note(markup! {
                "Set a non-empty "<Emphasis>"name"</Emphasis>" that describes what the workflow job does."
            }),
        )
    }
}
