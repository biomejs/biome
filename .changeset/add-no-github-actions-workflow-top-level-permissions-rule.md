---
"@biomejs/biome": patch
---

Added the nursery rule [`noGithubActionsWorkflowTopLevelPermissions`](https://biomejs.dev/linter/rules/no-github-actions-workflow-top-level-permissions/), which requires the top-level `permissions` of a GitHub Actions workflow to explicitly disable all permissions and set them per job.

```yaml
# The workflow grants permissions at the top level.
name: CI
on: push
permissions:
  contents: read
jobs:
  build:
    name: Build
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
```
