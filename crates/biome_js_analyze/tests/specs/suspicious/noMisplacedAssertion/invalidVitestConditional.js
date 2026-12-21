import { describe, expect } from "vitest";

const isCI = Boolean(process.env.CI);

describe.skipIf(isCI)("suite", () => {
	expect(1).toBe(1);
});

describe.runIf(isCI)("suite", () => {
	expect(1).toBe(1);
});
