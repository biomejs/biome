/* should not generate diagnostics */
import { describe, expect, it, test, test as base } from "vitest";

const withTotal = test.extend({ total: 3 });

withTotal("adds up", ({ total }) => {
	expect(total).toBe(3);
});

withTotal.skip("adds up", ({ total }) => {
	expect(total).toBe(3);
});

withTotal.concurrent.only("adds up", ({ total }) => {
	expect(total).toBe(3);
});

withTotal.each([1, 2])("adds up to more than %i", (n, { total }) => {
	expect(total).toBeGreaterThan(n);
});

withTotal.each`
	n
	${1}
`("adds up to more than $n", ({ n }) => {
	expect(n).toBe(1);
});

describe("total", () => {
	withTotal("adds up", ({ total }) => {
		expect(total).toBe(3);
	});
});

const withUser = it.extend({ user: "alice" });

withUser("has a user", ({ user }) => {
	expect(user).toBe("alice");
});

const withTotalAndUser = withTotal.extend({ user: "alice" });

withTotalAndUser("has both", ({ total, user }) => {
	expect(total).toBe(3);
	expect(user).toBe("alice");
});

const withPort = test.extend({ port: 3000 }).extend({ host: "localhost" });

withPort("has a port", ({ port }) => {
	expect(port).toBe(3000);
});

const fromRenamedImport = base.extend({ total: 3 });

fromRenamedImport("adds up", ({ total }) => {
	expect(total).toBe(3);
});

const parenthesized = ((test).extend)({ total: 3 });

parenthesized("adds up", ({ total }) => {
	expect(total).toBe(3);
});

export const exported = test.extend({ total: 3 });

exported("adds up", ({ total }) => {
	expect(total).toBe(3);
});
