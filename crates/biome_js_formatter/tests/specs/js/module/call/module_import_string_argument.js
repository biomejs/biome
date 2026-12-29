import("./a/long/long/long/long/long/long/long/long/long/long/long/path/to/module");
import.defer("./a/long/long/long/long/long/long/long/long/long/long/long/long/path/to/module");
import.source("./a/long/long/long/long/long/long/long/long/long/long/long/long/path/to/module");
import.meta.resolve("./a/long/long/long/long/long/long/long/long/long/long/long/path/to/module");
require.resolve("./a/long/long/long/long/long/long/long/long/long/long/long/path/to/module");
require.resolve.paths("./a/long/long/long/long/long/long/long/long/long/long/long/path/to/module");

// Arguments with comments break
require(// 1
"foo");
require.resolve(/* 2 */ "./a/long/long/long/long/long/long/long/long/long/long/long/path/to/module");
import(// 3
"./a/long/long/long/long/long/long/long/long/long/long/long/path/to/module");

// Optional calls and calls inside a member chain use the normal argument layout
require?.("./a/long/long/long/long/long/long/long/long/long/long/long/long/path/to/module");
require.resolve?.("./a/long/long/long/long/long/long/long/long/long/long/long/path/to/module");
require.resolve.paths("./a/long/long/long/long/long/long/long/long/long/long/long/path/to/module").map(x => x);

const resolved = require.resolve("./a/long/long/long/long/long/long/long/long/long/long/long/path/to/module");
foo(import.meta.resolve("./a/long/long/long/long/long/long/long/long/long/long/long/path/to/module"));
const object = { module: import("./a/long/long/long/long/long/long/long/long/long/long/long/path/to/module") };
