/* should not generate diagnostics */
bytes.toHex();
Uint8Array.fromHex(text);
Buffer.fromBase64(text);
Buffer.from(text, "utf8");
Buffer.from(text, "hex", extra);
Buffer.from([255], "hex");
Buffer.from(1 + 2, "hex");
Buffer.from(new Uint8Array(), "hex");
Buffer.from?.(text, "hex");
Buffer["fromHex"](text);
Buffer?.fromHex(text);
Buffer.from(text, tag`hex`);
buffer.toString("hex", 0, 4);
buffer.toString(encoding);
buffer?.toString("hex");
buffer["toString"]("hex");
new Uint8Array().toString("hex");
globalThis.ArrayBuffer.toString("hex");
({}).toString("hex");

const values = [255];
const alias = values;
[...alias].map(b => b.toString(16).padStart(2, "0")).join("");
Array.from(Uint16Array.of(255), b => ("0" + b.toString(16)).slice(-2)).join("");
[...new Uint8ClampedArray()].map(b => b.toString(16).padStart(2, "0")).join("");
bytes.map(b => b.toString(16).padStart(2, "0")).join("");
Array.from(bytes, b => b.toString(16).padStart(2, "0")).join("-");
Array.from(bytes, b => b.toString(10).padStart(2, "0")).join("");
Array.from(bytes, b => b.toString(16).padStart(3, "0")).join("");
Array.from(bytes, b => b.toString(16).padStart(2, tag`0`)).join("");
Array.from(bytes, b => ("000" + b.toString(16)).slice(-2)).join("");
Array.from(bytes, b => `0${b.toString(16)}1`.slice(-2)).join("");
Array.from(bytes, b => ("0" + other.toString(16)).slice(-2)).join("");
Array.from(bytes, b => ("0" + b.toString(16)).slice(2)).join("");
Array.from(bytes, async b => b.toString(16).padStart(2, "0")).join("");
Array.from(bytes, function* (b) { return b.toString(16).padStart(2, "0"); }).join("");
Array.from(bytes, (b, i) => b.toString(16).padStart(2, "0")).join("");
Array.from(bytes, (b = 1) => b.toString(16).padStart(2, "0")).join("");
Array.from(bytes, b => { log(b); return b.toString(16).padStart(2, "0"); }).join("");
Array.from(obj?.bytes, b => b.toString(16).padStart(2, "0")).join("");
Array.prototype?.map.call(bytes, b => b.toString(16).padStart(2, "0")).join("");
[1].map.call(bytes, b => b.toString(16).padStart(2, "0")).join("");

new Uint8Array(text.match(/../).map(p => parseInt(p, 16)));
new Uint8Array(text.match(/../gy).map(p => parseInt(p, 16)));
new Uint8Array(text.match(/.{3}/g).map(p => parseInt(p, 16)));
new Uint8Array(text.match(/../g)?.map(p => parseInt(p, 16)));
new Uint8Array((text.match(/../g) || fallback).map(p => parseInt(p, 16)));
Uint8Array.from(text.match(/../g), p => parseInt(p, 10));
Uint8Array.from(text.match(/../g), p => Number.parseInt(other, 16));
Uint8Array.from(text.match(/../g), p => parseInt(p, 16), context);
class Custom extends Base { hex() { return super.toString("hex"); } }
function local(Buffer, Array, Number, parseInt) {
    Buffer.fromHex(text);
    Buffer.from(text, "hex");
    Array.from(bytes, b => b.toString(16).padStart(2, "0")).join("");
    Uint8Array.from(text.match(/../g), p => parseInt(p, 16));
    Uint8Array.from(text.match(/../g), p => Number.parseInt(p, 16));
}
function localArray(Uint8Array) {
    new Uint8Array(text.match(/../g).map(p => parseInt(p, 16)));
}
Array.from(globalThis.Uint16Array.of(256), b => b.toString(16).padStart(2, "0")).join("");
Array.from(window.Array.from(values), b => b.toString(16).padStart(2, "0")).join("");
Array.from(flag ? [1] : [2], b => b.toString(16).padStart(2, "0")).join("");
Array.from(flag ? "ab" : [255], b => b.toString(16).padStart(2, "0")).join("");
Array.from(a ? [1] : b ? [2] : c ? [3] : d ? [4] : e ? [5] : f ? [6] : g ? [7] : h ? [8] : [9], byte => byte.toString(16).padStart(2, "0")).join("");
Array.from(Uint8Array, b => b.toString(16).padStart(2, "0")).join("");
Array.from(globalThis.Uint8Array, b => b.toString(16).padStart(2, "0")).join("");
import { Buffer as Bytes } from "node:buffer";
Buffer.toString("hex");
Bytes.toString("hex");
Array.from(Buffer, b => b.toString(16).padStart(2, "0")).join("");
Buffer.from(Buffer, "hex");
