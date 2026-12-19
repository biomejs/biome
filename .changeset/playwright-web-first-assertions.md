---
"@biomejs/biome": patch
---

Added the nursery rule [`usePlaywrightWebFirstAssertions`](https://biomejs.dev/linter/rules/use-playwright-web-first-assertions/). It suggests retrying Playwright assertions when a test checks locator state only once.

```js
import { expect, test } from "@playwright/test";

test("shows the status", async ({ page }) => {
    expect(await page.getByRole("status").isVisible()).toBe(true);
});
```
