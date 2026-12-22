---
"@biomejs/biome": patch
---

Added the nursery rule [`useVueExpose`](https://biomejs.dev/linter/rules/use-vue-expose/). It requires Vue components to declare which properties parent components can access through template refs.

```vue
<script>
export default {
  methods: {
    reset() {},
  },
};
</script>
```
