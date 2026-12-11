---
"@biomejs/biome": patch
---

Fixed [#13545](https://github.com/biomejs/biome/issues/13545): [`noMisleadingCharacterClass`](https://biomejs.dev/linter/rules/no-misleading-character-class/) no longer adds the `u` flag to regular expressions that are invalid with it. The rule still reports them, for example `/[👍]{$/`.
