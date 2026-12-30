/* should generate diagnostics */

test("if statement", async ({ page }) => {
    if (someCondition) {
        await expect(page).toHaveTitle("Title");
    }
});

test("ternary", async ({ page }) => {
    someCondition ? await expect(page).toHaveTitle("Title") : null;
});

test("logical and", async ({ page }) => {
    someCondition && await expect(page).toHaveTitle("Title");
});

test("logical or", async ({ page }) => {
    someCondition || await expect(page).toHaveTitle("Title");
});

test("nullish coalescing", async ({ page }) => {
    someValue ?? await expect(page).toHaveTitle("Title");
});

test("switch case", async ({ page }) => {
    switch (value) {
        case "a":
            await expect(page).toHaveTitle("Title");
            break;
    }
});

test("if with .not modifier", async ({ page }) => {
    if (someCondition) {
        await expect(page).not.toHaveTitle("Title");
    }
});

test("ternary with .not modifier", async ({ page }) => {
    someCondition ? await expect(page).not.toBeVisible() : null;
});

// .resolves modifier
test("if with .resolves", async ({ page }) => {
    if (someCondition) {
        await expect(fetchData()).resolves.toBeTruthy();
    }
});

// .rejects modifier
test("ternary with .rejects", async ({ page }) => {
    someCondition ? await expect(badRequest()).rejects.toThrow() : null;
});

// .poll() modifier
test("logical and with expect.poll", async ({ page }) => {
    someCondition && await expect.poll(() => getValue()).toBe(true);
});

// .soft() modifier
test("switch with expect.soft", async ({ page }) => {
    switch (value) {
        case "a":
            await expect.soft(page.locator("h1")).toBeVisible();
            break;
    }
});

// Chained modifiers: .resolves.not
test("if with .resolves.not", async ({ page }) => {
    if (someCondition) {
        await expect(fetchData()).resolves.not.toBeNull();
    }
});

// Chained modifiers: .rejects.not
test("ternary with .rejects.not", async ({ page }) => {
    someCondition ? await expect(badRequest()).rejects.not.toBeUndefined() : null;
});

// Chained modifiers: .soft().not
test("switch with expect.soft and .not", async ({ page }) => {
    switch (value) {
        case "a":
            await expect.soft(element).not.toBeHidden();
            break;
    }
});

// Catch clause
test("catch clause", async ({ page }) => {
    try {
        await page.click("button");
    } catch (e) {
        await expect(page).toHaveTitle("Title");
    }
});

// A function nested in a condition
test("callback inside if", () => {
    if (someCondition) {
        [1, 2].forEach((n) => {
            expect(load(n)).toBe(n);
        });
    }
});

test("callback inside logical and", () => {
    someCondition && items.forEach((item) => {
        expect(item).toBeDefined();
    });
});

test("callback inside ternary", () => {
    someCondition ? items.forEach((item) => expect(item).toBeDefined()) : null;
});

test("callback inside switch case", () => {
    switch (value) {
        case "a":
            items.forEach((item) => {
                expect(item).toBeDefined();
            });
            break;
    }
});

test("callback inside catch clause", async () => {
    try {
        await load();
    } catch (e) {
        items.forEach((item) => {
            expect(item).toBeDefined();
        });
    }
});

test("callback inside a callback inside if", () => {
    if (someCondition) {
        groups.forEach((group) => {
            group.items.forEach((item) => {
                expect(item).toBeDefined();
            });
        });
    }
});

test("function declaration inside if", () => {
    if (someCondition) {
        function check(value) {
            expect(value).toBeDefined();
        }
        check(1);
    }
});

test("step inside if", async ({ page }) => {
    if (someCondition) {
        await test.step("check the title", async () => {
            await expect(page).toHaveTitle("Title");
        });
    }
});

it.each([1, 2])("callback inside if in a table test", (n) => {
    if (someCondition) {
        items.forEach((item) => {
            expect(item).toBe(n);
        });
    }
});

test.each`
    value
    ${1}
`("callback inside if in a template table test", ({ value }) => {
    if (someCondition) {
        items.forEach((item) => {
            expect(item).toBe(value);
        });
    }
});

test("argument of a test call inside if", () => {
    if (someCondition) {
        test.skip(expect(value).toBe(1), "Reason");
    }
});
