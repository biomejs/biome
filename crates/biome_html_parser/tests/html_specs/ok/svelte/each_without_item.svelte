{#each [10, 20]}
	<div>hi</div>
{/each}

{#each checked === foo && [1]}
	<p>checked</p>
{:else}
	<p>empty</p>
{/each}

{#each Array(count)}
	{#each rows}{/each}
{/each}
