use crate::github_actions::{Workflow, WorkflowName, is_github_workflow};
use biome_analyze::{
    Ast, Rule, RuleDiagnostic, RuleDomain, context::RuleContext, declare_lint_rule,
};
use biome_console::markup;
use biome_diagnostics::Severity;
use biome_rowan::{AstNode, TextRange};
use biome_rule_options::use_github_actions_workflow_name::UseGithubActionsWorkflowNameOptions;
use biome_yaml_syntax::YamlRoot;

declare_lint_rule! {
    /// Require a `name` for GitHub Actions workflows.
    ///
    /// GitHub shows the `name` of a workflow in the Actions tab, in pull request checks, and in
    /// notifications. When a workflow has no `name`, GitHub shows the path of the file instead,
    /// for example `.github/workflows/ci.yml`. A short, descriptive name makes the workflow easier
    /// to find and to tell apart from the other workflows of the repository.
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```yaml,file=.github/workflows/ci.yml,expect_diagnostic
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
    ///     runs-on: ubuntu-latest
    ///     steps:
    ///       - run: echo "Hello"
    /// ```
    ///
    pub UseGithubActionsWorkflowName {
        version: "2.6.12",
        name: "useGithubActionsWorkflowName",
        language: "yaml",
        recommended: false,
        severity: Severity::Warning,
        domains: &[RuleDomain::Github],
    }
}

impl Rule for UseGithubActionsWorkflowName {
    type Query = Ast<YamlRoot>;
    type State = TextRange;
    type Signals = Option<Self::State>;
    type Options = UseGithubActionsWorkflowNameOptions;

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        if !is_github_workflow(ctx.file_path()) {
            return None;
        }

        let root = ctx.query();
        match Workflow::from_root(root)?.name {
            WorkflowName::Missing => Some(root.range()),
            WorkflowName::NotString(range) => Some(range),
            WorkflowName::Named { text, range } => text.trim().is_empty().then_some(range),
        }
    }

    fn diagnostic(_ctx: &RuleContext<Self>, state: &Self::State) -> Option<RuleDiagnostic> {
        Some(
            RuleDiagnostic::new(
                rule_category!(),
                state,
                markup! {
                    "This GitHub Actions workflow doesn't have a valid "<Emphasis>"name"</Emphasis>"."
                },
            )
            .note(markup! {
                "Without a name, GitHub shows the path of the workflow file in the Actions tab and in pull request checks, which makes workflows harder to tell apart."
            })
            .note(markup! {
                "Set a non-empty, descriptive top-level "<Emphasis>"name"</Emphasis>" that describes what the workflow does."
            }),
        )
    }
}
