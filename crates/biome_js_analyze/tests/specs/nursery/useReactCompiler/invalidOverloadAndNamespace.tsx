// should generate diagnostics

function label(value: number): string;
function label(value: string): string;
function label(value: number | string): string {
    return String(value);
}

export function exportedLabel(value: number): string;
export function exportedLabel(value: string): string;
export function exportedLabel(value: number | string): string {
    return String(value);
}

namespace Runtime {
    export const value = 1;
}

export namespace ExportedRuntime {
    export const value = 1;
}

export function Counter(props: { count: number }) {
    props.count = 1;
    return <b title={label(Runtime.value)}>{props.count}</b>;
}
