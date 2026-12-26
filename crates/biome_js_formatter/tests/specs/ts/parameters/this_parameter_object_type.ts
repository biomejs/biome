declare function foo(this: { a: boolean, b: string, c: number }): Promise<Array<foo>>;
function bar(this: { a: boolean, b: string, c: number, d: number }): Promise<Array<foo>> {}
