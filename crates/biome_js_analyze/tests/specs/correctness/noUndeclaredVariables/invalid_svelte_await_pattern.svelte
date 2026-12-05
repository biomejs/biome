<!-- should generate diagnostics -->
<script>
let promise = Promise.resolve({ data: 1, items: [] });
</script>

{#await promise then { data, items: [first] }}
	{data}{first}{dta}
{:catch { message }}
	{message}{data}
{/await}
{first}{message}
