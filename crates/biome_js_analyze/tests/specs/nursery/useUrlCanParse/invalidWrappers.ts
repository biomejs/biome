/* should generate diagnostics */
import { URL as NodeURL } from "node:url";

function isValid(value: string) {
    try { (new URL(value) as URL); return true; } catch { return false; }
}

function isInvalid(value: string) {
    type Constructor = new (input: string) => NodeURL;
    try { new (NodeURL as Constructor)(value); return false; } catch { return true; }
}
