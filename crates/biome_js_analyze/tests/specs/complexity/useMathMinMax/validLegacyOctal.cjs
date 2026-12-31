/* should not generate diagnostics */
function signedOversizedLegacyOctalDateExcluded() {
    const box = { "-2.4178516392292583e+39": new Date(1) };
    return box[-077777777777777777777777777777777777777777777] > 0
        ? box[-077777777777777777777777777777777777777777777]
        : 0;
}

function unsignedOversizedLegacyOctalDateExcluded() {
    const box = { "2.4178516392292583e+39": new Date(1) };
    return box[077777777777777777777777777777777777777777777] > 0
        ? box[077777777777777777777777777777777777777777777]
        : 0;
}

function smallSignedLegacyOctalDateExcluded() {
    const { "-8": a } = { [-010]: new Date(1) };
    return a > 0 ? a : 0;
}
