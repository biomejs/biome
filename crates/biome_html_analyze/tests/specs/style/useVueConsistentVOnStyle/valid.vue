<!-- should not generate diagnostics -->
<template>
  <div @click="onClick" />
  <div v-on="handlers" />
  <div @="handlers" />
</template>
