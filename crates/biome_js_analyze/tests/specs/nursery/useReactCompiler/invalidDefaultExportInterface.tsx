// should generate diagnostics

export default interface Props {
    count: number;
}

export function Counter(props: Props) {
    props.count = 1;
    return <b>{props.count}</b>;
}
