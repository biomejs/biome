/* should generate diagnostics */
Buffer.fromHex(text);
Buffer.from(text, "hex").toString("hex");
Uint8Array.from(text.match(/../g), p => parseInt(p, 16));
