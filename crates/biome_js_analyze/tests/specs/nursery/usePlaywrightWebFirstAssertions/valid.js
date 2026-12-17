// should not generate diagnostics
import { expect, test } from "@playwright/test";
import { expect as unitExpect } from "vitest";

test("checks locator state", async ({ page }) => {
    const status = page.getByRole("status");
    await expect(status).toBeVisible();
    await expect.poll(() => status.isVisible()).toBe(true);
    unitExpect(await status.isVisible()).toBe(true);
    expect(await status.isVisible()).toBe(Boolean(process.env.VISIBLE));
    expect(await status.isVisible()).toMatchSnapshot();
    expect(await status.isVisible({ timeout: 100 })).toBe(true);
    expect(await status?.isVisible()).toBe(true);
    expect(await page.isVisible(".status")).toBe(true);
    page.filter = () => ({ isVisible: () => true });
    expect(await page.filter().isVisible()).toBe(true);
    const frame = page.frameLocator("iframe").first();
    frame.isVisible = () => true;
    expect(await frame.isVisible()).toBe(true);

    const unrelated = { isVisible: () => true };
    expect(await unrelated.isVisible()).toBe(true);
    let replaced = status;
    replaced = unrelated;
    expect(await replaced.isVisible()).toBe(true);
});

test("keeps a shadowed expect", async ({ page }) => {
    const expect = getCustomExpect();
    expect(await page.getByRole("status").isVisible()).toBe(true);
});

const page = { getByRole: () => ({ isVisible: () => true }) };
expect(await page.getByRole("status").isVisible()).toBe(true);

function register(run) {}
register(async ({ page }) => {
    expect(await page.getByRole("status").isVisible()).toBe(true);
});
