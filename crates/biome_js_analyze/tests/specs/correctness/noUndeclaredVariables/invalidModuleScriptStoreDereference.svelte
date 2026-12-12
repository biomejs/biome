<!-- should generate diagnostics -->
<script module>
import { writable } from "svelte/store";
export const count = writable(0);
export const read = () => $count;
</script>

<script>
$count;
</script>

{$count}
