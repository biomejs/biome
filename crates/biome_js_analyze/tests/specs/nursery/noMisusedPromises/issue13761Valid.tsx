/* should not generate diagnostics */
// https://github.com/biomejs/biome/issues/13761
// `ReactNode` from `@types/react` 19, whose experimental member is not determined.
interface ReactElement {
	type: unknown;
	props: unknown;
	key: string | null;
}
interface ReactPortal extends ReactElement {
	children: ReactNode;
}
interface EXPERIMENTAL_REACT_NODES {}
type AwaitedReactNode =
	| ReactElement
	| string
	| number
	| bigint
	| Iterable<ReactNode>
	| ReactPortal
	| boolean
	| null
	| undefined
	| EXPERIMENTAL_REACT_NODES[keyof EXPERIMENTAL_REACT_NODES];
type ReactNode =
	| ReactElement
	| string
	| number
	| bigint
	| Iterable<ReactNode>
	| ReactPortal
	| boolean
	| null
	| undefined
	| EXPERIMENTAL_REACT_NODES[keyof EXPERIMENTAL_REACT_NODES]
	| Promise<AwaitedReactNode>;

export function destructured({ hint }: { hint?: ReactNode }) {
	const first = hint ? "hint" : undefined;
	const second = hint ? hint : null;
	return [first, second];
}

export function plain(hint?: ReactNode) {
	const first = hint ? "hint" : undefined;
	const second = hint ? hint : null;
	return [first, second];
}

export function Hint({ hint }: { hint?: ReactNode }) {
	return (
		<div aria-describedby={hint ? "hint" : undefined}>
			{hint ? <p id="hint">{hint}</p> : null}
		</div>
	);
}
