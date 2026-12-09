let [a = (() => { let a; })()] = [];
let [b = function () { var c; }, b] = [];
const d = () => { let d; let e, e; }, f = 1, f = 2;
let g = 1, g = 2;
import { h, h } from "x";
let [i = (() => { let j; })(), i] = [];
let [k = (k) => k, l = function (l) {}] = [];
const m = 1, { n = (m) => m } = {}, n = 2;
{ using o = null, o = null; }
let { [((p) => p)(1)]: p, q: { [((r) => r)(1)]: r }, r } = {};
