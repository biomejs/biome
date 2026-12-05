---
"@biomejs/biome": patch
---

Fixed a false positive of [`noGlobalAssign`](https://biomejs.dev/linter/rules/no-global-assign/) in Svelte components when Full Support is enabled. The rule reported an assignment in the instance script to a variable that the module script declares, when the variable has the name of a global such as `status`. The following code is now valid:

```svelte
<script module>
	let status = $state('idle');
</script>

<script>
	status = 'ready';
</script>
```
