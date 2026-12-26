// Without the parentheses, `make<T>!` and `extends B<T><T>` don't parse.
const a = (make<T>)!;
(make<T>)!.b;
(make<T>)!();
y = (make<T>)!.c<U>;
class D extends (B<T>)<T> {}
(class E extends (B<T>)<T> {});
// `extends B<T>` passes the type arguments to the class.
class C extends (B<T>) {}

// These don't need them.
x = make<T>;
