<!-- should not generate diagnostics -->
<script setup>
if (cond) {
	var inBlock = [1, 2, 3];
}
const hasInBlock = (value) => inBlock.includes(value);
const items = [1, 2, 3];
const has = (value) => items.includes(value);
</script>
<template>
	<p>{{ items[0] }} {{ inBlock[0] }}</p>
</template>
