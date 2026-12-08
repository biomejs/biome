use biome_analyze::{Ast, Rule, RuleDiagnostic, context::RuleContext, declare_lint_rule};
use biome_console::markup;
use biome_diagnostics::Severity;
use biome_rule_options::use_valid_github_workflow::UseValidGithubWorkflowOptions;
use biome_yaml_syntax::YamlRoot;

use crate::github_workflow::{WorkflowIssue, is_github_workflow_path, validate_workflow};

declare_lint_rule! {
    /// Validate GitHub Actions workflow files under `.github/workflows/`.
    ///
    /// Checks workflow structure, trigger and cron syntax, permissions scopes, job dependency
    /// graphs, step configurations (including `parallel:` step blocks), `${{ }}` expression syntax
    /// and context references, deprecated workflow commands, and shell injection from untrusted
    /// `github.event.*` inputs in `run:` scripts.
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```yaml,expect_diagnostic,file=.github/workflows/ci.yaml
    /// on: push
    /// jobs:
    ///   lint:
    ///     runs-on: ubuntu-latest
    ///     steps:
    ///       - run: echo "lint"
    ///   build:
    ///     runs-on: ubuntu-latest
    ///     needs: missing-job
    ///     steps:
    ///       - run: echo "build"
    /// ```
    ///
    /// ### Valid
    ///
    /// ```yaml,file=.github/workflows/ci.yaml
    /// on: push
    /// permissions:
    ///   contents: read
    /// jobs:
    ///   build:
    ///     runs-on: ubuntu-latest
    ///     steps:
    ///       - uses: actions/checkout@v7
    ///       - parallel:
    ///           - run: cargo fmt --all --check
    ///           - run: cargo clippy --all-targets
    /// ```
    ///
    pub UseValidGithubWorkflow {
        version: "next",
        name: "useValidGithubWorkflow",
        language: "yaml",
        recommended: true,
        severity: Severity::Error,
    }
}

impl Rule for UseValidGithubWorkflow {
    type Query = Ast<YamlRoot>;
    type State = WorkflowIssue;
    type Signals = Box<[Self::State]>;
    type Options = UseValidGithubWorkflowOptions;

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        if !is_github_workflow_path(ctx.file_path()) {
            return Box::default();
        }
        validate_workflow(ctx.query()).into_boxed_slice()
    }

    fn diagnostic(_ctx: &RuleContext<Self>, state: &Self::State) -> Option<RuleDiagnostic> {
        Some(
            RuleDiagnostic::new(rule_category!(), state.range, markup! { {state.message} })
                .note(markup! { {state.advice} }),
        )
    }
}
