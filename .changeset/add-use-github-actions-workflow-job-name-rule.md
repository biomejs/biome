---
"@biomejs/biome": patch
---

Added the nursery rule [`useGithubActionsWorkflowJobName`](https://biomejs.dev/linter/rules/use-github-actions-workflow-job-name/), which requires the jobs of GitHub Actions workflows to have a non-empty `name`.

```yaml
# The workflow job missing a "name" key.
name: CI
on: push
jobs:
  build:
    runs-on: ubuntu-latest
```
