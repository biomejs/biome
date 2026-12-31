/* should generate diagnostics */
const encoded = "Zm9v";
const text = "YmFy";
function getText() { return text; }
atob(encoded);
btoa(input);
window.atob(text);
globalThis.btoa(text);
self.atob(text);
global.btoa(text);

Buffer.from(encoded, "base64");
globalThis.Buffer.from(getText(/* keep */), "Base64Url");
Buffer.from("YWJj", `base\u{36}4`);
Buffer.from(text, "base64").toString();
Buffer.from?.(text, "base64");
Buffer.from(text, /* keep */ "base64");
Buffer.fromBase64(text, options);
Buffer./* keep */fromBase64(...inputs);
function decode() { return(Buffer).from(text, "base64"); }
function shadow(Uint8Array) { return Buffer.fromBase64(text); }

window["atob"](text);
