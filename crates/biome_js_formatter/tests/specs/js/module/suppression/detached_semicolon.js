// A suppressed statement prints a `;` on its own line right after its content
// biome-ignore format: test
debugger

;[]

// biome-ignore format: test
for (   a in   b)   foo (   )

;[]

// A suppressed statement prints its `;` right after its content
// biome-ignore format: test
let   a  =  1   ;

// biome-ignore format: test
foo (   )
// comment
;

// biome-ignore format: test
foo (   ) /* comment */ ;

// biome-ignore format: test
(a /* comment */)   ;

// biome-ignore format: test
(a) // comment
;

class A {
  // biome-ignore format: test
  a   =   1  +2   ;
  [b] = 2;
}
