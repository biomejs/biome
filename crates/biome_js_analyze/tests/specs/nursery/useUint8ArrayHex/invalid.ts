/* should generate diagnostics */
import { Buffer as B } from "buffer";
function hex(bytes: Uint8Array, buf: B) {
    B.from(bytes).toString("hex");
    Array.from(buf, (b: number) => b.toString(16).padStart(2, "0")).join("");
}
Array.from(bytes as Uint8Array, b => b.toString(16).padStart(2, "0")).join("");
new Uint8Array(text.match(/../g)!.map(p => parseInt(p, 16)));
(B.from(text, "hex") as B).length;
function shadowed(Uint8Array: unknown) { return B.fromHex(text); }
interface Buffer extends Uint8Array {
    toString(encoding?: string): string;
}
type Bytes = Uint8Array;
function encode(bytes: Bytes, buf: Buffer) {
    B.from(bytes).toString("hex");
    B.from(buf).toString("hex");
    B.from(flag ? buf : bytes).toString("hex");
    buf.toString("hex");
}
type Packet = { bytes: Bytes };
function encodeProperty(value: Packet) {
    return B.from(value.bytes).toString("hex");
}
declare function getBytes(): Uint8Array;
B.from(getBytes()).toString("hex");
function encodeArray() {
    interface Buffer extends Array<number> {}
    const values: Buffer = [1, 2];
    return B.from(values).toString("hex");
}
