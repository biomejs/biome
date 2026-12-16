// An initializer in a `for...in` head that contains `in` is parenthesized as a whole
for (var a = b in c in d);
for (var a = (b in c) in d);
for (var a = 1 || (b in c) in d);
for (var a = () => { b in c; } in d);
for (var a = 1 in b);

// `let` that starts the left side is parenthesized
for ((let).a in b);
for ((let)[a] in b);

// Comments of the initializer stay outside its parentheses
for (var a = /* a */ (1 || b in c) in d);
for (var a = /** @type {boolean} */ (b in c) in d);
for (var a = (b in c) /* a */ in d);
