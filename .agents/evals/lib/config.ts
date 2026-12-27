import path from "node:path";

export interface Arm {
	name: string;
	skillsDir: string;
}

function positiveInteger(
	name: string,
	value: string | undefined,
	fallback: number,
): number {
	const parsed = value === undefined ? fallback : Number(value);
	if (!Number.isSafeInteger(parsed) || parsed <= 0) {
		throw new Error(`${name} must be a positive integer`);
	}
	return parsed;
}

export function parseRuns(value: string | undefined): number {
	return positiveInteger("EVAL_RUNS", value, 3);
}

export function parseVotes(value: string | undefined): number {
	const votes = positiveInteger("EVAL_JUDGE_VOTES", value, 1);
	if (votes % 2 === 0) {
		throw new Error("EVAL_JUDGE_VOTES must be odd so a vote cannot tie");
	}
	return votes;
}

/** Parses `name=path,name=path`. Each path is a folder of skills to test. */
export function parseArms(value: string | undefined, repoRoot: string): Arm[] {
	if (!value) {
		return [
			{ name: "current", skillsDir: path.join(repoRoot, ".agents/skills") },
		];
	}
	const names = new Set<string>();
	return value.split(",").map((entry) => {
		const separator = entry.indexOf("=");
		if (separator < 1) {
			throw new Error(`invalid EVAL_ARMS entry: ${entry}`);
		}
		const name = entry.slice(0, separator);
		const dir = entry.slice(separator + 1);
		if (!/^[\w.-]+$/.test(name) || name === "." || name === "..") {
			throw new Error(`invalid EVAL_ARMS name: ${name}`);
		}
		if (!dir) {
			throw new Error(`${name}: EVAL_ARMS path is empty`);
		}
		if (names.has(name)) {
			throw new Error(`duplicate EVAL_ARMS name: ${name}`);
		}
		names.add(name);
		return { name, skillsDir: path.resolve(repoRoot, dir) };
	});
}
