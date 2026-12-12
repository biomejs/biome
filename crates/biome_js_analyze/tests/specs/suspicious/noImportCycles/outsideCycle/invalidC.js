/* should generate diagnostics */

// `validShared.js` is not part of the cycle. It comes before the import that
// closes the cycle, and only the latter is reported.
import { shared } from "./validShared.js";
import { a } from "./invalidA.js";

export const c = [shared, a];
