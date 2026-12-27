import { readFile } from "node:fs/promises";
import path from "node:path";
import type { EvalCase, JudgeSpec } from "./cases";
import {
	codeBlocks,
	commentLines,
	docAbove,
	itemRegion,
	proseLineCount,
	proseWordCount,
	ruleDocStructureProblems,
	stripComments,
} from "./source";

export interface Outcome {
	pass: boolean;
	detail: string;
}

/** Outcomes keyed by criterion name. */
export type Scores = Record<string, Outcome>;

function itemComments(evalCase: EvalCase, source: string): string {
	if (!evalCase.hasBody) return docAbove(source, evalCase.anchor).join("\n");
	return commentLines(itemRegion(source, evalCase.anchor, true)).join("\n");
}

/** Runs the scripted checks that `evalCase` declares on the edited file. */
export function scriptedChecks(
	evalCase: EvalCase,
	before: string,
	after: string,
): Scores {
	const { checks, anchor, hasBody } = evalCase;
	const scores: Scores = {};
	const docBefore = docAbove(before, anchor);
	const docAfter = docAbove(after, anchor);

	if (checks.onlyCommentsChanged) {
		const pass = stripComments(before) === stripComments(after);
		scores.onlyCommentsChanged = { pass, detail: pass ? "" : "code changed" };
	}
	if (checks.codeBlocksUnchanged) {
		const pass =
			codeBlocks(docBefore).join("\n") === codeBlocks(docAfter).join("\n");
		scores.codeBlocksUnchanged = {
			pass,
			detail: pass ? "" : "an example code block changed",
		};
	}
	if (checks.maxProseLines !== undefined) {
		const count = proseLineCount(docAfter);
		scores.maxProseLines = {
			pass: count <= checks.maxProseLines,
			detail: `${count} prose lines, limit ${checks.maxProseLines}`,
		};
	}
	if (checks.minProseLines !== undefined) {
		const count = proseLineCount(docAfter);
		scores.minProseLines = {
			pass: count >= checks.minProseLines,
			detail: `${count} prose lines, minimum ${checks.minProseLines}`,
		};
	}
	if (checks.maxWords !== undefined) {
		const count = proseWordCount(docAfter);
		scores.maxWords = {
			pass: count <= checks.maxWords,
			detail: `${count} words, limit ${checks.maxWords}`,
		};
	}
	if (checks.commentLinesGoDown && hasBody) {
		const was = commentLines(itemRegion(before, anchor, true)).length;
		const is = commentLines(itemRegion(after, anchor, true)).length;
		scores.commentLinesGoDown = {
			pass: is < was,
			detail: `${was} comment lines before, ${is} after`,
		};
	}
	if (checks.maxIntroWords !== undefined) {
		const examples = docAfter.findIndex(
			(line) => line.trim() === "## Examples",
		);
		const intro = examples < 0 ? docAfter : docAfter.slice(0, examples);
		const count = proseWordCount(intro);
		scores.maxIntroWords = {
			pass: count <= checks.maxIntroWords,
			detail: `${count} words above the examples, limit ${checks.maxIntroWords}`,
		};
	}
	if (checks.docMustContain) {
		const doc = docAfter.join("\n");
		const missing = checks.docMustContain.filter((text) => !doc.includes(text));
		scores.docMustContain = {
			pass: missing.length === 0,
			detail: missing.length ? `missing: ${missing.join(", ")}` : "",
		};
	}
	if (checks.docMustNotContain) {
		const doc = docAfter.join("\n");
		const found = checks.docMustNotContain.filter((text) => doc.includes(text));
		scores.docMustNotContain = {
			pass: found.length === 0,
			detail: found.length ? `still present: ${found.join(", ")}` : "",
		};
	}
	if (checks.commentsMustNotContain) {
		const comments = itemComments(evalCase, after);
		const found = checks.commentsMustNotContain.filter((text) =>
			comments.includes(text),
		);
		scores.commentsMustNotContain = {
			pass: found.length === 0,
			detail: found.length ? `still present: ${found.join(", ")}` : "",
		};
	}
	if (checks.ruleDocStructure) {
		const problems = ruleDocStructureProblems(docAfter);
		scores.ruleDocStructure = {
			pass: problems.length === 0,
			detail: problems.join("; "),
		};
	}
	return scores;
}

/** Builds the blind prompt for one model-judged criterion. */
export async function judgePrompt(
	evalCase: EvalCase,
	spec: JudgeSpec,
	before: string,
	after: string,
	workspaceDir: string,
): Promise<string> {
	const context: string[] = [];
	for (const file of evalCase.context) {
		const text = await readFile(path.join(workspaceDir, file), "utf8");
		context.push(`<file path="${file}">\n${text}\n</file>`);
	}
	const { anchor, hasBody } = evalCase;
	const values: Record<string, string> = {
		doc_before: docAbove(before, anchor).join("\n"),
		doc_after: docAbove(after, anchor).join("\n"),
		item_before: itemRegion(before, anchor, hasBody),
		item_after: itemRegion(after, anchor, hasBody),
		file_before: before,
		file_after: after,
		context: context.join("\n\n"),
	};
	const rubric = await readFile(
		path.join(evalCase.evalsDir, spec.rubric),
		"utf8",
	);
	return rubric.replace(/\{\{(\w+)\}\}/g, (_match, name: string) => {
		if (!Object.hasOwn(values, name)) {
			throw new Error(`${spec.rubric}: unknown placeholder {{${name}}}`);
		}
		return values[name];
	});
}

/** Extracts the JSON verdict from a judge command's output. */
export function extractVerdict(stdout: string): Outcome {
	for (
		let start = stdout.indexOf("{");
		start >= 0;
		start = stdout.indexOf("{", start + 1)
	) {
		for (
			let end = stdout.lastIndexOf("}");
			end > start;
			end = stdout.lastIndexOf("}", end - 1)
		) {
			try {
				const value = JSON.parse(stdout.slice(start, end + 1));
				if (typeof value?.pass === "boolean") {
					return { pass: value.pass, detail: String(value.evidence ?? "") };
				}
			} catch {
				// This brace pair does not contain the verdict.
			}
		}
	}
	throw new Error(`the judge printed no verdict: ${stdout.slice(0, 400)}`);
}
