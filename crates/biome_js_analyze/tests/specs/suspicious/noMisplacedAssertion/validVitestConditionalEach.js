/* should not generate diagnostics */
import { expect, it, test } from "vitest";

const isCI = Boolean(process.env.CI);

it.skipIf(isCI).each([1, 2])("each %i", (n) => {
	expect(n).toBe(n);
});

test.runIf(isCI).each([1, 2])("each %i", (n) => {
	expect(n).toBe(n);
});

test.skipIf(isCI).for([1, 2])("for %i", (n) => {
	expect(n).toBe(n);
});

it.skipIf(isCI).each`
	a    | b
	${1} | ${1}
`("each $a", ({ a, b }) => {
	expect(a).toBe(b);
});

test.runIf(isCI).for`
	a
	${1}
`("for $a", ({ a }) => {
	expect(a).toBe(1);
});

const options = { retry: 2 };

it.skipIf(isCI).each([1, 2])("each %i with options", options, withServer((n) => {
	expect(n).toBe(n);
}));

test.runIf(isCI).for([1, 2])("for %i with options", options, withServer((n) => {
	expect(n).toBe(n);
}));
