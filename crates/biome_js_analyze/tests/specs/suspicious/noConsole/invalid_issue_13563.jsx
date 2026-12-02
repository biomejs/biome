/* should generate diagnostics */

const ternary = (ok) => (ok ? console.log("x") : 1);
const and = (ok) => ok && console.log("x");
const or = (ok) => ok || console.log("x");
const initializer = console.log("x");
foo(console.log("x"));

const parenthesizedBody = () => (console.log("x"));
const object = { a: console.log("x") };
const template = `${console.log("x")}`;
const element = <div>{console.log("x")}</div>;

function returned() {
    return console.log("x");
}

async function awaited() {
    await console.log("x");
}

console.log("x"), foo();
console.log("x").foo;
void console.log("x");
for (console.log("x"); ; ) {}
