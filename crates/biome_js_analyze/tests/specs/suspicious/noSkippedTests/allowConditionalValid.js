/* should not generate diagnostics */
test("skip inside if", async () => {
    if (!process.env.CI) {
        test.skip();
    }
});

test("fixme inside else", async () => {
    if (isLinux) {
        doSomething();
    } else {
        test.fixme();
    }
});

test("skip inside nested block of if", async () => {
    if (isWindows) {
        for (const item of items) {
            it.skip();
        }
    }
});

test("conditional skip", async ({ browserName }) => {
    test.skip(browserName === "firefox");
});

test("conditional skip with reason", async ({ browserName }) => {
    test.skip(browserName === "webkit", "Not supported on WebKit");
});

it("conditional it.skip", async () => {
    it.skip(isMobile);
});

test("conditional fixme", async () => {
    test.fixme(isFlaky, "Flaky on CI");
});
test.skip(({ browserName }) => browserName === "firefox", "Not supported on Firefox");

const webkitReason = "Not supported on WebKit";
test("reason in a variable", async ({ browserName }) => {
    test.skip(browserName === "webkit", webkitReason);
});

test("parenthesised callback", (async () => {
    if (isLinux) {
        test.skip();
    }
}));

const baseReason = "Not supported on WebKit";
const aliasedReason = baseReason;
test("reason through an alias", async ({ browserName }) => {
    test.skip(browserName === "webkit", aliasedReason);
});

const templateReason = `Not supported on ${platform}`;
test("template reason in a variable", async () => {
    test.skip(isLinux, templateReason);
});

test("concatenated reason in a variable", () => {
    const reason = "Not " + "supported";
    test.skip(isLinux, reason);
});

test("concatenated reason with a value", () => {
    test.skip(isLinux, "Not supported on " + platform);
});
