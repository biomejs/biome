a = () => (1, 2, 3 /* trailing */);
a = () => /* leading */ (a, b);
a = () => // own line
  (a, b);
a = () => () => // own line in chain
  (a, b);
foo(() => // own line in argument
  (a, b));
foo(() => (a, b /* trailing in argument */));
const v = () => (aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa, bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb, ccccccccc /* c */);
a = () => (a = b /* trailing */);
let v = (a, b /* trailing */);
x = (a, b /* trailing */);
a = () =>
  // biome-ignore format: test
  (a,b);

f((a) => (
  (b) => (
   (c) => (1, 2, 3) /* c */
  ) /* b */
) /* a */);
function g() {
  return (a = b /* inside */);
  return (a = b) /* outside */;
  return a = b /* unparenthesized */;
}
let w = (a, b // line
);
const w2 = (aaaa, bbbb // line
), w3 = 1;
x = (a, b // line
);
