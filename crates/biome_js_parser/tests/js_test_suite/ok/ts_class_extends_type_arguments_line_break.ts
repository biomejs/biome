class A extends B<T>
{}
class C extends a.b<T, U>
{}
class D extends (B<T>)
{}
class E extends B<T>
  implements I {}
class F extends B<T> {}
