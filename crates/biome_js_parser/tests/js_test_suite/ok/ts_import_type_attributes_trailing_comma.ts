type A = typeof import("a.json", { with: { type: "json" }, });
type B = import("a.json", {
  with: {
    type: "json",
  },
});
