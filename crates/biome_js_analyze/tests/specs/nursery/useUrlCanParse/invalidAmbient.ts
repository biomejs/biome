/* should generate diagnostics */
declare const URL: URLConstructor;

function test(input: string) {
    try { new URL(input); return true; } catch { return false; }
}
