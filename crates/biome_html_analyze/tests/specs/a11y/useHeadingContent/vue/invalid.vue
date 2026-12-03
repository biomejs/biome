<!-- should generate diagnostics -->
<template>
  <h1></h1>
  <h2>   </h2>
  <h1 aria-hidden="true">invisible content</h1>
  <h1><span aria-hidden="true">hidden</span></h1>
  <h3></h3>
  <h1 v-bind:id="id"></h1>

  <!-- A hidden slot is still hidden -->
  <h1><slot aria-hidden="true" /></h1>
  <h2><slot aria-hidden="true"></slot></h2>
</template>
