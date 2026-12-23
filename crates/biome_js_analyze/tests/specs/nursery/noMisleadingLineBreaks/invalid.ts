/* should generate diagnostics */
const x = aaaa<
  test
>/*
test
*/`foo`

const a = foo<T>
(x || y).doSomething();

const b = foo
<T>(x).doSomething();

const c = foo
<T>`hello`;

const d = foo!
[a, b].forEach(callback);

const e = foo as any
;foo!
(x || y).doSomething();
