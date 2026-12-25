/* should generate diagnostics */
import { Buffer as Bytes } from "node:buffer";
import * as buffer from "buffer";

const bytes = new Uint8Array([0, 15, 255]);
[...bytes].map(b => b.toString(16).padStart(2, "0")).join("");
Array.from(bytes).map(function (b) { return ("0" + b.toString(16)).slice(-2); }).join("");
Array.from(input, b => `00${b.toString(16)}`.slice(-2)).join("");
Array.prototype.map.call(bytes, b => ("00" + b.toString(16)).slice(-2)).join("");
[].map.call(bytes, b => `0${b.toString(16)}`.slice(-2)).join("");
function encode() { return[...bytes].map(b => b.toString(0x10).padStart(2, `\u{30}`)).join(``); }

Bytes.from(bytes).toString("HEX");
Buffer.from(text, "utf8").toString("hex");
Buffer.from(data, offset, length).toString("hex");
unknown.toString(`hex`);
buffer.Buffer.alloc(4).toString("hex");
globalThis.Buffer.fromHex(...args);
Buffer.fromHex(/* keep */ text, options);
Bytes.from(text, "hEx");
Buffer.from((log(), text), "hex");
Buffer.from(text, "hex").readUInt16BE();
Buffer.from(text, /* keep */ "hex");
Buffer.from(new Uint8Array([/* keep */ 255])).toString("hex");

new Uint8Array(text.match(/.{2}/g).map(pair => Number.parseInt(pair, 16)));
Uint8Array.from(text.match(/../g), pair => parseInt(pair, 16));
Uint8Array.from((text.match(/.{1,2}/gsu) ?? []).map(pair => parseInt(pair, 16)));
Uint8Array.from(text.match(/[0-9a-f]{2}/gi) || [], function (pair) { return parseInt(pair, 16); });
new Uint8Array(text.match(/[\da-f]{2}/gv).map(pair => parseInt(pair, 16)));

foo()
Array.from((ok ? bytes : more), b => b.toString(16).padStart(2, "0")).join("");
Array.from({bytes}.bytes, b => b.toString(16).padStart(2, "0")).join("");
Array.from(function() { return bytes; }(), b => b.toString(16).padStart(2, "0")).join("");
const encodeObject = () => Array.from({bytes}.bytes, b => b.toString(16).padStart(2, "0")).join("");
Buffer.from(text, "hex")[0]++;
Buffer.from(globalThis.Uint8Array.of(255)).toString("hex");
Buffer.from(flag ? bytes : new Uint8Array()).toString("hex");
Array.from(flag ? bytes : [255], b => b.toString(16).padStart(2, "0")).join("");
Buffer.from(flag ? input : bytes).toString("hex");
