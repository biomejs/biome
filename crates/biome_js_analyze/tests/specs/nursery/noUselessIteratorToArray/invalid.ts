// should generate diagnostics
new Set((it as /* keep */ IteratorObject<string>).toArray());
Object.fromEntries(entries!.toArray());
iterator.toArray().find(((value, index) => value === index) as Predicate);
iterator.toArray().reduce(((acc, x) => acc + x) satisfies Reducer);
