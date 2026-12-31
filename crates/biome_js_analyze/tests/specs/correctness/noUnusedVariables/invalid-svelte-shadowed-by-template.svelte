<!-- should generate diagnostics -->
<script>
let items = [];
let item = 1;
let label = "outer";
</script>

{#each items as item}
    {item}
{/each}

{#snippet row(label)}
    {label}
{/snippet}
{@render row("a")}
