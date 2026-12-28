function smallSignedLegacyOctalNumericReported() {
    const { "-8": a } = { [-010]: 1 };
    return a > 0 ? a : 0;
}

function dynamicNegatedIndexRemainsReported(box, i) {
    return box[-i] > 0 ? box[-i] : 0;
}
