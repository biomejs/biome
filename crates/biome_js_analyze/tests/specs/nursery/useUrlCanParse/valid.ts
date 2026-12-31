/* should not generate diagnostics */
import type { URL as NodeURL } from "url";
declare const input: string;
declare const Symbol: SymbolConstructor;

function test(value: string) {
    const symbol = Symbol.iterator as unknown as string;
    try { new URL(symbol!); return true; } catch { return false; }
    try { new URL((Symbol as any).iterator); return true; } catch { return false; }
    try { new URL(input); return true; } catch { return false; }
    try { new NodeURL(value); return true; } catch { return false; }
}
