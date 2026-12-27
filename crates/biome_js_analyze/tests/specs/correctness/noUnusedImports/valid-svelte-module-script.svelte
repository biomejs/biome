<!-- should not generate diagnostics -->
<script module>
import { shared } from "./shared.js";
import { counter } from "./stores.js";
</script>

<script>
let local = shared;
</script>

{local}{$counter}
