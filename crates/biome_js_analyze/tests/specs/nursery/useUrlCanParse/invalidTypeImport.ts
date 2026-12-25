/* should generate diagnostics */
import type { URL } from "node:url";

function test(input: string) {
    try { new URL(input); return true; } catch { return false; }
}
