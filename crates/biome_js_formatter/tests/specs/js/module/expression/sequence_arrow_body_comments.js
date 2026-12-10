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
