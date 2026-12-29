foo();
// biome-ignore format: test
(  a  ,  b  ).forEach(  c  );

foo();
// biome-ignore format: test
[  1,  2  ].forEach(  c  );

foo();
// biome-ignore format: test
`template`.length;

foo();
// biome-ignore format: test
+  a;

foo();
// biome-ignore format: test
let   a  =  1;

foo();
// biome-ignore format: test
let   b  =  1   ;

if (a) // biome-ignore format: test
  foo  (); else b;

foo();
(
  // biome-ignore format: test
  (a)  +  b
);

foo();
(/* biome-ignore format: test */ (a)  .  b);

foo();
(/* biome-ignore format: test */ a  +  b) || c;
