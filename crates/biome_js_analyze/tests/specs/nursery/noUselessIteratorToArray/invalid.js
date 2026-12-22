// should generate diagnostics
new Set(items.values().toArray());
new Map((entries.toArray()));
new WeakSet(iterator.toArray());
new WeakMap(iterator.toArray());
new Uint8Array(iterator.toArray(), offset);
new Float64Array(iterator.toArray());
Array.from(iterator.toArray(), convert);
Uint8Array.from(iterator.toArray());
Object.fromEntries(entries.toArray(), extra);
Promise.all(iterator.toArray());
Promise.allSettled(iterator.toArray());
Promise.race(iterator.toArray());
Promise.any(iterator.toArray());

for (const value of (iterator.toArray())) { break; }
async function* stream() {
    for await (const value of source.iter().toArray()) {}
    yield* iterator.toArray();
}

const copy = [first, ...iterator.toArray(), last];
call(...(iterator.toArray()));
new Example(...iterator.toArray());
iterator.take(10).toArray().every(x => x > 0);
iterator.toArray().find((value, index) => value === index);
iterator.toArray().forEach(function (value) { log(value); });
iterator.toArray().some(() => true);
iterator.toArray().reduce((sum, value, index) => sum + value + index, 0);
iterator.toArray().forEach();

const values = [1, 2].values();
Array.from(values.toArray());
new Set((source?.items ?? fallback).toArray());
Array.from(values.map(/* keep */ x => x).toArray());
new Set(iterator /* keep */ .toArray());
Promise.all(iterator.toArray(/* keep */));
for (const x of(iterator.toArray)()) {}
