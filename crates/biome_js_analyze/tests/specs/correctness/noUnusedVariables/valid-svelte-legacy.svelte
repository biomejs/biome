<!-- should not generate diagnostics -->
<script>
export let name = "world";
let greeting = "hello";
$: message = `${greeting} ${name}`;
</script>

<svelte:component this={$$props.component} />
