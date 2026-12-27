<!-- should generate diagnostics -->
<script>
import Row from "./Row.svelte";
import format from "./format.js";
let items = [];
</script>

{#each items as Row}
    {Row}
{/each}

{#snippet cell(format)}
    {format}
{/snippet}
{@render cell(1)}
