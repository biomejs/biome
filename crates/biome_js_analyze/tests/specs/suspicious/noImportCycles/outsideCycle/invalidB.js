/* should generate diagnostics */

// `validShared.js` is not part of the cycle. It comes before the import that
// continues the cycle, and only the latter is reported.
import { shared } from "./validShared.js";
import { c } from "./invalidC.js";

export const b = [shared, c];
