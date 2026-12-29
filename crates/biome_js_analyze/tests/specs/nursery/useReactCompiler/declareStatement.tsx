// should generate diagnostics

declare const version: string;

declare function helper(value: number): string;

declare module "virtual:example" {
    export const id: string;
}

declare global {
    interface Window {
        __VERSION__?: string;
    }
}

export function Counter(props: { count: number }) {
    props.count = 1;
    return <b>{props.count}</b>;
}
