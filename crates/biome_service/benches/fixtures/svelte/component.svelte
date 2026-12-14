<script module lang="ts">
	import { writable, type Writable } from "svelte/store";

	export const selection: Writable<string | null> = writable(null);
	const formatter = new Intl.NumberFormat("en-US", { style: "currency", currency: "USD" });
</script>

<script lang="ts">
	import Row from "./Row.svelte";
	import { fade } from "svelte/transition";
	import { tooltip } from "./actions";
	import type { Item } from "./types";

	interface Props {
		items: Item[];
		title?: string;
		onselect?: (item: Item) => void;
	}

	let { items, title = "Inventory", onselect }: Props = $props();
	let query = $state("");
	let expanded = $state(false);
	let unused = 0;
	let filtered = $derived(
		items.filter((item) => item.name.toLowerCase().includes(query.toLowerCase())),
	);
	let total = $derived(filtered.reduce((sum, item) => sum + item.price * item.quantity, 0));

	async function load(id: string): Promise<Item> {
		const response = await fetch(`/api/items/${id}`);
		return response.json();
	}

	function select(item: Item) {
		$selection = item.id;
		onselect?.(item);
	}
</script>

<section class="inventory" class:expanded>
	<header>
		<h2>{title}</h2>
		<input type="search" placeholder="Filter" bind:value={query} />
		<button onclick={() => (expanded = !expanded)} use:tooltip={"Toggle details"}>
			{expanded ? "Collapse" : "Expand"}
		</button>
	</header>

	{#snippet price(amount: number)}
		<span class="price">{formatter.format(amount)}</span>
	{/snippet}

	{#if filtered.length === 0}
		<p>No items match "{query.trim( )}".</p>
	{:else}
		<ul>
			{#each filtered as item, index (item.id)}
				{@const subtotal = item.price * item.quantity}
				<li transition:fade class:selected={$selection === item.id}>
					<Row {item} {index} onclick={() => select(item)} />
					{@render price(subtotal)}
					{#if expanded}
						{#await load(item.id)}
							<span>Loading</span>
						{:then details}
							<p>{details.description}</p>
						{:catch error}
							<p class="error">{error.message}</p>
						{/await}
					{/if}
				</li>
			{:else}
				<li>Empty</li>
			{/each}
		</ul>
	{/if}

	<footer>Total: {@render price(total)}</footer>
</section>

<style>
	.inventory {
		display: grid;
		gap: 0.5rem;
	}

	.selected {
		font-weight: bold;
	}
</style>
