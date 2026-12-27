<!-- should not generate diagnostics -->
<script>
export let name = "world";
let greeting = "hello";
$: message = `${greeting} ${name}`;
</script>

{message}
