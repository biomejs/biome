// should generate diagnostics
import unusedApp, { start as run } from "./app";
import unusedApi, * as api from "./api";
import unusedLog, { debug, info } from "./log";

run(api, info);
