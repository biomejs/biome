# Skill evals

Behavior tests for the skills in [`.agents/skills`](../skills/README.md). An eval gives an agent a small workspace, a task, and one version of a skill, then grades what the agent wrote. The harness uses `vitest-evals` for runs, judges, terminal reporting, and JSON reports.

Run the evals by hand when a skill changes. They call an agent and a judge model, so they cost money and take minutes per run. CI does not run them.

## The two commands

The harness contains no code for any agent vendor. It runs two shell commands that you supply.

| Variable         | Contract                                                                                                                                                    |
| ---------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `EVAL_AGENT_CMD` | Runs with the workspace as its working directory. It reads the task from the file named by `EVAL_TASK_FILE`, edits files in place, and exits with status 0. |
| `EVAL_JUDGE_CMD` | Reads a prompt on standard input and prints a JSON object `{"pass": boolean, "evidence": string}`. Other text around the object is ignored.                 |

Both commands also receive `EVAL_RUN_DIR`, a folder for their own logs, and `EVAL_LOG_NAME`, a file name stem that is unique within that folder. The paid `just` recipes use `.agents/evals/local/agent.sh` and `judge.sh` by default; set `EVAL_AGENT_CMD` or `EVAL_JUDGE_CMD` only to override them.

Wrap your agent in a small script that satisfies the contract, and keep your scripts in `.agents/evals/local/`, which git ignores. Start the agent without your personal instructions, plugins, and hooks, so that the skill under test is the only guidance it has. Give it tools to read and edit files, and nothing else.

This pair of scripts drives Claude Code. Any agent that can run without prompts works the same way.

```sh
#!/bin/sh
# .agents/evals/local/agent.sh
claude -p "Read the file TASK.md in the current directory and carry out the task it describes." \
	--safe-mode --model "${EVAL_AGENT_MODEL:-fable}" \
	--permission-mode acceptEdits --tools "Read,Edit,Grep,Glob" \
	--max-budget-usd 3 --no-session-persistence --output-format json \
	>"$EVAL_RUN_DIR/$EVAL_LOG_NAME.cli.json"
```

```sh
#!/bin/sh
# .agents/evals/local/judge.sh
output="$EVAL_RUN_DIR/$EVAL_LOG_NAME.cli.json"
claude -p --safe-mode --model "${EVAL_JUDGE_MODEL:-sonnet}" --tools "" \
	--max-budget-usd 0.50 --no-session-persistence --output-format json \
	--json-schema '{"type":"object","properties":{"pass":{"type":"boolean"},"evidence":{"type":"string"}},"required":["pass","evidence"]}' \
	>"$output" || exit $?
# Read the structured verdict from the CLI's JSON result.
node -e '
const raw = JSON.parse(require("fs").readFileSync(process.argv[1], "utf8"));
const result = Array.isArray(raw)
  ? raw.find((event) => event.type === "result") ?? {}
  : raw;
const verdict = result.structured_output ?? result.result ?? "";
process.stdout.write(typeof verdict === "string" ? verdict : JSON.stringify(verdict));
' "$output"
```

## Running

Check every case first. This calls no model and costs nothing:

```shell
just test-skills
```

Pass a case filter to check fewer cases:

```shell
just test-skills held-property-rework
```

Then run one case once, to confirm that your local scripts work before paying for all of them:

```shell
just test-skills-run held-property-rework 1
```

`test-skills-run` uses `.agents/evals/local/agent.sh` and `judge.sh`. Without a case or run count, it runs every case three times. `test-skills-judge` calibrates the rubrics with the judge model but does not call an agent:

```shell
just test-skills-judge held-property-rework
```

Each invocation writes a standard Vitest JSON report to `.agents/evals/results/<run-id>/vitest-results.json`. The same folder keeps the edited files, diffs, judge prompts, and raw command output used to investigate a run.

| Variable              | Default                               | Effect                                                                                                                                        |
| --------------------- | ------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------- |
| `EVAL_ARMS`           | `current=.agents/skills`              | Skill versions to compare, as `name=folder` pairs separated by commas. Each folder holds skills in the layout of `.agents/skills`.            |
| `EVAL_RUNS`           | `3`                                   | Runs per case and skill version.                                                                                                              |
| `EVAL_JUDGE_VOTES`    | `1`                                   | Positive odd number of verdicts requested per judged criterion. The majority decides.                                                         |
| `EVAL_CASES`          | all                                   | Comma-separated text. A case runs when its id contains one of the entries.                                                                    |
| `EVAL_CONCURRENCY`    | `2`                                   | Runs in progress at the same time.                                                                                                            |
| `EVAL_WORKSPACE_ROOT` | a folder in the system temp directory | Where workspaces are created. It must be outside this repository, because an agent started inside it would read the repository's `AGENTS.md`. |
| `EVAL_REGRADE`        | unset                                 | A results folder from an earlier run. The harness grades the saved files again and calls no agent.                                            |
| `EVAL_CALIBRATE`      | unset                                 | Set to `1` to check the cases themselves. See below.                                                                                          |

To compare a revised skill with the current one, pass the arms as the fourth argument. Use an empty first argument to run every case:

```shell
just test-skills-run "" 3 1 "current=.agents/skills,revised=/path/to/other/.agents/skills"
```

## Cases

The evals of a skill live in `.agents/skills/<skill>/evals/`:

| Entry       | Content                                                                                                                                                                                                      |
| ----------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `cases.ts`  | Every case of the skill: the task, the files of the workspace, the item that is graded, the answer key, the scripted checks, and the judged criteria. [`lib/cases.ts`](./lib/cases.ts) documents the fields. |
| `fixtures/` | The source files that the cases use. Each file is stored once.                                                                                                                                               |
| `rubrics/`  | One prompt per judged criterion.                                                                                                                                                                             |

A case builds its starting state from a fixture with edits: `setup` strips or replaces comments, and `change` alters code and reaches the agent as `CHANGE.diff`. The answer key is a list of edits too, so it shows the comments that a maintainer approved and nothing else. [`lib/edits.ts`](./lib/edits.ts) documents the edits. The agent never sees a key.

The judge receives the rubric, the item before and after the edit, and the context files of the case. It never learns which skill version produced the edit.

A workspace holds the skills that the case names at `.agents/skills/<skill>`, without their `evals` folders, and no `AGENTS.md`. The task names the skill, so an eval tests what a skill says and not whether an agent finds it.

## Calibration

Calibration grades two known answers per case and calls no agent. `just test-skills` runs the scripted checks for free. `just test-skills-judge` also checks that each rubric accepts the key and rejects the fixture, which costs money.

The answer key must pass every criterion. The untouched fixture must fail each criterion listed under `baselineFails` in `cases.ts`. Calibrate after changing a case, a key, or a rubric.

## Reading results

Open the saved JSON reports in the `vitest-evals` report UI:

```shell
just test-skills-report
```

Pass one report file or a quoted report glob to inspect a narrower set:

```shell
just test-skills-report .agents/evals/results/<run-id>/vitest-results.json
```

The report UI shows cases, scores, harness output, and judge runs, and can compare runs. A criterion is a property of one run. With few runs per case, treat a split result as unknown and add runs for that case. Decide what counts as a pass before the run, and inspect the saved source and diff of a failing run before changing a skill because of it.
