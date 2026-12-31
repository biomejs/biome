/* should not generate diagnostics */

import type { Base } from "./missing-module";

interface Extended extends Base {}

declare function choose(fn: () => Extended): string | undefined;
declare function choose(fn: () => number): string;

export const a1 = choose(() => 1)?.length;
