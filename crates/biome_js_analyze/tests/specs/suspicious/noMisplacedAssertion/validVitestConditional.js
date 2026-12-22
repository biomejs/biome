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

it.skipIf(isCI)("with a timeout", function () {
	expect(1).toBe(1);
}, 1000);

const options = { retry: 2 };

it.runIf(isCI)("with options", { timeout: 1000 }, () => {
	expect(1).toBe(1);
});

it.runIf(isCI)("with options in a variable", options, async () => {
	expect(1).toBe(1);
});

it.skipIf(isCI)("with a wrapped callback", withServer(() => {
	expect(1).toBe(1);
}), 1000);

it.skipIf(isCI)("with options in a variable and a wrapped callback", options, withServer(() => {
	expect(1).toBe(1);
}));

test.runIf(isCI)("with options in a variable and a wrapped callback", options, withServer(function () {
	expect(1).toBe(1);
}));
