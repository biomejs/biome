<!-- should not generate diagnostics -->
<script>
let { label } = $props();
let doubled = $derived(label.length * 2);
let tripled = $derived.by(() => label.length * 3);
</script>

{label}{doubled}{tripled}
