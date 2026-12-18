---
"@biomejs/biome": patch
---

Added the nursery rule [`noGithubActionsWorkflowWildcardPermissions`](https://biomejs.dev/linter/rules/no-github-actions-workflow-wildcard-permissions/), which disallows wildcard permissions (`write-all` & `read-all`) in a GitHub Actions workflow.

```yaml
# The workflow uses wildcard permissions.
name: CI
on: push
permissions: write-all
jobs:
  build:
    name: Build
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
```
