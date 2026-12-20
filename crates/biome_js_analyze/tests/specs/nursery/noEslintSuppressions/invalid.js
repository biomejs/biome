/* should generate diagnostics */
// eslint-disable-next-line no-debugger -- temporary breakpoint
debugger;
// eslint-disable-next-line no-console, no-debugger -- diagnostic output
console.log("test");
/* eslint-disable-next-line no-debugger */
debugger;
// eslint-disable-next-line @typescript-eslint/no-explicit-any -- external API
const input = JSON.parse("{}");
// eslint-disable-next-line unknown-rule, no-debugger
debugger;
// eslint-disable-next-line import/named
import { value } from "module";
// eslint-disable-next-line
console.log(value);
// eslint-disable-next-line no-debugger

debugger;
console.log(value); // eslint-disable-line no-console
/* eslint-disable no-debugger */
debugger;
/* eslint-enable no-debugger */
// eslint-disable-next-line no-debugger --not-a-description
debugger;
// eslint-disable-next-line "no-debugger", 'no-console', --- diagnostic output
console.log("test");
// eslint-disable-next-line ,,
debugger;
// eslint-disable-next-line no-debugger-- malformed delimiter
debugger;
// eslint-disable-next-line no-debugger﻿-- diagnostic output
debugger;
// eslint-disable-next-line no-debugger -- 
debugger;
// biome-ignore lint/suspicious/noConsole: existing reason
// eslint-disable-next-line no-debugger
console.log("test"); debugger;
// biome-ignore lint/suspicious/noConsole: separate line
console.log("test");
// eslint-disable-next-line no-debugger
debugger;
console.log("test"); // biome-ignore lint/suspicious/noConsole: existing trailing suppression
// eslint-disable-next-line no-debugger
debugger;
// eslint-disable-next-line no-debugger
debugger; // biome-ignore lint/suspicious/noConsole: following suppression
console.log("test");
