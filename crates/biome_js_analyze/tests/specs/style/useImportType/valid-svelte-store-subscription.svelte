<!-- should not generate diagnostics -->
<script lang="ts">
import { count } from "./stores";
import type { Writable } from "svelte/store";
let typed: Writable<number> | undefined;
</script>

{$count}{typed}
