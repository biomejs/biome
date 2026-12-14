<!-- should not generate diagnostics -->
<template>
<iframe title="This is a unique title"></iframe>
<iframe v-bind:title="titleValue"></iframe>
<iframe :title="titleValue"></iframe>
<Iframe />

<!-- `v-bind` with an object can provide the attribute -->
<iframe v-bind="attrs"></iframe>
<iframe title="" v-bind="attrs"></iframe>
</template>
