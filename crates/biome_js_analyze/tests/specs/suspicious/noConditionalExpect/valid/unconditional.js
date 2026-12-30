/* should not generate diagnostics */

test("unconditional expect", async ({ page }) => {
    await expect(page).toHaveTitle("Title");
});

test("multiple unconditional expects", async ({ page }) => {
    await expect(page).toHaveTitle("Title");
    await expect(page.locator("h1")).toBeVisible();
});

test("conditional skip is fine", async ({ page }) => {
    test.skip(someCondition, "Reason");
    await expect(page).toHaveTitle("Title");
});

// For loop with expect is fine (not conditional)
test("loop with expect", async ({ page }) => {
    for (const item of items) {
        await expect(page.locator(item)).toBeVisible();
    }
});

test("unconditional with .not modifier", async ({ page }) => {
    await expect(page).not.toHaveTitle("Title");
});

test("unconditional .not with locator", async ({ page }) => {
    await expect(page.locator("h1")).not.toBeVisible();
});

// .resolves modifier
test("unconditional with .resolves", async ({ page }) => {
    await expect(fetchData()).resolves.toBeTruthy();
});

// .rejects modifier
test("unconditional with .rejects", async ({ page }) => {
    await expect(badRequest()).rejects.toThrow();
});

// .poll() modifier
test("unconditional with expect.poll", async ({ page }) => {
    await expect.poll(() => getValue()).toBe(true);
});

// .soft() modifier
test("unconditional with expect.soft", async ({ page }) => {
    await expect.soft(page.locator("h1")).toBeVisible();
});

// Chained: .resolves.not
test("unconditional .resolves.not", async ({ page }) => {
    await expect(fetchData()).resolves.not.toBeNull();
});

// Chained: .rejects.not
test("unconditional .rejects.not", async ({ page }) => {
    await expect(badRequest()).rejects.not.toBeUndefined();
});

// Chained: .soft().not
test("unconditional expect.soft with .not", async ({ page }) => {
    await expect.soft(element).not.toBeHidden();
});

// A function nested in a test, without a condition
test("callback with expect", () => {
    [1, 2].forEach((n) => {
        expect(load(n)).toBe(n);
    });
});

// A condition around the test doesn't make its expect conditional
if (someCondition) {
    test("test inside if", () => {
        expect(1).toBe(1);
    });

    describe("suite inside if", () => {
        beforeEach(() => {
            expect(setUp()).toBe(true);
        });

        it("callback with expect", () => {
            [1, 2].forEach((n) => {
                expect(load(n)).toBe(n);
            });
        });
    });

    it.each([1, 2])("table test inside if", (n) => {
        [1, 2].forEach((m) => {
            expect(m).toBe(n);
        });
    });
}

someCondition && test("test inside logical and", () => {
    expect(1).toBe(1);
});

// A condition around a function that isn't in a test
const check = someCondition
    ? (value) => expect(value).toBe(1)
    : (value) => expect(value).toBe(2);
