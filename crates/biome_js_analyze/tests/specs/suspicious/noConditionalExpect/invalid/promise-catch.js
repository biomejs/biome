/* should generate diagnostics */

test("rejects an unknown id", async () => {
    await load(1).catch((error) => {
        expect(error).toBeInstanceOf(Error);
    });
});

test("returned catch", async () => {
    return load(1).catch(function (error) {
        expect(error).toBeInstanceOf(Error);
    });
});

test("then rejection handler", async () => {
    await load(1).then(
        () => {},
        (error) => {
            expect(error).toBeInstanceOf(Error);
        }
    );
});

test("chained after then", async () => {
    await load(1).then((value) => value).catch((error) => {
        expect(error).toBeInstanceOf(Error);
    });
});
