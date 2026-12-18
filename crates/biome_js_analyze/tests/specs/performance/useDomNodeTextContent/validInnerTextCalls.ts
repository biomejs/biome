/* should not generate diagnostics */
import type { Page } from "@playwright/test";

export function bodyText(page: Page) {
    const locator = page.locator("body");
    page.locator("body").innerText();
    locator["innerText"]();
    locator.innerText?.();
    (locator.innerText)();
}
