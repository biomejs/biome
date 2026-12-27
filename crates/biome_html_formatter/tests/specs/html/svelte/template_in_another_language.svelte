<script>
import { name } from "./name";
</script>
<template lang="pug">
    h1 My Title

    div
        p {name}
</template>
<template type="text/pug">
    div
        p    {name}
</template>
<div><template lang="en"><p>{name}</p></template></div>
<template lang="html"><p>{name}</p></template>
<template lang="">
    <p>{name}</p>
</template>
<template type="text/html">
    <p>{name}</p>
</template>
<template><p>{name}</p></template>
