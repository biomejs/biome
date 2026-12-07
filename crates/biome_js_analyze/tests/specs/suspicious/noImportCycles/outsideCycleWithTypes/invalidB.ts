/* should generate diagnostics */

// `validShared.ts` is not part of the cycle. It comes before the import that
// continues the cycle, and only the latter is reported.
import { shared } from "./validShared.ts";
import type { C } from "./invalidC.ts";

export const b: C[] = [shared];
