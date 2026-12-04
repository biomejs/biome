---
"@biomejs/biome": patch
---

Fixed the safe fix of [`useNamingConvention`](https://biomejs.dev/linter/rules/use-naming-convention/) in Vue, Svelte, and Astro components with `html.experimentalFullSupportEnabled`, as part of [#13384](https://github.com/biomejs/biome/issues/13384). The fix renamed a variable in the script but not in the template, which broke the component. Biome still reports the variable, and no longer offers the fix when the template uses it:

```svelte
<script>
	const user_name = "Ada";
</script>

<p>{user_name}</p>
```
