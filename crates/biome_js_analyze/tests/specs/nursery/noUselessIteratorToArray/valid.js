// should not generate diagnostics
new Set(iterator);
new Set(iterator.toArray(true));
new Set(iterator?.toArray());
new Set(iterator.toArray?.());
new Set((source?.items).toArray());
new Set(iterator["toArray"]());
new Map(iterator.toArray(), extra);
new other.Set(iterator.toArray());
new Uint8Array(buffer, iterator.toArray());
Array.from(input, iterator.toArray());
Array.from?.(iterator.toArray());
Promise?.all(iterator.toArray());
Promise.all(iterator.toArray(), extra);
Other.all(iterator.toArray());
Object.keys(iterator.toArray());
consume(iterator.toArray());
const object = { ...iterator.toArray() };
function* generator() { yield iterator.toArray(); }
for (const key in iterator.toArray()) {}

iterator.toArray().map(x => x);
iterator.toArray().flatMap(x => x);
iterator.toArray().filter(x => x);
iterator.toArray().slice(1);
iterator.toArray().length;
iterator.toArray()?.every(x => x);
iterator.toArray().every?.(x => x);
iterator.toArray().every(predicate);
iterator.toArray().some(obj.check);
iterator.toArray().some(x => x, thisArg);
iterator.toArray().find((x, i, array) => array.length);
iterator.toArray().forEach((...args) => log(args[2]));
iterator.toArray().reduce((sum, value, i, all) => sum + all.length);
iterator.toArray().reduce((...args) => args[3], 0);
iterator.toArray().find(function () { return arguments[2]; });
iterator.toArray().reduce((acc, x) => acc + x, 0, extra);
iterator.toArray().reduce();

function shadowed(Set, Promise, Array, Float64Array, Object) {
    new Set(iterator.toArray());
    Promise.all(iterator.toArray());
    Array.from(iterator.toArray());
    new Float64Array(iterator.toArray());
    Object.fromEntries(iterator.toArray());
}

class Vec { toArray() { return []; } }
const vec = new Vec();
const list = [1, 2];
const custom = { toArray: () => [] };
new Set(new Vec().toArray());
Array.from(vec.toArray());
new Set(list.toArray());
const copy = [...custom.toArray()];
new Set((source?.items).values().toArray());

const cursor = {
    next() { return { done: true }; },
    toArray() { return [1]; },
};
cursor.toArray().some(x => x);
new Set(cursor.toArray());
call(...cursor.toArray());
