<!-- should generate diagnostics -->
<template>
<div :aria-labell="value"></div>
<div v-bind:aria-lorem="value"></div>
<div v-bind:aria-labeledby="value"></div>
<div :aria-label="foo" aria-labell="bar"></div>
<div :aria-labell></div>
<div v-bind:aria-labeledby></div>
</template>
