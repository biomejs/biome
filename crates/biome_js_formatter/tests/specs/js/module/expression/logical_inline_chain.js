value = abilities ?? ["foo", "bar", "bar"] ?? ["foo", "bar", "bar", "veryVeryVeryVeryVeryVeryVeryLongKey"];
const object = abilities ?? { a: 1, b: 2 } ?? { a: 1, b: 2, c: 3, veryVeryVeryVeryVeryVeryVeryLongKey: true };
const mixed = abilities ?? fallback ?? { a: 1, b: 2, c: 3, veryVeryVeryVeryVeryVeryVeryVeryLongKey: true };
call(abilities ?? ["foo", "bar"] ?? ["foo", "bar", "bar", "veryVeryVeryVeryVeryVeryVeryVeryLongKey"]);
