/* should generate diagnostics */

test("no assertion", async ({ page }) => {
    await page.goto("/");
});

test.skip("skipped without assertion", async ({ page }) => {
    await page.click("button");
});

it("it function without assertion", async ({ page }) => {
    await page.fill("input", "value");
});

test.each([1, 2])("each without assertion", async (n) => {
    await load(n);
});

it.each([1, 2])("it.each without assertion", async (n) => {
    await load(n);
});

test.skip.each([1, 2])("skipped each without assertion", async (n) => {
    await load(n);
});

test.for([1, 2])("for without assertion", async (n) => {
    await load(n);
});

test.each`
    value
    ${1}
    ${2}
`("tagged template each without assertion", async ({ value }) => {
    await load(value);
});
