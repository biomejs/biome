<!-- should generate diagnostics -->
<script>
let promise = Promise.resolve(1);
</script>

{#await promise then value}
    {value}
{:catch error}
    {error}{value}
{/await}
{value}{error}
