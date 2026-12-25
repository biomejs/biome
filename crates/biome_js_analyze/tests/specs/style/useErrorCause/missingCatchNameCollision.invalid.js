// should generate diagnostics
const err = 1;
const \u0065rr2 = 3;
try { work(); } catch {
    const err1 = 2;
    console.log(err, err1, \u0065rr2);
    throw new Error("failed");
}
