enum E // c
{ A }

enum E2 // c
{}

enum E3
// own
{ A, B }

enum E4 // c1
// c2
{ A }

namespace N // c
{ ;a; }

namespace N2 // c
{ }

namespace N3.N4 // c
{ a; }

namespace N5 // c1
/* c2 */
{ a; }

declare module "M" // c
{ ;a; }

declare global // c
{ a; }

module M2 /* c */ { a; }

namespace N6 // c
{ ; }

const enum E5 // c
{ A }

declare enum E6 // c
{ A }

export namespace N7 // c
{ a }
enum E1 // c1
/* c2 */ { A }

enum E2 /* c1 */ // c2
{ A }

enum E3 // c1
/* c2 */ {}

namespace N1 // c1
/* c2 */ { a }

namespace N2 /* c1 */ // c2
{ a }

namespace N3 // c1
/* c2 */ {}

export enum E4 // c
{ A }

export declare namespace N4 // c
{ const a: 1 }

declare module "m" // c1
// c2
{}

enum E5 { // c1
  // c2
  A
}
enum E { // c
}
enum F {
  // c
}
enum G { /* c */ }
namespace X { /* c */ }
namespace Y { // c
}
