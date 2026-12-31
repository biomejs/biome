/* should generate diagnostics */
import { URL as NodeURL } from "url";

function isValid(value) {
    try {
        new URL(value);
        return true;
    } catch {
        return false;
    }
}

function isInvalid(path, base) {
    try { new NodeURL(path, base); return false; } catch (error) { return true; }
}

let valid;
try { new URL(value, base); valid = true; } catch { valid = false; }
try { new URL((unused, value)); valid = false; } catch (error) { valid = true; }

function fromAlias(value) {
    const url = `https://${value}`;
    const alias = url;
    try { new URL(alias); return true; } catch { return false; }
}

function localSymbol(value) {
    const Symbol = { iterator: value };
    try { new URL(Symbol.iterator); return true; } catch { return false; }
}

try { new URL(["https://example.com"]); ok = true; } catch { ok = false; }

try { /* validate */ new URL(input); valid = true; } catch { valid = false; }
