/* should not generate diagnostics */
import { expect, test } from "vitest";

interface Context {
	value: boolean;
}

const withValue = test.extend<Context>({ value: true });

withValue("has a value", ({ value }) => {
	expect(value).toBe(true);
});

const asserted = test.extend({ value: true }) as typeof withValue;

asserted("has a value", ({ value }) => {
	expect(value).toBe(true);
});

const satisfied = test.extend<Context>({ value: true }) satisfies typeof withValue;

satisfied("has a value", ({ value }) => {
	expect(value).toBe(true);
});
