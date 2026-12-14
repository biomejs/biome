<!-- should not generate diagnostics -->
<script>
import { writable } from "svelte/store";
const count = writable(0);
const name = writable("");
</script>

<input bind:value={$name} />
{$count}
