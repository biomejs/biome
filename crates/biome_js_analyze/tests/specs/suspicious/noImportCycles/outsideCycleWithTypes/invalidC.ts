/* should generate diagnostics */

// `validShared.ts` is not part of the cycle. It comes before the import that
// closes the cycle, and only the latter is reported.
import { shared } from "./validShared.ts";
import type { A } from "./invalidA.ts";

export type C = A | typeof shared;
