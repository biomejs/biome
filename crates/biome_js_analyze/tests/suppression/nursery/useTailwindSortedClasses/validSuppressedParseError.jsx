/* should not generate diagnostics */
const cc = ["a", "b"];
// biome-ignore syntax/tailwind/parse: Array.prototype.join, not a Tailwind helper
cc.join(", ");
