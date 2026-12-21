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
