// should generate diagnostics
import unusedApp, { start as run } from "./app" with { mode: "strict" };
import unusedData, * as data from "./data.json" with { type: "json" };
import config, * as unusedConfig from "./config.json" with { type: "json" };
import unusedApi, { skip, open, /* cleanup */ close } from "./api" with { mode: "strict" };
import log, { trace, info, debug } from "./log" with { level: "info" };

run(data.default, config);
log(info, open());
close();
