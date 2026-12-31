<!-- should not generate diagnostics -->
<script setup>
import { String, window } from "./custom";
</script>
<template>
    <p v-if="value instanceof String" />
    <p v-if="value instanceof window.Number" />
</template>
