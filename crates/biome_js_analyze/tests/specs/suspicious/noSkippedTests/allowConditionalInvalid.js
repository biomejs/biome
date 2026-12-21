/* should generate diagnostics */
test.skip("skipped test", () => {});
it.skip("skipped test", () => {});
describe.skip("skipped suite", () => {});
xit("skipped test", () => {});
test["skip"]("bracket notation", async () => {});

test("bare skip outside if", async () => {
    test.skip();
});

test("skip in the condition of an if", async () => {
    if (test.skip()) {
    }
});

test("skip in a function declared inside an if", async () => {
    if (isLinux) {
        const skipLater = () => {
            test.skip();
        };
    }
});

test.describe.skip("skipped suite", () => {});
test("skipped step", async () => {
    await test.step.skip("skipped step", async () => {});
});
describe.skip(isLinux);
const name = "computed name";
test.skip(name, () => {});
test["skip"](name, () => {});
it.fixme(name, function () {});
const callback = () => {};
test.skip(name, callback);
test.skip(name, (() => {}));

if (isLinux) {
    test.skip();
}

describe("skip inside an if in a suite callback", () => {
    if (isLinux) {
        it.skip();
    }
});

function namedCallback() {}
test.skip(name, namedCallback);

const args = [name, () => {}];
test.skip(...args);

test.beforeAll(() => {
    if (isLinux) {
        test.skip();
    }
});

test.beforeEach(() => {
    if (isLinux) {
        test.skip();
    }
});

test.afterEach(() => {
    if (isLinux) {
        test.skip();
    }
});

function body() {}
const callback = body;
test.skip(name, callback);

function registerSkipped(testCallback) {
    test.skip(name, testCallback);
}

test.skip(name, globalCallback);

let reassignedReason = "Not supported";
reassignedReason = () => {};
test.skip(name, reassignedReason);

let mutableReason = "Not supported";
const aliasOfMutable = mutableReason;
test.skip(name, aliasOfMutable);

test.skip(name, tag`not a plain string`);
