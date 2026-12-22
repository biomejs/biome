<!-- should not generate diagnostics -->
<template>
    <svg :viewBox="bounds" />
    <svg v-bind:viewBox="bounds" />
    <svg v-bind="attrs" />
    <svg :[name]="bounds" />
    <svg viewBox="" v-bind="attrs" />
    <Svg />
</template>
