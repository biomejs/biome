type A = import("./long/long/long/long/long/long/long/long/long/long/path/to/module");
type B = import("./long/long/long/long/long/long/long/long/long/long/path/to/module",{with:{type:'json'}});
type C = import("foo", {with:{
type:'json'}});
type D = import("foo", {
with:{type:'json'}});
type E = import("foo", {with:{type:'json'},});
type F = import("foo", {with:{}});
type G = import("foo", {with:{ /* c */ }});
type H = import("foo", {with:{ // c
}});

// Comments
type I = import( // 1
  "a"
);
type J = import(
/* 2 */
  "a"
);
type K = import(/* 3 */ "foo", {with:{type:'json'}});
type L = import("foo", {with:{type:'json'}} // 4
);
type M = typeof import("./long/long/long/long/long/long/long/long/long/long/path/to/module", // 5
{with:{type:'json'}});
import N = require( // 6
  "a"
);
import O = require("./a/long/long/long/long/long/long/long/long/long/long/long/long/path/to/module");

// A block that breaks also breaks the enclosing groups
let P: (x: import("./aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", { with: { "resolution-mode": "import" } })) => void;
type Q = Array<import("foo", {
with:{type:'json'}})>;
