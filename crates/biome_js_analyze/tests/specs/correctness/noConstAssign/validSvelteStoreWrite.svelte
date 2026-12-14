<!-- should not generate diagnostics -->
<script lang="ts">
import { writable } from "svelte/store";
const store = writable(0);
$store = 1;
</script>
