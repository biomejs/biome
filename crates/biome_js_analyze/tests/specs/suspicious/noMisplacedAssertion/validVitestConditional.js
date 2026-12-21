/* should not generate diagnostics */
import { describe, expect, it, test } from "vitest";

const isCI = Boolean(process.env.CI);

it.skipIf(isCI)("skipped on CI", () => {
	expect(1).toBe(1);
});

test.runIf(isCI)("only on CI", () => {
	expect(1).toBe(1);
});

test.only.skipIf(isCI)("focused", () => {
	expect(1).toBe(1);
});

it.concurrent.runIf(isCI)("concurrent", async () => {
	expect(1).toBe(1);
});

describe.skipIf(isCI)("suite", () => {
	it.runIf(isCI)("nested", () => {
		expect(1).toBe(1);
	});
});
