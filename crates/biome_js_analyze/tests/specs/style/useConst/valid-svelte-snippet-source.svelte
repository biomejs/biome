<!-- should not generate diagnostics -->
<script>
let hello = "Hello World";
let count = 0;
let checked = false;
</script>

<input bind:value={hello} />
<input type="checkbox" bind:checked />
<button onclick={() => count++}>{count}</button>
