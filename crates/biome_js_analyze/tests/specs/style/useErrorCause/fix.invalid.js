// should generate diagnostics
try { work(); } catch (error) {
    throw new Error();
}
try { work(); } catch (error) {
    throw new Error;
}
try { work(); } catch (error) {
    throw new AggregateError([]);
}
try { work(); } catch (error) {
    throw new Error("failed");
}
try { work(); } catch (error) {
    throw new AggregateError([], "failed");
}
try { work(); } catch (error) {
    throw new Error("failed", { detail: 1 });
}
try { work(); } catch (error) {
    throw new CustomError("failed", 42);
}
try { work(); } catch (error) {
    throw new CustomError("failed", { detail: 1 });
}
try { work(); } catch (error) {
    throw new Error("failed", options);
}
try { work(); } catch (error) {
    const error2 = error;
    throw new Error("failed", { cause: error2 });
}
try { work(); } catch (error) {
    { let error = other; throw new Error("failed"); }
}
