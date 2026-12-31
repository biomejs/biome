/* should generate diagnostics */
import { describe, expect, test } from "vitest";
import { z } from "zod";

const wrapper = (name, callback) => callback();

wrapper("isn't created with extend", () => {
	expect(1).toBe(1);
});

const schema = z.extend({ total: 3 });

schema("extends something that isn't a test", () => {
	expect(1).toBe(1);
});

const suite = describe.extend({ total: 3 });

suite("extends describe", () => {
	expect(1).toBe(1);
});

const options = test.use({ total: 3 });

options("isn't created with extend", () => {
	expect(1).toBe(1);
});

const withTotal = test.extend({ total: 3 });

withTotal.unknown("isn't a test call", ({ total }) => {
	expect(total).toBe(3);
});

const first = second.extend({ total: 3 });
const second = first.extend({ total: 3 });

first("extends itself", () => {
	expect(1).toBe(1);
});

function run(parameter) {
	parameter("isn't created with extend", () => {
		expect(1).toBe(1);
	});
}

function shadow(withTotal) {
	withTotal("is a parameter with the name of an extended test", () => {
		expect(1).toBe(1);
	});
}
