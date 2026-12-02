import path from "node:path";
import { defineConfig } from "vitest/config";

// Test workers inherit the environment, so every artifact from one invocation
// lands in the same results folder.
const stamp = new Date().toISOString().replace(/[:.]/g, "-");
process.env.EVAL_RESULTS_DIR ??= path.join(
	import.meta.dirname,
	"results",
	`${stamp}-${process.pid}`,
);
const resultsDir = process.env.EVAL_RESULTS_DIR;

export default defineConfig({
	test: {
		// The root is `.agents`, so that the suite can import the cases that
		// each skill keeps in its own folder.
		root: path.join(import.meta.dirname, ".."),
		include: ["evals/*.eval.ts", "evals/lib/*.test.ts"],
		testTimeout: 40 * 60_000,
		maxConcurrency: Number(process.env.EVAL_CONCURRENCY ?? 2),
		reporters: ["vitest-evals/reporter", "json"],
		outputFile: {
			json: path.join(resultsDir, "vitest-results.json"),
		},
	},
});
