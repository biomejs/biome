// Comments before the source of an import with empty braces lead the source
import { /* inside */ } from "a";
import /* before braces */ {} from "a";
import {} /* before from */ from "a";
import /* a */ {/* b */} /* c */ from /* d */ "a";
import {
	// inside
} from "a";
import // before braces
{} from "a";
import {}
// before from
from "a";
import /* a */ {} from "a" with { type: "json" };

// Comments around non-empty braces stay in place
import /* a */ { b } /* c */ from "a";
import a, { /* b */ } from "a";
