/* should not generate diagnostics */
import Buffer from "node:buffer";
import { Buffer as Other } from "custom";
import { Buffer as B } from "buffer";
declare const text: string;
Buffer.from(text, "base64");
Other.fromBase64(text);
B.toString("base64");
B.from(value as Uint8Array, "base64");
B.from(value as Buffer, "base64");
(value satisfies string).toString("base64");
function skip(bytes: Uint8Array, value: Buffer | Uint8Array) {
    B.from(bytes, "base64");
    bytes.toString("base64");
    value.toString("base64");
}
type View = Uint8Array;
declare const view: View;
view.toString("base64");
function mixed<T extends Buffer | Uint8Array>(value: T) {
    value.toString("base64");
}
B.from(value as B, "base64");
declare const input: B;
B.from(input, "base64");
class Codec {
    toString(encoding: string) { return encoding; }
}
function show(value: Codec) { return value.toString("base64"); }

function unresolved(input: unknown, other: any, mixed: string | Uint8Array) {
    B.from(input, "base64");
    B.from(other, "base64");
    B.from(mixed, "base64");
    other.toString("base64");
}
declare const unrelated: { toBase64(key: number): string; toString(format: string): string };
unrelated.toString("base64");
