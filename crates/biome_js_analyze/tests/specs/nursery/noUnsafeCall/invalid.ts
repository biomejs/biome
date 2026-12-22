/* should generate diagnostics */
declare const unsafe: any;
unsafe();
unsafe?.();
new unsafe();
unsafe`text`;
(unsafe)();
declare const cfg: { callback: any };
cfg.callback();
new cfg.callback();
cfg.callback`text`;
const callback = JSON.parse("{}");
callback();
JSON.parse("{}")();
declare const callbacks: any[];
callbacks[0]();
declare const unsafeFunction: Function;
unsafeFunction();
new unsafeFunction();
unsafeFunction`text`;
type Alias = Function;
declare const alias: Alias;
alias();
declare const mixed: any | (() => void);
mixed();
declare const optionalFunction: Function | undefined;
optionalFunction?.();
declare const nullableFunction: Function | null;
nullableFunction?.();
function constrained<T extends Function>(callback: T) {
    callback();
}
function chained<T extends Function, U extends T>(callback: U) {
    callback();
}
type ConstraintAlias = Function;
function aliasedConstraint<T extends ConstraintAlias>(callback: T) {
    callback();
}
interface Unsafe extends Function {}
declare const unsafeSubtype: Unsafe;
unsafeSubtype();
new unsafeSubtype();
unsafeSubtype`text`;
interface Callback extends Function { (): void; }
declare const callbackSubtype: Callback;
new callbackSubtype();
interface InheritedUnsafe extends Unsafe {}
declare const inheritedUnsafe: InheritedUnsafe;
inheritedUnsafe();
class Callable extends Function {}
declare const callable: Callable;
callable();
interface GenericCallback<T> extends Function { (): T; }
declare const genericVoid: GenericCallback<void>;
new genericVoid();
interface InheritedGeneric<T> extends GenericCallback<T> {}
declare const inheritedGenericVoid: InheritedGeneric<void>;
new inheritedGenericVoid();
declare const functionIntersection: Function & { callback: any };
functionIntersection.callback();
functionIntersection();
declare const voidIntersection: Function & (() => void);
new voidIntersection();
declare const anyIntersection: Function & any;
anyIntersection();
class Intermediate extends Callable {}
declare const inheritedClass: Intermediate;
inheritedClass();
declare const subclassIntersection: Callable & { callback: any };
subclassIntersection.callback();
subclassIntersection();
interface ConditionalCallback<T> extends Function { (): T extends string ? void : object; }
declare const conditionalVoid: ConditionalCallback<string>;
new conditionalVoid();
interface DefaultCallback<T = void, U = T> extends Function { (): U; }
declare const defaultVoid: DefaultCallback;
new defaultVoid();
