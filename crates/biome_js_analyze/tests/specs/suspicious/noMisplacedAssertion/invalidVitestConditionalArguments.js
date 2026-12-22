import { expect, it, test } from "vitest";

it.skipIf((expect(1).toBe(1), false))("assertion in the condition", () => {});

test.runIf(true).each([expect(1).toBe(1)])("assertion in the table %s", () => {});

test.skipIf(true).each`
	value
	${expect(1).toBe(1)}
`("assertion in the tagged table $value", () => {});

it.skipIf(false)((expect(1).toBe(1), "assertion in the name"), () => {});

test.runIf(true).for([1])((expect(1).toBe(1), "assertion in the name %i"), () => {});

it.runIf(true)("assertion in the options", { timeout: expect(1).toBe(1) }, () => {});

it.skipIf(false)("assertion in the timeout", () => {}, expect(1).toBe(1));

it.skipIf(false)("assertion instead of the callback", expect(1).toBe(1));

test.runIf(true)("assertion before the callback", (expect(1).toBe(1), () => {}));

it.skipIf(false).each([1])("assertion passed to the wrapper %i", withServer(expect(1).toBe(1), () => {}));

test.runIf(true).for([1])("assertion before the callback %i", options, (expect(1).toBe(1), () => {}));
