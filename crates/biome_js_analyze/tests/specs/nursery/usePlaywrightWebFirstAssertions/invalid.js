// should generate diagnostics
import { expect, test as scenario } from "@playwright/test";
import * as playwright from "playwright/test";

scenario("shows the status", async ({ page: app }) => {
    expect(await app.getByRole("status").isVisible()).toBe(true);
    const button = app.getByRole("button").filter({ hasText: "Submit" }).first();
    const submit = button;
    expect(await submit.isEnabled()).toEqual(false);
    expect(await submit.isEnabled()).toStrictEqual(false);
    expect(await app.getByLabel("Agree").isChecked()).not.toBeTruthy();
    expect(await app.getByLabel("Agree").isChecked()).not.toBeFalsy();
});

playwright.test.fail.only("checks an embedded alert", (async ({ page }) => {
    const alert = page.frameLocator("iframe").locator(".alert");
    playwright.expect.soft(await alert.isVisible(), "alert").toBeTruthy();

    const embedded = page.locator("iframe").contentFrame();
    playwright.expect(await embedded.getByRole("button").isEnabled()).toBeTruthy();
    playwright.expect(await embedded.owner().isVisible()).toBe(true);
}));
