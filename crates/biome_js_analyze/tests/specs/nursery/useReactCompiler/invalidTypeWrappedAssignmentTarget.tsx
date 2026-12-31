// should generate diagnostics

export function useAssign(values: number[]) {
    let value: number | undefined;
    value! = 1;
    (value as number) = 2;
    (value satisfies number | undefined) = 3;
    value! += 4;
    value!++;
    --value!;
    [value!] = values;
    ({ length: value! } = values);
    ({ ...(value as unknown as object) } = values);
    for (value! of values) {
    }
    for ((value as unknown as string) in values) {
    }
    return value;
}

export function Counter(props: { count: number }) {
    props.count = 1;
    return <b>{props.count}</b>;
}
