declare function foo(...args: any[], );
declare module "m" {
  function bar(...args: any[],): void;
}
declare class A {
  method(...args: any[],): void;
}
