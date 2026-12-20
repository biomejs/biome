/* should not generate diagnostics */
declare const typed: (name: string) => void;
typed("hello");
declare const optional: ((value: string) => string) | undefined;
optional?.("hello");
declare const ctor: new () => object;
new ctor();
function tag(parts: TemplateStringsArray) { return parts[0]; }
tag`hello`;
(() => 1)();
new Map();
new Function("return 1");
declare const unknown: unknown;
if (typeof unknown === "string") { unknown.toUpperCase(); }
function local() {
    interface Function { (): number; }
    const f: Function = () => 1;
    return f();
}
function typedGeneric<T extends () => number>(callback: T) {
    callback();
}
function unconstrained<T>(callback: T) {
    callback();
}
declare const mixedFunction: Function | string;
mixedFunction();
type TypedAlias = () => number;
function aliasedTypedConstraint<T extends TypedAlias>(callback: T) {
    callback();
}
