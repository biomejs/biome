// The parentheses keep the type arguments off the call, `new`, tag, and class.
(a<b>)();
(a<b>)?.();
new (A<B>)();
(a<B>)``;
class C extends (B<T>) {}
(a<T>).b = 1;
(a<T>)[0] = 1;
a<b>();
new A<B>();
a<B>``;
class D extends B<T> {}
class E extends B<T>
{}

// Binary operands that end with an instantiation expression.
x = y + (make<T>);
x = (typeof make<T>) + y;
x = (<any>make<T>) in y;
x = (!make<T>) instanceof Y;
x = y in make<T>;
x = y instanceof Make<T>;
x = make<T> && y;
x = make<T> ?? y;
x = typeof make<T>;
const v = [y + (make<T>), f((typeof make<T>) + y)];
async function* g() {
  x = (<any>await make<T>) < y;
  x = (typeof (yield make<T>)) + y;
  x = <any>(yield) - y;
}

// A class, function, or object can't start the statement.
(class {})<string>;
(function () {})<string>;
({})<string>;
