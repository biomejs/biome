/* should generate diagnostics */
bytes.toBase64().replaceAll("+", "-").replaceAll("/", "_").replace(/=+$/, "");
bytes.toBase64().replace(/\//g, "_").replaceAll(/\+/gu, "-");
bytes.toBase64().replaceAll(/=+$/g, "");
bytes.toBase64().replaceAll(`=`, ``).replaceAll("/", "_").replaceAll(`\u{2b}`, "-");
getBytes(/* keep */).toBase64().replaceAll("=", "").slice(1);
((bytes.toBase64())).replace(/=+$/, "");
bytes.toBase64().replaceAll(/* keep */ "=", "");
function encode() { return(bytes.toBase64()).replaceAll("=", ""); }
(/* keep */ bytes.toBase64()).replaceAll("=", "");
