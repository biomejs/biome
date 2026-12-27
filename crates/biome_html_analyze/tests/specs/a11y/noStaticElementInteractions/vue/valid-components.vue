<!-- should not generate diagnostics -->
<template>
<component is="button" @click="() => {}">Click</component>
<component :is="tag" @click="() => {}">Click</component>
<component :is="tag" @keydown="() => {}"></component>
<router-link to="/" @click="() => {}">Home</router-link>
<RouterLink to="/" @click="() => {}">Home</RouterLink>
<div is="vue:my-button" @click="() => {}"></div>
</template>
