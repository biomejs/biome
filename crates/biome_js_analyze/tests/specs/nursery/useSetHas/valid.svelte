<!-- should not generate diagnostics -->
<script>
if (cond) {
	var inBlock = [1, 2, 3];
}
const hasInBlock = (value) => inBlock.includes(value);
const items = [1, 2, 3];
const has = (value) => items.includes(value);
</script>
<p>{items[0]} {inBlock[0]}</p>
{#each xs as x}
	{const list = [1, 2], hasList = (value) => list.includes(value)}
	<p>{hasList(x)} {list[0]}</p>
{/each}
