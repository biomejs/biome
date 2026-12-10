function f() {
  return /* c1 */ (
    a, b
  );
  return /* c1 */ /* c2 */ (a, b);
  return /* c1 */ (aaaaaaaaaaaaaaaaaaaaaaaaaaaaaa, bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb, cccccccccccccccccc);
  return (a, b) /* c1 */;
  return (a, b /* c1 */);
  return ( // c1
    // c2
    a = b
  );
  return (
    // c1
    /* c2 */
    a = b
  );
  throw (
    // c1
    a = b
  );
}
function* g() {
  yield /* c1 */ (a, b);
  yield (
    // c1
    a = b
  );
}
