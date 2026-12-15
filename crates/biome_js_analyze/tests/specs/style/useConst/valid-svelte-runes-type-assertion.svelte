<!-- should not generate diagnostics -->
<script lang="ts">
interface Props {
	label: string;
}

let props = $props() as Props;
let doubled = $derived(props.label.length * 2) as number;
let tripled = $derived.by(() => props.label.length * 3) satisfies number;
</script>

{props.label}{doubled}{tripled}
