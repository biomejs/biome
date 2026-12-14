<!-- should not generate diagnostics -->
<script>
function select(event) {
    return event.target;
}
</script>

<button onclick={(event) => select(event)}>select</button>
