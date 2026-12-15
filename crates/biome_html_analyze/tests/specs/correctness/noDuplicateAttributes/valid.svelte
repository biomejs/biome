<!-- should not generate diagnostics -->
<button on:click={first} on:click={second}>Save</button>
<Child on:message={first} on:message|once={second} />
<div class="a" class:a={active}></div>
