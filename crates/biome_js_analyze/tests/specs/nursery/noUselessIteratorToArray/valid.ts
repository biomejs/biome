// should not generate diagnostics
new Set((source?.items as IteratorObject<string>).toArray());
iterator.toArray().find(((x, i, array) => array.length) as Predicate);
iterator.toArray().reduce(((acc, x, i, array) => array.length) satisfies Reducer);
