---
"@biomejs/biome": patch
---

Fixed the formatting of Svelte templates written for a preprocessor, such as `<template lang="pug">` or `<template type="text/pug">`, as part of [#13384](https://github.com/biomejs/biome/issues/13384). Biome reflowed their content as HTML, which broke the indentation that Pug relies on. Biome now keeps the content of a top-level `<template>` whose `lang` or `type` names a language other than HTML as it's written.
