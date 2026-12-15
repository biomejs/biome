<!-- should not generate diagnostics -->
<script>
const renderers = [row];
</script>

{#snippet row(label)}
    <span>{label}</span>
{/snippet}

{@render renderers[0]("a")}
