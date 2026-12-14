<script lang="ts" generics="T extends Record<string, string>">
  const props: {foo: T} = $props()
  $inspect(props)
</script>
