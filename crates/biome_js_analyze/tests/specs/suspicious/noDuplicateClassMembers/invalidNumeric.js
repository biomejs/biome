/* should generate diagnostics */
class A { 1() {} "1"() {} }
class A { 1() {} 0x1() {} }
class A { 10() {} 1e1() {} }
class A { 1.0() {} 1() {} }
class A { 1_000() {} 1000() {} }
class A { 0b1() {} 0o1() {} }
class A { 1n() {} 1() {} }
class A { 0x1n() {} "1"() {} }
class A { static 0x1() {} static 1() {} }
class A { get 0x1() {} get 1() {} }
class A { 0x1; 1; }
