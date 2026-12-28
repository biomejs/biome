// should not generate diagnostics
import { start as run } from "./app" with { mode: "strict" };
import * as data from "./data.json" with { type: "json" };
import config from "./config.json" with { type: "json" };
import { open, /* cleanup */ close } from "./api" with { mode: "strict" };
import log, { info, } from "./log" with { level: "info" };
import plugin, * as hooks from "./plugin" with { mode: "strict" };

hooks.register(plugin);
run(data.default, config);
log(info, open());
close();
