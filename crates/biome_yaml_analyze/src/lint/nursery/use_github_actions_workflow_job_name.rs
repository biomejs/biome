use crate::github_actions::{Workflow, is_github_workflow};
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
    /// The rule only checks files in a `.github/workflows` directory that end in `.yml` or
    /// `.yaml`. A job is also reported when `name` has no value, or when its value is empty or
    /// only whitespace.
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
        version: "next",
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
            .filter(|entry| entry.job.name.is_blank())
            .map(|entry| entry.range)
            .collect()
    }

    fn diagnostic(_ctx: &RuleContext<Self>, state: &Self::State) -> Option<RuleDiagnostic> {
        Some(
            RuleDiagnostic::new(
                rule_category!(),
                state,
                markup! {
                    "This job doesn't have a "<Emphasis>"name"</Emphasis>"."
                },
            )
            .note(markup! {
                "Without a name, GitHub shows the job ID in the workflow run and in pull request checks, which makes jobs harder to understand."
            })
            .note(markup! {
                "Set a non-empty "<Emphasis>"name"</Emphasis>" key that describes what the workflow job does."
            }),
        )
    }
}
