<!-- should not generate diagnostics -->
<template>
    <svg :viewBox="bounds" />
    <svg v-bind:viewBox="bounds" />
    <Svg />
</template>
