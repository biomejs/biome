import path from "node:path";
import type { Edit } from "./edits";

/** Scripted checks. An absent field means the check does not apply to the case. */
export interface Checks {
	/** The file is identical to the starting state once comments are stripped. */
	onlyCommentsChanged?: boolean;
	/** The fenced code blocks of the doc comment are unchanged. */
	codeBlocksUnchanged?: boolean;
	/** The doc comment has at most this many prose lines. */
	maxProseLines?: number;
	/** The doc comment has at least this many prose lines. */
	minProseLines?: number;
	/** The prose of the doc comment has at most this many words. */
	maxWords?: number;
	/** The prose above `## Examples` has at most this many words. */
	maxIntroWords?: number;
	/** The item holds fewer comment lines than at the start. Needs `hasBody`. */
	commentLinesGoDown?: boolean;
	/** Each string appears in the doc comment. */
	docMustContain?: string[];
	/** No string appears in the doc comment. */
	docMustNotContain?: string[];
	/** No string appears in the doc comment or in the comments of the body. */
	commentsMustNotContain?: string[];
	/** The doc comment has the layout that rule documentation requires. */
	ruleDocStructure?: boolean;
}

export interface JudgeSpec {
	/** Names the criterion in reports. */
	id: string;
	/** Rubric file, relative to the `evals` folder of the skill. */
	rubric: string;
}

/** One case, as the `evals/cases.ts` of a skill declares it. */
export interface CaseDefinition {
	id: string;
	description: string;
	/** Skill folders copied into the workspace under `.agents/skills`. */
	skills: string[];
	/** The task given to the agent, written to `TASK.md` in the workspace. */
	task: string;
	/** Workspace path of each file, mapped to its source in `fixtures/`. */
	files: Record<string, string>;
	/** The workspace file that the agent edits and that is graded. */
	file: string;
	/** Text that identifies the line of the documented item. */
	anchor: string;
	/** True when the item is a function whose body holds comments to grade. */
	hasBody?: boolean;
	/** Other workspace files that the judge receives. */
	context?: string[];
	/** Edits that turn the fixture into the starting state. */
	setup?: Edit[];
	/**
	 * A code change made after `setup`. The workspace receives its diff as
	 * `CHANGE.diff`, and the comments are left as `setup` wrote them.
	 */
	change?: Edit[];
	/**
	 * The answer key: edits that turn the starting state into comments that a
	 * maintainer approved. `"fixture"` means the fixture before `setup`.
	 */
	key: Edit[] | "fixture";
	checks: Checks;
	judges?: JudgeSpec[];
	/** Criteria that the starting state must fail during calibration. */
	baselineFails?: string[];
}

type Optional =
	| "hasBody"
	| "context"
	| "setup"
	| "change"
	| "judges"
	| "baselineFails";

/** A case with its optional fields filled in. */
export interface EvalCase
	extends Omit<CaseDefinition, Optional>,
		Required<Pick<CaseDefinition, Optional>> {
	/** Folder that holds the cases, fixtures, and rubrics of one skill. */
	evalsDir: string;
}

const modules = import.meta.glob<{ default: CaseDefinition[] }>(
	"../../skills/*/evals/cases.ts",
	{ eager: true },
);

export function normalizeCase(
	definition: CaseDefinition,
	skill: string,
	evalsDir: string,
): EvalCase {
	const id = `${skill}/${definition.id}`;
	if (definition.checks.commentLinesGoDown && !definition.hasBody) {
		throw new Error(`${id}: commentLinesGoDown requires hasBody`);
	}
	return {
		hasBody: false,
		context: [],
		setup: [],
		change: [],
		judges: [],
		baselineFails: [],
		...definition,
		id,
		evalsDir,
	};
}

/** Loads the cases of every skill. A case id is `<skill>/<id>`. */
export function loadCases(): EvalCase[] {
	return Object.entries(modules).flatMap(([file, module]) => {
		const evalsDir = path.resolve(import.meta.dirname, path.dirname(file));
		const skill = path.basename(path.dirname(evalsDir));
		return module.default.map((definition) =>
			normalizeCase(definition, skill, evalsDir),
		);
	});
}
