// A comment before `in` or `of` trails the left side
for (a /* a */ in b);
for (const a // a
of b) {
	c();
}
for (a
// a
// b
in b);
for (a // a
/* b */ of b) {}

// A comment after `in` or `of` leads the right side
for (a in /* a */ b);
for (a of // a
// b
b) {}

// A line comment before the `)` leads the body
for (a of b // a
) {}
for (a in b // a
) c();
for (a of b
// a
) {}
// It trails the right side of an empty body
for (a of b // a
);
for (a of b /* a */) {}
