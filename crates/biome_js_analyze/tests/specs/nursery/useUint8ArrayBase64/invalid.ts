/* should generate diagnostics */
import { Buffer as B } from "node:buffer";
import * as buffers from "buffer";
import buffer from "node:buffer";
declare const text: string;
B.from(text, "base64url");
buffers.Buffer.fromBase64(text);
buffer.Buffer.from(text, "base64");
(globalThis as any).atob(text);
(B as typeof Buffer).fromBase64(text);
(B.from(text, "base64") as Buffer).toString();
(fallback ?? B.from(text, "base64")).toString();
(bytes as Uint8Array).toBase64().replaceAll("=", "");

type Encoded = "YQ==" | "Yg==";
declare function getEncoded(): Encoded;
B.from(getEncoded(), "base64");
