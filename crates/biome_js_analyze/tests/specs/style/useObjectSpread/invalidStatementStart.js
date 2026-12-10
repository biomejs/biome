/* should generate diagnostics */
const f = (x) => x
const result = f
Object.assign({}, { a: 1 });

if (result) {
    Object.assign({}, { b: 2 })
}
