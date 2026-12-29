use crate::github_actions::{
    CompositeAction, UseReference, Workflow, is_github_action, is_github_workflow,
};
use biome_analyze::{
    Ast, Rule, RuleDiagnostic, RuleDomain, context::RuleContext, declare_lint_rule,
};
use biome_console::markup;
use biome_diagnostics::Severity;
use biome_rowan::TextRange;
use biome_rule_options::use_github_actions_pinned_ref::UseGithubActionsPinnedRefOptions;
use biome_yaml_syntax::YamlRoot;

declare_lint_rule! {
    /// Require GitHub Actions references to use a full commit SHA.
    ///
    /// Version tags and branch names can be changed to point to malicious code. Pinning an action
    /// or reusable workflow to a commit SHA prevents the reference from changing, but does not
    /// guarantee that the pinned code is safe.
    ///
    /// This rule does not check local actions, local reusable workflows, and Docker container references.
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```yaml,file=.github/workflows/ci.yaml,expect_diagnostic
    /// name: CI
    /// on: push
    /// jobs:
    ///   build:
    ///     runs-on: ubuntu-latest
    ///     steps:
    ///       - uses: actions/checkout@v7
    /// ```
    ///
    /// ```yaml,file=.github/workflows/ci.yaml,expect_diagnostic
    /// name: CI
    /// on: push
    /// jobs:
    ///   build:
    ///     uses: org/build-workflow/.github/workflows/build.yaml@v1
    /// ```
    ///
    /// ```yaml,file=.github/actions/setup/action.yaml,expect_diagnostic
    /// name: Setup
    /// description: Set up the project
    /// runs:
    ///   using: composite
    ///   steps:
    ///     - uses: actions/setup-node@v7
    /// ```
    ///
    /// ### Valid
    ///
    /// ```yaml,file=.github/workflows/ci.yaml
    /// name: CI
    /// on: push
    /// jobs:
    ///   build:
    ///     runs-on: ubuntu-latest
    ///     steps:
    ///       - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1
    /// ```
    ///
    /// ```yaml,file=.github/workflows/ci.yaml
    /// name: CI
    /// on: push
    /// jobs:
    ///   build:
    ///     uses: org/build-workflow/.github/workflows/build.yaml@e83c5163316f89bfbde7d9ab23ca2e25604af290
    /// ```
    ///
    /// ```yaml,file=.github/workflows/ci.yaml
    /// name: CI
    /// on: push
    /// jobs:
    ///   build:
    ///     uses: ./.github/workflows/build.yaml
    /// ```
    ///
    /// ```yaml,file=.github/workflows/ci.yaml
    /// name: CI
    /// on: push
    /// jobs:
    ///   test:
    ///     runs-on: ubuntu-latest
    ///     steps:
    ///       - uses: ./.github/actions/test
    /// ```
    ///
    /// ```yaml,file=.github/workflows/ci.yaml
    /// name: CI
    /// on: push
    /// jobs:
    ///   test:
    ///     runs-on: ubuntu-latest
    ///     steps:
    ///       - uses: docker://alpine:3.20
    /// ```
    ///
    /// ```yaml,file=.github/actions/setup/action.yaml
    /// name: Setup
    /// description: Set up the project
    /// runs:
    ///   using: composite
    ///   steps:
    ///     - uses: actions/setup-node@8fccf151e3ba8038c300f83b40c8fd1e94f9c5ce
    /// ```
    ///
    pub UseGithubActionsPinnedRef {
        version: "next",
        name: "useGithubActionsPinnedRef",
        language: "yaml",
        recommended: false,
        severity: Severity::Error,
        domains: &[RuleDomain::Github],
    }
}

impl Rule for UseGithubActionsPinnedRef {
    type Query = Ast<YamlRoot>;
    type State = TextRange;
    type Signals = Vec<Self::State>;
    type Options = UseGithubActionsPinnedRefOptions;

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        let mut unpinned = Vec::new();
        if is_github_workflow(ctx.file_path()) {
            let Some(workflow) = Workflow::from_root(ctx.query()) else {
                return unpinned;
            };
            if let Some(jobs) = workflow.jobs {
                for entry in jobs.0 {
                    if let Some(uses) = entry.job.uses.as_ref() {
                        push_unpinned(uses, &mut unpinned);
                    }
                    if let Some(steps) = entry.job.steps {
                        for step in steps.0 {
                            if let Some(uses) = step.step.uses.as_ref() {
                                push_unpinned(uses, &mut unpinned);
                            }
                        }
                    }
                }
            }
        } else if is_github_action(ctx.file_path()) {
            let Some(action) = CompositeAction::from_root(ctx.query()) else {
                return unpinned;
            };
            let Some(runs) = action
                .runs
                .filter(|runs| runs.using.as_deref() == Some("composite"))
            else {
                return unpinned;
            };
            if let Some(steps) = runs.steps {
                for step in steps.0 {
                    if let Some(uses) = step.step.uses.as_ref() {
                        push_unpinned(uses, &mut unpinned);
                    }
                }
            }
        }
        unpinned
    }

    fn diagnostic(_ctx: &RuleContext<Self>, range: &Self::State) -> Option<RuleDiagnostic> {
        Some(
            RuleDiagnostic::new(
                rule_category!(),
                range,
                markup! {
                    "This GitHub Actions reference is not pinned to a commit SHA."
                },
            )
            .note(markup! {
                "Version tags and branch names can be changed to point to malicious code, which the workflow may then run."
            })
            .note(markup! {
                "Use the full commit SHA instead of a version tag or branch name."
            }),
        )
    }
}

fn push_unpinned(uses: &UseReference, unpinned: &mut Vec<TextRange>) {
    let text = uses.text.as_str();
    if text.starts_with("./") || text.starts_with("docker://") {
        return;
    }

    let is_commit_sha = text.rsplit_once('@').is_some_and(|(_, reference)| {
        reference.len() == 40 && reference.bytes().all(|byte| byte.is_ascii_hexdigit())
    });
    if !is_commit_sha {
        unpinned.push(uses.range);
    }
}
