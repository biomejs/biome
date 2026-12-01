import { cp, mkdir, mkdtemp, readFile, writeFile } from "node:fs/promises";
import os from "node:os";
import path from "node:path";
import type { ExpectStatic } from "vitest";
import {
	createHarness,
	createJudge,
	createJudgeHarness,
	describeEval,
} from "vitest-evals";
import { type EvalCase, type JudgeSpec, loadCases } from "./lib/cases";
import { applyEdits } from "./lib/edits";
import {
	extractVerdict,
	judgePrompt,
	type Outcome,
	type Scores,
	scriptedChecks,
} from "./lib/grade";
import { runShell } from "./lib/shell";

const repoRoot = path.resolve(import.meta.dirname, "../..");
const resultsDir = process.env.EVAL_RESULTS_DIR as string;

const agentCommand = process.env.EVAL_AGENT_CMD;
const judgeCommand = process.env.EVAL_JUDGE_CMD;
const runs = Number(process.env.EVAL_RUNS ?? 3);
const votes = Number(process.env.EVAL_JUDGE_VOTES ?? 1);
const calibrate = process.env.EVAL_CALIBRATE === "1";
const regradeDir = process.env.EVAL_REGRADE;

// An agent started inside the checkout would read the repository's own
// `AGENTS.md`, so workspaces must live outside it.
const workspaceRoot = path.resolve(
	process.env.EVAL_WORKSPACE_ROOT ??
		path.join(os.tmpdir(), "biome-skill-evals"),
);
if (`${workspaceRoot}${path.sep}`.startsWith(`${repoRoot}${path.sep}`)) {
	throw new Error(
		`EVAL_WORKSPACE_ROOT must be outside the repository: ${workspaceRoot}`,
	);
}

interface Arm {
	name: string;
	skillsDir: string;
}

/** Parses `name=path,name=path`. Each path is a folder of skills to test. */
function parseArms(value: string | undefined): Arm[] {
	if (!value) {
		return [
			{ name: "current", skillsDir: path.join(repoRoot, ".agents/skills") },
		];
	}
	return value.split(",").map((entry) => {
		const [name, dir] = entry.split("=");
		return { name, skillsDir: path.resolve(repoRoot, dir) };
	});
}

const filter = process.env.EVAL_CASES?.split(",");
const cases = loadCases().filter(
	(evalCase) => !filter || filter.some((text) => evalCase.id.includes(text)),
);

// The settings make a workspace and its diffs the same on every machine.
const GIT =
	"git -c user.name=eval -c user.email=eval@example.invalid -c diff.mnemonicPrefix=false -c diff.noprefix=false";

async function git(dir: string, command: string): Promise<string> {
	const result = await runShell(`${GIT} ${command}`, {
		cwd: dir,
		timeoutMs: 60_000,
	});
	if (result.code !== 0) {
		throw new Error(`git ${command} failed: ${result.stderr}`);
	}
	return result.stdout;
}

interface Workspace {
	dir: string;
	/** The graded file as the agent finds it. */
	start: string;
}

/**
 * Builds the workspace of `evalCase` as a git repository: the fixtures, the
 * starting state of the graded file, the task, and the skills of `arm`. The
 * cases and answer keys of a skill stay out of it.
 */
async function prepareWorkspace(
	evalCase: EvalCase,
	skillsDir?: string,
): Promise<Workspace> {
	await mkdir(workspaceRoot, { recursive: true });
	const dir = await mkdtemp(path.join(workspaceRoot, "run-"));
	for (const [target, fixture] of Object.entries(evalCase.files)) {
		await mkdir(path.dirname(path.join(dir, target)), { recursive: true });
		await cp(
			path.join(evalCase.evalsDir, "fixtures", fixture),
			path.join(dir, target),
		);
	}
	const file = path.join(dir, evalCase.file);
	let start = applyEdits(await readFile(file, "utf8"), evalCase.setup);
	await writeFile(file, start);
	await git(dir, "init -q");

	if (evalCase.change.length > 0) {
		await git(dir, "add -A");
		await git(dir, "commit -q -m setup");
		start = applyEdits(start, evalCase.change);
		await writeFile(file, start);
		await writeFile(path.join(dir, "CHANGE.diff"), await git(dir, "diff"));
	}
	if (skillsDir) {
		for (const skill of evalCase.skills) {
			await cp(
				path.join(skillsDir, skill),
				path.join(dir, ".agents/skills", skill),
				{
					recursive: true,
					filter: (source) => path.basename(source) !== "evals",
				},
			);
		}
	}
	await writeFile(path.join(dir, "TASK.md"), `${evalCase.task}\n`);
	await git(dir, "add -A");
	await git(dir, "commit -q -m baseline");
	return { dir, start };
}

interface CalibrationInput {
	kind: "calibration";
	evalCase: EvalCase;
	runDir: string;
	variant: "key" | "start";
}

interface EvaluationInput {
	kind: "evaluation";
	evalCase: EvalCase;
	relative: string;
	runDir: string;
	skillsDir: string;
}

type EvalInput = CalibrationInput | EvaluationInput;
type EvalOutput = string;

interface RunContext {
	before: string;
	runDir: string;
	workspaceDir: string;
}

interface ExecutionResult extends RunContext {
	after: string;
}

async function runPlan(input: EvalInput): Promise<ExecutionResult> {
	await mkdir(input.runDir, { recursive: true });
	const workspace = await prepareWorkspace(
		input.evalCase,
		input.kind === "evaluation" ? input.skillsDir : undefined,
	);
	let after: string;

	if (input.kind === "calibration") {
		after =
			input.variant === "start"
				? workspace.start
				: input.evalCase.key === "fixture"
					? await readFile(
							path.join(
								input.evalCase.evalsDir,
								"fixtures",
								input.evalCase.files[input.evalCase.file],
							),
							"utf8",
						)
					: applyEdits(workspace.start, input.evalCase.key);
		await writeFile(
			path.join(input.runDir, path.basename(input.evalCase.file)),
			after,
		);
	} else {
		const saved = path.join(input.runDir, "after", input.evalCase.file);
		if (regradeDir) {
			after = await readFile(
				path.join(regradeDir, input.relative, "after", input.evalCase.file),
				"utf8",
			);
		} else {
			if (!agentCommand) {
				throw new Error("EVAL_AGENT_CMD is not set");
			}
			const agent = await runShell(agentCommand, {
				cwd: workspace.dir,
				env: {
					EVAL_TASK_FILE: path.join(workspace.dir, "TASK.md"),
					EVAL_RUN_DIR: input.runDir,
					EVAL_LOG_NAME: "agent",
				},
				timeoutMs: 25 * 60_000,
			});
			await writeFile(
				path.join(input.runDir, "agent.stdout.txt"),
				agent.stdout,
			);
			await writeFile(
				path.join(input.runDir, "agent.stderr.txt"),
				agent.stderr,
			);
			if (agent.code !== 0) {
				throw new Error(
					`the agent command exited with ${agent.code}: ${agent.stderr.slice(-800)}`,
				);
			}
			await writeFile(
				path.join(input.runDir, "changes.diff"),
				await git(workspace.dir, "diff"),
			);
			after = await readFile(
				path.join(workspace.dir, input.evalCase.file),
				"utf8",
			);
		}
		await mkdir(path.dirname(saved), { recursive: true });
		await writeFile(saved, after);
	}

	return {
		after,
		before: workspace.start,
		runDir: input.runDir,
		workspaceDir: workspace.dir,
	};
}

const skillHarness = createHarness<EvalInput, EvalOutput>({
	name: "skill-agent-command",
	run: async ({ input, setArtifact }) => {
		const execution = await runPlan(input);
		setArtifact("before", execution.before);
		setArtifact("caseId", input.evalCase.id);
		setArtifact("runDir", execution.runDir);
		setArtifact("workspaceDir", execution.workspaceDir);
		return {
			output: execution.after,
			messages: [
				{ role: "user", content: input.evalCase.task },
				{ role: "assistant", content: execution.after },
			],
		};
	},
});

function scriptedJudge(criterion: string, outcome: Outcome) {
	return createJudge<EvalInput, EvalOutput>(criterion, () => ({
		score: outcome.pass ? 1 : 0,
		metadata: { rationale: outcome.detail },
	}));
}

function verdictFrom(value: unknown): Outcome {
	if (value && typeof value === "object" && "pass" in value) {
		const verdict = value as { detail?: unknown; pass?: unknown };
		if (typeof verdict.pass === "boolean") {
			return {
				pass: verdict.pass,
				detail: typeof verdict.detail === "string" ? verdict.detail : "",
			};
		}
	}
	throw new Error(
		`the judge harness returned no verdict: ${JSON.stringify(value)}`,
	);
}

function rubricJudge(
	evalCase: EvalCase,
	spec: JudgeSpec,
	context: RunContext,
	record: (outcome: Outcome) => void,
) {
	return createJudge<EvalInput, EvalOutput>(
		spec.id,
		async ({ output, runJudge }) => {
			if (!runJudge) {
				throw new Error(`${spec.id} requires EVAL_JUDGE_CMD`);
			}
			const prompt = await judgePrompt(
				evalCase,
				spec,
				context.before,
				output,
				context.workspaceDir,
			);
			await writeFile(
				path.join(context.runDir, `judge-${spec.id}.prompt.md`),
				prompt,
			);
			const verdicts: Outcome[] = [];
			for (let vote = 1; vote <= votes; vote++) {
				verdicts.push(
					verdictFrom(
						await runJudge({
							prompt,
							responseFormat: {
								type: "json",
								schema: {
									type: "object",
									properties: {
										pass: { type: "boolean" },
										evidence: { type: "string" },
									},
									required: ["pass", "evidence"],
								},
							},
						}),
					),
				);
			}
			const passes = verdicts.filter((verdict) => verdict.pass).length;
			const pass = passes * 2 > verdicts.length;
			const deciding = verdicts.find((verdict) => verdict.pass === pass);
			const outcome = {
				pass,
				detail: `${passes}/${verdicts.length} votes pass. ${deciding?.detail ?? ""}`,
			};
			record(outcome);
			return {
				score: pass ? 1 : 0,
				metadata: { rationale: outcome.detail },
			};
		},
	);
}

function commandJudgeHarness(
	command: string,
	runDir: string,
	criterion: string,
) {
	let vote = 0;
	return createJudgeHarness({
		name: "skill-judge-command",
		run: async ({ prompt }) => {
			vote++;
			const result = await runShell(command, {
				cwd: runDir,
				stdin: prompt,
				env: {
					EVAL_RUN_DIR: runDir,
					EVAL_LOG_NAME: `judge-${criterion}-${vote}`,
				},
				timeoutMs: 10 * 60_000,
			});
			await writeFile(
				path.join(runDir, `judge-${criterion}-${vote}.out.txt`),
				result.stdout,
			);
			if (result.code !== 0) {
				throw new Error(
					`the judge command exited with ${result.code}: ${result.stderr.slice(-600)}`,
				);
			}
			return extractVerdict(result.stdout);
		},
	});
}

function runContextFor(
	result: Awaited<ReturnType<typeof skillHarness.run>>,
): RunContext {
	const before = result.artifacts?.before;
	const runDir = result.artifacts?.runDir;
	const workspaceDir = result.artifacts?.workspaceDir;
	if (
		typeof before !== "string" ||
		typeof runDir !== "string" ||
		typeof workspaceDir !== "string"
	) {
		throw new Error("skill eval run is missing execution artifacts");
	}
	return { before, runDir, workspaceDir };
}

async function assess(
	evalCase: EvalCase,
	result: Awaited<ReturnType<typeof skillHarness.run>>,
	assert: ExpectStatic,
): Promise<Scores> {
	const context = runContextFor(result);
	const scores = scriptedChecks(evalCase, context.before, result.output);
	for (const [criterion, outcome] of Object.entries(scores)) {
		await assert(result).toSatisfyJudge(scriptedJudge(criterion, outcome), {
			threshold: null,
		});
	}
	if (!judgeCommand) return scores;
	for (const spec of evalCase.judges) {
		let outcome: Outcome | undefined;
		await assert(result).toSatisfyJudge(
			rubricJudge(evalCase, spec, context, (value) => {
				outcome = value;
			}),
			{
				judgeHarness: commandJudgeHarness(
					judgeCommand,
					context.runDir,
					spec.id,
				),
				threshold: null,
			},
		);
		if (!outcome) {
			throw new Error(`${spec.id} recorded no outcome`);
		}
		scores[spec.id] = outcome;
	}
	return scores;
}

function failed(scores: Scores): string[] {
	return Object.keys(scores).filter((name) => !scores[name].pass);
}

if (calibrate) {
	const rows = cases.flatMap((evalCase) =>
		(["key", "start"] as const).map((variant) => ({
			caseId: evalCase.id,
			evalCase,
			input: {
				kind: "calibration" as const,
				variant,
				evalCase,
				runDir: path.join(resultsDir, "calibration", evalCase.id, variant),
			},
			variant,
		})),
	);
	describeEval("calibration", { harness: skillHarness }, (it) => {
		it.concurrent.for(rows)(
			"$caseId / $variant",
			async ({ evalCase, input, variant }, { run, expect: assert }) => {
				const result = await run(input);
				const scores = await assess(evalCase, result, assert);

				if (variant === "key") {
					assert(failed(scores), JSON.stringify(scores, null, 2)).toEqual([]);
				} else {
					const expected = evalCase.baselineFails.filter(
						(name) => name in scores,
					);
					const passing = expected.filter((name) => scores[name].pass);
					assert(passing, JSON.stringify(scores, null, 2)).toEqual([]);
				}
			},
		);
	});
} else {
	if (!agentCommand && !regradeDir) {
		throw new Error(
			[
				"EVAL_AGENT_CMD is not set, so there is no agent to run.",
				"",
				"  Run the evals:    just test-skills-run",
				"  Check the cases:  just test-skills   (free, calls no model)",
				"",
				"Both scripts are described in .agents/evals/README.md.",
			].join("\n"),
		);
	}
	if (!judgeCommand) {
		console.warn(
			"EVAL_JUDGE_CMD is not set. Only the scripted checks will run.",
		);
	}
	const rows = parseArms(process.env.EVAL_ARMS).flatMap((arm) =>
		cases.flatMap((evalCase) =>
			Array.from({ length: runs }, (_, index) => {
				const runNumber = index + 1;
				const relative = path.join(arm.name, evalCase.id, `run-${runNumber}`);
				return {
					armName: arm.name,
					caseId: evalCase.id,
					evalCase,
					input: {
						kind: "evaluation" as const,
						evalCase,
						relative,
						runDir: path.join(resultsDir, relative),
						skillsDir: arm.skillsDir,
					},
					runNumber,
				};
			}),
		),
	);
	describeEval("skill evals", { harness: skillHarness }, (it) => {
		it.concurrent.for(rows)(
			"$armName / $caseId / run $runNumber",
			async ({ evalCase, input }, { run, expect: assert }) => {
				const result = await run(input);
				await assess(evalCase, result, assert);
			},
		);
	});
}
