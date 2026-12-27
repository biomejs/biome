<button on:click={
	() => entries = [{selected: 'a'}]
}>change</button>
<p>{
	foo( 1 )
}</p>
{#if
	ready( 1 )
}x{/if}
