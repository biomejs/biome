<!-- should generate diagnostics -->
<script setup>
function has(values) {
	const items = [1, 2, 3];
	return values.some((value) => items.includes(value));
}
</script>
<template>
	<p>{{ has([1]) }}</p>
</template>
