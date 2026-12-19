/* should not generate diagnostics */
const x = Math.PI;
const y = Math.LN10;
const z = 2.301;
const w = 2.304;
const piOk = 3.14;

const tooMuchRounded = [
	2.7184, // E
    2.302585094, // LN10
    0.6931471807, // LN2
    0.4342944819034, // LOG10E
    1.442695042, // LOG2E
    3.1415926537, // PI
    0.7071067813, // SQRT1_2
    1.4142135625, // SQRT2
];

// Fractions made only of zeros have no significant digits to compare.
const zeroFractions = [0.000, 1.000, 2.000, 3.000];
// Trailing zeros do not make a short fraction more precise.
const paddedFractions = [1.400, 2.700, 3.100];
