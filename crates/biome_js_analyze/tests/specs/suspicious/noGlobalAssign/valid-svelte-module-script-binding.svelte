<!-- should not generate diagnostics -->
<script module>
	let status = $state('idle');
</script>

<script>
	status = 'ready';
</script>

<button onclick={() => (status = 'done')}>{status}</button>
