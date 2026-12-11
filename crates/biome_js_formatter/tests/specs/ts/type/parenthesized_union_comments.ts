// Comments before the parentheses that a union needs stay outside of them
let x: keyof /* c */ (A | B);
let y: keyof // c
  (A | B);
let z: keyof /* c1 */ /* c2 */ (A | B);
let w: (A | B)[] /* c */;
