const createIdFilter =
  /** @param {string} id */
  (id) =>
  /** @param {any} s */
  (s) =>
    s.id === id;

test =
  /* @ts-ignore */
  (arg1, arg2, arg3, arg4, arg5) =>
  (arg6, art7, arg8, arg9, arg10, arg11, arg12) =>
    "blah";

const short =
  // comment
  (x) => (y) => z;

const inline = /* comment */ (xxxxxxxxxxxxxxxxxxxxxxxxx) => (yyyyyyyyyyyyyyyyyyyyyyyyyyyy) => z;
