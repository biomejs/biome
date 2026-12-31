/* should generate diagnostics */
export declare namespace ExportedNamespace {
  export function greet(name: string): void;
  export function leave(name: string): void;
  export function greet(id: number): void;
}

declare module "messages" {
  export function greet(name: string): void;
  export function leave(name: string): void;
  export function greet(id: number): void;
}

declare global {
  function greet(name: string): void;
  function leave(name: string): void;
  function greet(id: number): void;
}

namespace WithImplementations {
  export function greet(name: string): void;
  export function leave(name: string): void {}
  export function greet(id: number): void;
  export function greet(nameOrId: string | number): void {}
}

declare namespace Outer {
  namespace Inner {
    function greet(name: string): void;
    function leave(name: string): void;
    function greet(id: number): void;
  }
}
