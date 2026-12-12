/* should not generate diagnostics */
[,,,];
[...(flag ? [item] : [])];
[...(flag ? [] : [])];
[...(flag ? "" : "abc")];
[...(flag ? `` : `abc`)];
[...(flag ? "abc" : [item])];
[...(flag ? [,] : "abc")];
[...(flag ? tag`` : [item])];
[...(flag ? [] : tag`abc`)];
[...(flag ? `${value}` : [item])];
[...(flag ? "\n" : [item])];
[...(flag ? "" : unknown)];
[...(flag ? unknown : [])];
[...(flag ? (other ? "" : "abc") : [item])];
[...(flag ? [] : (other && "abc") || [])];
[...(flag ? [] : object.value)];
[...(items || [])];
[flag ? "" : [item]];
const object = { ...(flag ? "" : [item]) };
call(...(flag ? [] : "abc"));
new Example(...(flag ? "" : [item]));

const empty = "";
[...(flag ? empty : [item])];
const emptyArray = [];
[...(flag ? "abc" : emptyArray)];
let mutable = "abc";
mutable = getItems();
[...(flag ? mutable : [])];
const text = "abc";
function example(text) {
    return [...(flag ? text : [])];
}
