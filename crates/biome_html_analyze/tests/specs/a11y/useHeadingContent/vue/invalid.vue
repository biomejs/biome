<!-- should generate diagnostics -->
<template>
  <h1></h1>
  <h2>   </h2>
  <h1 aria-hidden="true">invisible content</h1>
  <h1><span aria-hidden="true">hidden</span></h1>
  <h3></h3>
  <h1 v-bind:id="id"></h1>

  <!-- A hidden slot cannot provide accessible content -->
  <h3><slot aria-hidden="true" /></h3>
  <h4><span><slot aria-hidden="true" /></span></h4>
  <h5><span aria-hidden="true"><slot /></span></h5>
</template>
