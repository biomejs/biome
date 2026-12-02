import { mkdtemp, rm, writeFile } from "node:fs/promises";
import os from "node:os";
import path from "node:path";
import { describe, expect, it } from "vitest";
import { type CaseDefinition, normalizeCase } from "./cases";
import { parseArms, parseRuns, parseVotes } from "./config";
import { extractVerdict, judgePrompt } from "./grade";
import { runShell } from "./shell";

function caseDefinition(checks: CaseDefinition["checks"]): CaseDefinition {
	return {
		id: "example",
		description: "example",
		skills: [],
		task: "Edit the comments.",
		files: { "file.rs": "file.rs" },
		file: "file.rs",
		anchor: "fn example",
		key: [],
		checks,
	};
}

describe("case loading", () => {
	it("requires a body for commentLinesGoDown", () => {
		expect(() =>
			normalizeCase(
				caseDefinition({ commentLinesGoDown: true }),
				"skill",
				"/evals",
			),
		).toThrow("skill/example: commentLinesGoDown requires hasBody");
	});
});

describe("configuration", () => {
	it("requires positive run counts and positive odd vote counts", () => {
		expect(parseRuns(undefined)).toBe(3);
		expect(parseVotes(undefined)).toBe(1);
		for (const value of ["", "0", "-1", "1.5", "many"]) {
			expect(() => parseRuns(value)).toThrow("positive integer");
			expect(() => parseVotes(value)).toThrow("positive integer");
		}
		expect(() => parseVotes("2")).toThrow("must be odd");
	});

	it("validates arm names and preserves equals signs in paths", () => {
		expect(parseArms("revised=skills=copy", "/repo")).toEqual([
			{
				name: "revised",
				skillsDir: path.resolve("/repo", "skills=copy"),
			},
		]);
		for (const value of [
			"missing",
			"empty=",
			"../outside=skills",
			"..=skills",
		]) {
			expect(() => parseArms(value, "/repo")).toThrow();
		}
		expect(() => parseArms("current=skills,current=other", "/repo")).toThrow(
			"duplicate EVAL_ARMS name",
		);
	});
});

describe("judge data", () => {
	it("extracts a verdict before trailing text with braces", () => {
		expect(
			extractVerdict(
				'prefix {"pass":true,"evidence":"found it"}\nNote: see {item}',
			),
		).toEqual({ pass: true, detail: "found it" });
	});

	it("rejects unknown and inherited rubric placeholders", async () => {
		const evalsDir = await mkdtemp(path.join(os.tmpdir(), "biome-eval-test-"));
		try {
			const evalCase = normalizeCase(caseDefinition({}), "skill", evalsDir);
			const source = "/// Example.\nfn example() {}\n";
			for (const placeholder of ["missing", "constructor"]) {
				await writeFile(path.join(evalsDir, "rubric.md"), `{{${placeholder}}}`);
				await expect(
					judgePrompt(
						evalCase,
						{ id: "criterion", rubric: "rubric.md" },
						source,
						source,
						evalsDir,
					),
				).rejects.toThrow(`unknown placeholder {{${placeholder}}}`);
			}
		} finally {
			await rm(evalsDir, { recursive: true, force: true });
		}
	});
});

describe("shell commands", () => {
	const nodeCommand = (script: string) =>
		`${JSON.stringify(process.execPath)} -e ${JSON.stringify(script)}`;

	it("kills descendants and reports a timeout", async () => {
		if (process.platform === "win32") return;
		const result = await runShell(nodeCommand("setTimeout(() => {}, 3000)"), {
			cwd: process.cwd(),
			timeoutMs: 50,
		});
		expect(result.timedOut).toBe(true);
		expect(result.ms).toBeLessThan(1500);
	});

	it("handles a command that closes stdin early", async () => {
		const result = await runShell(nodeCommand("process.exit(2)"), {
			cwd: process.cwd(),
			stdin: "x".repeat(1_000_000),
			timeoutMs: 1_000,
		});
		expect(result.timedOut).toBe(false);
		expect(result.code).toBe(2);
	});
});
