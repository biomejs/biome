/* should generate diagnostics */
import { URL } from "node:url";

function isValid(input: unknown, base: string) {
    try { new URL(input as string, (unused, base)!); return true; } catch { return false; }
}

let valid: boolean;
try { new URL(path satisfies string); valid = false; } catch { valid = true; }
