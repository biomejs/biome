use crate::github_actions::{Workflow, WorkflowName, is_github_workflow};
use biome_analyze::{
    Ast, Rule, RuleDiagnostic, RuleDomain, context::RuleContext, declare_lint_rule,
};
use biome_console::markup;
use biome_diagnostics::Severity;
use biome_rowan::TextRange;
use biome_rule_options::use_github_actions_workflow_step_name::UseGithubActionsWorkflowStepNameOptions;
use biome_yaml_syntax::YamlRoot;

declare_lint_rule! {
    /// Require a `name` for the steps of GitHub Actions workflows.
    ///
    /// GitHub shows the `name` of a step in the log of a job. When a step has no `name`, GitHub
    /// shows the action it uses or the command it runs instead, for example
    /// `Run actions/checkout@v4`. A descriptive name makes the log easier to read, and makes it
    /// clear what a step is for without reading its command.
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
    ///     name: Build
    ///     runs-on: ubuntu-latest
    ///     steps:
    ///       - uses: actions/checkout@v4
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
    ///       - name: Check out the repository
    ///         uses: actions/checkout@v4
    /// ```
    ///
    pub UseGithubActionsWorkflowStepName {
        version: "2.6.12",
        name: "useGithubActionsWorkflowStepName",
        language: "yaml",
        recommended: false,
        severity: Severity::Warning,
        domains: &[RuleDomain::Github],
    }
}

impl Rule for UseGithubActionsWorkflowStepName {
    type Query = Ast<YamlRoot>;
    type State = TextRange;
    type Signals = Vec<Self::State>;
    type Options = UseGithubActionsWorkflowStepNameOptions;

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        if is_github_workflow(ctx.file_path())
            && let Some(jobs) = Workflow::from_root(ctx.query()).and_then(|workflow| workflow.jobs)
        {
            return jobs
                .0
                .into_iter()
                .filter_map(|entry| entry.job.steps)
                .flat_map(|steps| steps.0)
                .filter_map(|entry| match entry.step.name {
                    WorkflowName::Missing => Some(entry.range),
                    WorkflowName::NotString(range) => Some(range),
                    WorkflowName::Named { text, range } => text.trim().is_empty().then_some(range),
                })
                .collect();
        }

        Vec::new()
    }

    fn diagnostic(_ctx: &RuleContext<Self>, state: &Self::State) -> Option<RuleDiagnostic> {
        Some(
            RuleDiagnostic::new(
                rule_category!(),
                state,
                markup! {
                    "This GitHub Actions workflow step doesn't have a "<Emphasis>"name"</Emphasis>"."
                },
            )
            .note(markup! {
                "Without a name, GitHub shows the action or the command of the step in the job log, which makes it harder to see what the step is for."
            })
            .note(markup! {
                "Set a non-empty "<Emphasis>"name"</Emphasis>" that describes what the workflow step does."
            }),
        )
    }
}
