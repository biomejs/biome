---
"@biomejs/biome": patch
---

Fixed a false positive of [`noGlobalAssign`](https://biomejs.dev/linter/rules/no-global-assign/) in Svelte components with `html.experimentalFullSupportEnabled`, as part of [#13384](https://github.com/biomejs/biome/issues/13384). The rule reported an assignment in the instance script to a variable that the module script declares, when the variable has the name of a global such as `status`. The following code is now valid:

```svelte
<script module>
	let status = $state('idle');
</script>

<script>
	status = 'ready';
</script>
```
