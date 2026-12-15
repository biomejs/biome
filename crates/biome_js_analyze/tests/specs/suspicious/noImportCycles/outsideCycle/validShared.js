/* should not generate diagnostics */

// This file is imported by one cycle and imports another, but it is part of
// neither.
import { otherA } from "./invalidOtherA.js";

export const shared = otherA;
