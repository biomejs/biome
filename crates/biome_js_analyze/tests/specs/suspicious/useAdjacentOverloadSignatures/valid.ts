/* should not generate diagnostics */
declare namespace Foo {
  export function foo_declare(s: string): void;
  export function foo_declare(n: number): void;
  export function foo_declare(sn: string | number): void;
  export function bar_declare(): void;
}

type Foo = {
  foo_type(s: string): void;
  foo_type(n: number): void;
  foo_type(sn: string | number): void;
  bar_type(): void;
};

interface Foo {
  foo_interface(s: string): void;
  foo_interface(n: number): void;
  foo_interface(sn: string | number): void;
  bar_interface(): void;
}

class A {
  fooA(s: string): void;
  fooA(n: number): void;
  fooA(sn: string | number): void {}
  barA(): void {}
}

class B {
  fooB(s: string): void;
  fooB(n: number): void;
  fooB(sn: string | number): void {};
  barB(): void {};
}

class C {
  fooC(s: string): void;
  fooC(s: string): void;
  fooC(s: string): void;
  fooC(sn: string | number): void {};
  barC(): void {};
  barC(): void {};
  barC(): void {};
}

export function bar(): void;
export function foo(s: string): void;
export function foo(n: number): void;
export function foo(sn: string | number): void;

function f() {
  interface Inner {
    innterInterfaceA(x: boolean): boolean
    intterInterfaceA(x: number): number
    innterInterfaceB()
  }
}

function f (): {
  functionB(),
  functionA(x: boolean): boolean,
  functionA(x: number): number,
} {
}

// Issue https://github.com/biomejs/biome/issues/3309#issuecomment-2208870371
class C {
  #f(): void {}
  g(): void {}
  f(): void {}
}

// Issue https://github.com/biomejs/biome/issues/8345
// Static and instance methods with the same name should be treated as separate groups
class D {
  static kek(): number { return 0 }
  another(): string { return '' }
  kek(): number { return 1 }
}

class E {
  kek(): number { return 0 }
  another(): string { return '' }
  static kek(): number { return 1 }
}

// Static method overloads should still work
class F {
  static foo(s: string): void;
  static foo(n: number): void;
  static foo(sn: string | number): void {}
  bar(): void {}
}

// Instance method overloads with static methods in between should be separate
class G {
  foo(s: string): void;
  foo(n: number): void;
  foo(sn: string | number): void {}
  static foo(): void {}
}

declare function declared(s: string): void;
declare function declared(n: number): void;
declare function otherDeclared(): void;

export declare function exportDeclared(s: string): void;
export declare function exportDeclared(n: number): void;
export declare function otherExportDeclared(): void;

export function implemented(s: string): void;
export function implemented(n: number): void;
export function implemented(sn: string | number): void {}

// Functions with the same name in different blocks are unrelated.
export declare namespace ExportedNamespace {
  export function declared(s: string): void;
  export function declared(n: number): void;
  export function otherDeclared(): void;
}

declare module "messages" {
  export function otherDeclared(): void;
  export function declared(s: string): void;
  export function declared(n: number): void;
}

declare global {
  function exportDeclared(s: string): void;
  function exportDeclared(n: number): void;
  function declared(s: string): void;
}

namespace WithImplementations {
  export function implemented(s: string): void;
  export function implemented(sn: string | number): void {}
  export function declared(): void {}
}
