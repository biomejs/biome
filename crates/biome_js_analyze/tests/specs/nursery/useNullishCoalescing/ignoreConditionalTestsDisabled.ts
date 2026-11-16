/* should generate diagnostics */

declare const a: string;
declare const b: number;
declare const c: boolean;

// `if` test
if (null || a) {
  console.log(a);
}

// `while` test
while (null || b) {
  break;
}

// `for` test
for (; null || c; ) {
  break;
}

// `do-while` test
do {
  break;
} while (null || 'fallback');

// Ternary test
const result = (null || 42) ? 'yes' : 'no';

// `||=` in a test
declare let assigned: string | null;
if ((assigned ||= 'fallback')) {}

// Through `!` and a sequence
if (!(null || a)) {}
if ((b, null || a)) {}

// A truthiness ternary in a test
declare const maybe: Date | null;
if (maybe ? maybe : new Date(a)) {}

// Through a type wrapper
declare const wrapped: string | null;
if ((wrapped || a) as string) {}
