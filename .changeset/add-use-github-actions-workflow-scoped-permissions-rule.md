---
"@biomejs/biome": patch
---

Added the nursery rule [`useGithubActionsWorkflowScopedPermissions`](https://biomejs.dev/linter/rules/use-github-actions-workflow-scoped-permissions/), which disallows the permissions `write-all` and `read-all` in GitHub Actions workflows.

```yaml
# .github/workflows/ci.yml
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
