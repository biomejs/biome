<!-- should generate diagnostics -->
<template>
<a href="javascript:void(0)">invalid</a>
<a href>invalid</a>
<a @click="count++">invalid</a>
<a>invalid</a>
<!-- static Vue href bindings with invalid values should also be flagged -->
<a :href="'javascript:void(0)'">invalid</a>
<a v-bind:href="'javascript:'">invalid</a>
<a @click="something" v-bind="attrs">invalid</a>
</template>
