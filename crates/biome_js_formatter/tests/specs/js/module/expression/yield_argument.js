function* f() {
  yield aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa && bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb;
  yield* aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa + bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb;
  yield shouldReturn && result.ok && { status: "ok", createdAt: result.createdAt, updatedAt: result.updatedAt };
  const value = yield aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa && bbbbbbbbbbbbbbbbbbbbbbbbbbbb;
  call(yield aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa && bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb);
  yield (a, b);
  yield (aLongIdentifierName, aLongIdentifierName, aLongIdentifierName, aLongIdentifierName);
  const object = { key: yield (aLongIdentifierName, aLongIdentifierName, aLongIdentifierName) };

  // A line terminator after `yield` would end the expression.
  yield (/*
  */ a);
  yield (// comment
  a);
  yield (
    // first
    // second
    a, b
  );
  yield (
    // first
    /* second */ a
  );
  yield (/* comment */ a);
  yield /* comment */ a;
  yield* /* comment */ a;
  call(yield (// comment
  a));
}
