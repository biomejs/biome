---
"@biomejs/biome": patch
---

When Full Support is enabled, fixed the formatting of Svelte templates written for a preprocessor, such as `<template lang="pug">` or `<template type="text/pug">`. Biome reflowed their content as HTML, which broke the indentation that Pug relies on. Biome now keeps the content of a top-level `<template>` whose `lang` or `type` names a language other than HTML as it's written.
