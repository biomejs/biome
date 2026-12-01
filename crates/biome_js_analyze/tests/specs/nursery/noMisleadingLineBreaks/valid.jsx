/* should not generate diagnostics */
const el = (
	<ul>
		{items
			.filter((x) => x.ok)
			.map((x) => (
				<li key={x.id}>{x.name}</li>
			))}
		{rows
			.filter((x) => {
				return x;
			})
			[method]((y) => y)
			.map((z) => (
				<li>{z}</li>
			))}
	</ul>
);
