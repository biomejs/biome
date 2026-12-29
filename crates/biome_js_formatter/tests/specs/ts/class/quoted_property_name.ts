class A {
  "a": string;
  'b' = 1;
  static "c" = 1;
  declare "d": string;
  accessor "e" = 1;
  "f"() {}
  get "g"() { return 1 }
  "h"?: string;
  readonly "i" = 1;
  "j-k": string;
  "1": number;
  "c"!: string;
  "veryLongPropertyNameNumberOne": VeryLongTypeName<WithTypeArguments, AndMore> = initial;
}
abstract class B {
  abstract "a": string;
  abstract accessor "b": string;
}
declare class C {
  "a": string;
}
const x = class { "a" = 1; b = 2; "c-d" = 3 };
const y = { "a": 1, b: 2 };
interface I { "a": string }
