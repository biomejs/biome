class A {
  get a(/* comment */) {}
  get b(
    // comment
  ) {}
  get c(/* a very long comment that does not fit on the line with the getter name */) {}
  get d() /* after parens */ {}
}

object = {
  get a(/* comment */) {},
  get b(
    // comment
  ) {},
};
