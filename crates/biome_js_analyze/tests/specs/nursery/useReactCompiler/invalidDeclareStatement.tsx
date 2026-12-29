// should generate diagnostics

declare const version: string;
declare let first: number, second: string;
declare function format(value: number): string;
declare class Store {}
declare abstract class Base {}
declare enum Direction {
    Up,
}
declare const enum Flag {
    On,
}
declare type Id = string;
declare interface Shape {}
declare namespace Config {
    const debug: boolean;
}
declare module "virtual:config" {
    export const value: string;
}
declare global {
    interface Window {
        version: string;
    }
}

export declare const exportedVersion: string;
export declare function exportedFormat(value: number): string;
export declare class ExportedStore {}
export declare enum ExportedDirection {
    Up,
}
export declare type ExportedId = string;
export declare interface ExportedShape {}
export declare namespace ExportedConfig {}

export function Counter(props: { count: number }) {
    props.count = 1;
    return <b title={version}>{format(props.count)}</b>;
}
