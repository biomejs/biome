/* should not generate diagnostics */
import { URL as OtherURL } from "other";

const url = new URL(value);
const valid = URL.canParse(value);

function otherPatterns(value, base) {
    try { new URL(value); } catch {}
    try { new URL(value); return true; } catch { return true; }
    try { new URL(value); return true; } catch { return fallback; }
    try { new URL(value); return true; } catch { log(); return false; }
    try { new URL(value); log(); return true; } catch { return false; }
    try { new URL(value); return true; } catch { return false; } finally {}
    try { new URL(value); return true; } catch ({message}) { return false; }
    try { new URL(value); return true; } catch ([error]) { return false; }
    try { new URL(); return true; } catch { return false; }
    try { new URL(value, base, extra); return true; } catch { return false; }
    try { new URL(...args); return true; } catch { return false; }
    try { new globalThis.URL(value); return true; } catch { return false; }
    try { new OtherURL(value); return true; } catch { return false; }
    try { const url = new URL(value); return true; } catch { return false; }
}

function shadowed(URL, value) {
    try { new URL(value); return true; } catch { return false; }
}

let ok;
try { new URL(value); ok = true; } catch { other = false; }
try { new URL(value); ok = true; } catch (ok) { ok = false; }
try { new URL(value); ok += true; } catch { ok = false; }
try { new URL(value); ok = true; } catch { ok = true; }
try { new URL(value); obj.ok = true; } catch { obj.ok = false; }

async function unsafeArguments(value) {
    try { new URL(read()); return true; } catch { return false; }
    try { new URL(value, (read(), base)); return true; } catch { return false; }
    try { new URL(value++); return true; } catch { return false; }
    try { new URL(value + ""); return true; } catch { return false; }
    try { new URL(value[key]); return true; } catch { return false; }
    try { new URL(+value); return true; } catch { return false; }
    try { new URL(+1n); return true; } catch { return false; }
    try { new URL(1n + 1); return true; } catch { return false; }
    try { new URL("url" in 1); return true; } catch { return false; }
    try { new URL(value instanceof 1); return true; } catch { return false; }
    try { new URL(await value); return true; } catch { return false; }
    try { new URL(tag`value`); return true; } catch { return false; }
    try { new URL(`${value}`); return true; } catch { return false; }
    try { new URL([{toString: 1}]); return true; } catch { return false; }
    try { new URL(class {}); return true; } catch { return false; }
    try { new URL(Symbol()); return true; } catch { return false; }
    try { new URL(Symbol?.iterator); return true; } catch { return false; }
    try { new URL(globalThis.Symbol.iterator); return true; } catch { return false; }
    try { new URL(value, [Symbol["iterator"]]); return true; } catch { return false; }
    try { new URL((Symbol.iterator, value)); return true; } catch { return false; }
}

function unsafeBindings(value) {
    const symbol = Symbol("url");
    const alias = (0, symbol);
    const parts = ["https://example.com"];
    const base = {toString: 1};
    const other = Symbol.for("url");
    const token = globalThis.Symbol();
    const cycle = cycle;
    try { new URL((0, alias)); return true; } catch { return false; }
    try { new URL([other]); return true; } catch { return false; }
    try { new URL(token); return true; } catch { return false; }
    try { new URL(parts); return true; } catch { return false; }
    try { new URL(value, base); return true; } catch { return false; }
    try { new URL(cycle); return true; } catch { return false; }
    for (const input of values) {
        try { new URL(input); return true; } catch { return false; }
    }
}
