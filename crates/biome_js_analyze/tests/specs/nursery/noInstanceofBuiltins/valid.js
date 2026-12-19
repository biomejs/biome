/* should not generate diagnostics */
value instanceof Array;
value instanceof globalThis.Array;
value instanceof Error;
value instanceof Date;
value instanceof Map;
value instanceof Object;
value instanceof Int8Array;
value instanceof CustomClass;
value instanceof lib.String;
value instanceof globalThis["Number"];
value instanceof globalThis.window.String;
value instanceof globalThis?.Function;
value instanceof getConstructor();
typeof value === "string";
function test(String, globalThis, window, global, self) {
    return value instanceof String || value instanceof globalThis.Function ||
        value instanceof window.Boolean || value instanceof global.Number ||
        value instanceof self.Symbol;
}
