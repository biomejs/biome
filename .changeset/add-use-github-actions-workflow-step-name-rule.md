---
"@biomejs/biome": patch
---

Added the nursery rule [`useGithubActionsWorkflowStepName`](https://biomejs.dev/linter/rules/use-github-actions-workflow-step-name/), which requires the steps of GitHub Actions workflows to have a non-empty `name`.

```yaml
# The workflow step missing a "name" key.
name: CI
on: push
jobs:
  build:
    name: Build
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
```
