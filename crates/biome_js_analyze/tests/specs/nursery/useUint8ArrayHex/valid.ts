/* should not generate diagnostics */
import { Buffer as Custom } from "custom";
import NotBuffer from "node:buffer";
Custom.fromHex(text);
Custom.from(text, "hex");
NotBuffer.from(text, "hex");
function encode(values: number[], data: Uint16Array, bytes: Uint8Array) {
    Array.from(values, b => b.toString(16).padStart(2, "0")).join("");
    [...data].map(b => b.toString(16).padStart(2, "0")).join("");
    bytes.toString("hex");
    Buffer.from(bytes, "hex");
}
Buffer.from(data as ArrayBuffer, "hex");
type Words = Uint16Array;
function encodeWords(words: Words) {
    Array.from(words, b => b.toString(16).padStart(2, "0")).join("");
}
function encodeProperty(value: { bytes: number[] }) {
    return Array.from(value.bytes, b => b.toString(16).padStart(2, "0")).join("");
}
interface Packet { bytes: Uint8Array }
function stringify(value: Packet) {
    return value.bytes.toString("hex");
}
declare function values(): number[];
Array.from(values(), b => b.toString(16).padStart(2, "0")).join("");
const decoded: Uint8Array = Uint8Array.fromHex("ff");
decoded.toString("hex");
interface Buffer extends Uint8Array {}
const buffer: Buffer = Buffer.alloc(1);
Buffer.from(flag ? buffer : new Uint8Array(1), "hex");
