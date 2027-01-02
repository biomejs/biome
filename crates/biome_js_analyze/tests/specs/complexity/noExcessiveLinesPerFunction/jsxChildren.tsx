// should generate diagnostics
export function Example() {
	return (
		<div>
			<span />
			<span />
			<span />
			<span />
			<span />
		</div>
	);
}

function atLimit() {
	return <div>
		<span />

		{/* another line */}
		text
	</div>;
}
