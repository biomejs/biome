// should generate diagnostics
try { work(); } catch {
    throw new Error("failed");
}
try { work(); } catch {
    throw new CustomError("failed", { detail: 1 });
}
try { work(); } catch {
    throw new Error("failed", options);
}
try { work(); } catch {
    if (condition) throw new Error("first");
    throw new Error("second");
}
