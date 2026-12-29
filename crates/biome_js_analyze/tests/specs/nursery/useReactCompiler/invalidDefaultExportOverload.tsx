// should generate diagnostics

export default function Counter(props: { count: number }): unknown;
export default function Counter(props: { count: number; label: string }): unknown;
export default function Counter(props: { count: number; label?: string }) {
    props.count = 1;
    return <b title={props.label}>{props.count}</b>;
}
