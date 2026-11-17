<!-- should generate diagnostics -->
<template>
  <div :class="['my-class', selected && 'hovr:flex']" />
  <div v-bind:class="{ 'flex-cols': active }" />
  <div :class="`unknown ${active ? 'w-1/2' : ''}`" />
</template>
