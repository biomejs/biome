/* should generate diagnostics */
const items = [1, 2];
const letters = "abc";
const alias = letters;

[
    ...(flag ? [a, b] : ""),
    ...(flag ? '' : [a, b]),
    ...(flag ? [] : "abc"),
    ...(flag ? 'abc' : []),
];

[,...(flag ? "" : items),,...(flag ? alias : []),];
[...(flag ? items : ``)];
[...(flag ? [] : letters)];
[...(flag ? "" : [])];
[...(flag ? [] : ``)];
[...(flag ? `\
` : [1])];
[...((flag ? (/* keep */ ``) : ([1])))];
[...(flag ? `text` : /* keep */ [] /* keep */)];
[...(flag ? [/* keep me */] : "abc")];
[...(flag ? "abc" : [ // keep me
])];
