<!-- should generate diagnostics -->
<script>
function has(values) {
	const items = [1, 2, 3];
	return values.some((value) => items.includes(value));
}
</script>
<p>{has([1])}</p>
