class A1 // c1
// c2
extends B {}

class A2 /* c1 */ // c2
extends B implements C {}

class A3<T> // c1
/* c2 */
extends B<T> { x = 1 }

class A4 extends B // c1
// c2
implements C, D {}

class A5 extends B implements // c1
// c2
C, D {}

class A6 extends B implements /* c1 */ /* c2 */ C {}

class A7 implements // c1
C {}

class A8<T> // c1
{ x = 1 }

foo(class A9 // c
extends B {});

foo(class extends // c
B {});

export default class extends // c
B {}

class A10 extends S implements /* foo */ Foo, /* bar */ Bar, /* baz */ Baz__________________________________ {}

class G4<
  T, // g4
> extends U implements IPoly<T> {
  method() {}
}

class // c
A11 {}

class /* c */ A12 extends B {}

interface /* c */ I13 extends J {}

class /* c */
A14 extends J {}

class A16 implements
  // c16
  I {}

class A17<T> implements
  // c17
  I {}

interface I18 extends
  // c18
  B {}

class A19 implements // a19
  // b19
  I {}

class A20 implements
  // c20
  I, J {}

class A21 extends B implements
  // c21
  I {}

x = class implements
  // c22
  I {};
