<!-- should generate diagnostics -->
<template>
    <p v-if="callback instanceof Function" />
    <p v-if='value instanceof String' />
    <button @click="expected === value instanceof Function" />
    <button @click="a + b instanceof Function" />
</template>
