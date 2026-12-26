if (Boolean(foo)) {
}

if (!!Boolean(foo)) {
}

if (!Boolean(foo)) {
}

while (!!foo) {}

let x = 1;
do {
	1 + 1;
} while (Boolean(x));

for (; !!foo; ) {}

new Boolean(!!x);

!!!x;

!Boolean(x);

// Test case for issue #7225 - should preserve parentheses
const b0 = false;
const b1 = false;
const boolean = !Boolean(b0 && b1);

// Test case for issue #11289 - should preserve parentheses
const result = Boolean(foo ? bar : baz) ? "X" : "Y";

// Should preserve parentheses when the argument binds less tightly than the parent operator
if (Boolean(a || b) && c) {}
if (c && Boolean(a || b)) {}
if (Boolean(a ?? b) || c) {}
if (Boolean(a ?? b) && c) {}
if (Boolean(a ? b : c) || d) {}
if (Boolean(a = b) || c) {}
if (c || Boolean((x) => x)) {}

// Should not add parentheses when they are not needed
if (Boolean(a && b) || c) {}
if (Boolean(a || b) || c) {}
if (Boolean(a === b) && c) {}
if (Boolean((a || b)) && c) {}
if (Boolean(a) && c) {}

// Should preserve parentheses for every argument that binds less tightly than `!`
if (!Boolean(a in b)) {}
if (!Boolean(a instanceof B)) {}
if (!Boolean((x) => x)) {}

// Should preserve parentheses around an arrow function used as a conditional test
const arrow = Boolean((x) => x) ? 1 : 2;

// Should not add parentheses to a conditional test or a negation when they are not needed
const test = Boolean(a ?? b) ? 1 : 2;
if (!Boolean(typeof a)) {}

// Should not comment out the closing parenthesis
if (
  Boolean(
    a || b // comment
  ) && c
) {}
if (
  c && Boolean(a || b // comment
  )
) {}
if (
  !Boolean(
    a || b // comment
  )
) {}
const commented = Boolean(
  a ? b : c // comment
) ? 1 : 2;
if (Boolean(a || b /* comment */) && c) {}
