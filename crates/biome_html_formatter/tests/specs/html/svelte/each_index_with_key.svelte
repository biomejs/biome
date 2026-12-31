{#each items,i   (i)}
<p>{i}</p>
{/each}

{#each { length: 3 }, i ( i )}
<p>{i}</p>
{/each}
