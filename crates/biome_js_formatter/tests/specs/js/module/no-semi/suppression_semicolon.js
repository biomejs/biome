// biome-ignore format: test
let   a  =  1   ;
[]

// biome-ignore format: test
foo (   )
// comment
;
[]

// biome-ignore format: test
foo (   ) /* comment */ ;
[]

class A {
  // biome-ignore format: test
  a   =   1  +2   ;
  [b] = 2;
}

lbl: for (;;) {
  // biome-ignore format: test
  continue                   lbl

  // comment
  ;(possibleArray || []).sort()
}
