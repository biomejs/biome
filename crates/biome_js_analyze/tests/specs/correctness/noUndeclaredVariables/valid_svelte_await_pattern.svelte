<!-- should not generate diagnostics -->
<script>
let promise = Promise.resolve({ a: 1 });
</script>

{#await promise then { a }}
    {a}
{:catch error}
    {error.message}
{/await}
