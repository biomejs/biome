const Counter = decorator("my-counter")((props: { initialCount?: number; label?: string }) => {
  return null;
});

let Other = decorator("my-counter")((props: { initialCount?: number; label?: string }) => {
  return null;
});

const Expr = decorator("my-counter")((props: { initialCount?: number; label?: string }) => props.label);

const Member = ns.decorator("my-counter")((props: { initialCount?: number; label?: string }) => {
  return null;
});

export = decorator("my-counter")((props: { initialCount?: number; label?: string }) => {
  return null;
});

module.exports = decorator("my-counter")((props: { initialCount?: number; label?: string }) => {
  return null;
});

const Short = decorator("a")((props: { a: number }) => {});

const Two = decorator("my-counter")((props: { initialCount?: number; label?: string }) => {
  return null;
}, extra);

export default decorator("my-counter")((props: { initialCount?: number; label?: string }) => {
  return null;
});

const ReturnType = decorator("my-counter")((a): Promise<Array<Map<string, aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa>>> => { return 1; });
