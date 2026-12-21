import { expect, it, test } from "vitest";

it.skipIf((expect(1).toBe(1), false))("assertion in the condition", () => {});

test.runIf(true).each([expect(1).toBe(1)])("assertion in the table %s", () => {});
