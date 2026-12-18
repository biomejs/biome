---
"@biomejs/biome": patch
---

Added the nursery rule [`useGithubActionsWorkflowName`](https://biomejs.dev/linter/rules/use-github-actions-workflow-name/), which requires GitHub Actions workflows to have a non-empty top-level `name`.

```yaml
# The workflow missing a top-level "name" key.
on: push
jobs:
  build:
    runs-on: ubuntu-latest
```
