<!-- should generate diagnostics -->
<script>
let constant = "constant";
let state = $state({ count: 0 });
let written = "before";
let shadowed = "outer";
</script>

{constant}
<button onclick={() => state.count++}>{state.count}</button>
<button onclick={() => (written = "after")}>{written}</button>
{#snippet row(shadowed)}
    <button onclick={() => (shadowed = "inner")}>{shadowed}</button>
{/snippet}
