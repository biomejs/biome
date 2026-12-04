// Text measurements on Rust source. They read comments and never parse Rust,
// so they work on excerpts that do not compile.

/** Removes comments from Rust source, then blank lines and trailing whitespace. */
export function stripComments(source: string): string {
	let out = "";
	let i = 0;
	while (i < source.length) {
		const char = source[i];
		const next = source[i + 1];
		if (char === "/" && next === "/") {
			while (i < source.length && source[i] !== "\n") i++;
			continue;
		}
		if (char === "/" && next === "*") {
			// Rust block comments nest.
			let depth = 1;
			i += 2;
			while (i < source.length && depth > 0) {
				if (source[i] === "/" && source[i + 1] === "*") {
					depth++;
					i += 2;
				} else if (source[i] === "*" && source[i + 1] === "/") {
					depth--;
					i += 2;
				} else {
					i++;
				}
			}
			continue;
		}
		const previous = source[i - 1] ?? "";
		if (char === "r" && !/[A-Za-z0-9_]/.test(previous)) {
			const raw = /^r(#*)"/.exec(source.slice(i, i + 20));
			if (raw) {
				const close = `"${raw[1]}`;
				const end = source.indexOf(close, i + raw[0].length);
				const stop = end < 0 ? source.length : end + close.length;
				out += source.slice(i, stop);
				i = stop;
				continue;
			}
		}
		if (char === '"') {
			out += char;
			i++;
			while (i < source.length) {
				if (source[i] === "\\") {
					out += source[i] + (source[i + 1] ?? "");
					i += 2;
					continue;
				}
				out += source[i];
				if (source[i] === '"') {
					i++;
					break;
				}
				i++;
			}
			continue;
		}
		if (char === "'") {
			// A char literal such as `'"'` must not open a string. A lifetime
			// such as `'a` has no closing quote, so it does not match.
			const literal = /^'(\\[^']+|[^'\\])'/.exec(source.slice(i, i + 12));
			if (literal) {
				out += literal[0];
				i += literal[0].length;
				continue;
			}
		}
		out += char;
		i++;
	}
	return out
		.split("\n")
		.map((line) => line.trimEnd())
		.filter((line) => line.length > 0)
		.join("\n");
}

function anchorLine(lines: string[], anchor: string): number {
	const index = lines.findIndex((line) => line.includes(anchor));
	if (index < 0) throw new Error(`anchor not found: ${anchor}`);
	return index;
}

function docStart(lines: string[], item: number): number {
	let start = item;
	while (start > 0 && /^\s*(\/\/\/|#\[)/.test(lines[start - 1])) start--;
	return start;
}

/**
 * Returns the line of the item that contains `anchor`, and the first line of
 * the `///` comment and attributes directly above it.
 */
export function docRange(
	lines: string[],
	anchor: string,
): { start: number; item: number } {
	const item = anchorLine(lines, anchor);
	return { start: docStart(lines, item), item };
}

/**
 * Returns the text of the `///` comment directly above the line that contains
 * `anchor`, without the `///` markers. Attributes between the comment and the
 * item are skipped.
 */
export function docAbove(source: string, anchor: string): string[] {
	const lines = source.split("\n");
	const item = anchorLine(lines, anchor);
	return lines
		.slice(docStart(lines, item), item)
		.map((line) => line.trim())
		.filter((line) => line.startsWith("///"))
		.map((line) => line.slice(3).replace(/^ /, ""));
}

/**
 * Returns the item at `anchor` with its doc comment. With `hasBody`, the item
 * runs to the closing brace at the indentation of the anchor line, which holds
 * for code formatted by rustfmt. Without it, the item is the anchor line.
 */
export function itemRegion(
	source: string,
	anchor: string,
	hasBody: boolean,
): string {
	const lines = source.split("\n");
	const item = anchorLine(lines, anchor);
	let end = item;
	if (hasBody) {
		const indent = /^\s*/.exec(lines[item])?.[0] ?? "";
		while (end < lines.length - 1 && lines[end] !== `${indent}}`) end++;
	}
	return lines.slice(docStart(lines, item), end + 1).join("\n");
}

function proseLines(doc: string[]): string[] {
	const prose: string[] = [];
	let fenced = false;
	for (const line of doc) {
		const text = line.trim();
		if (text.startsWith("```")) {
			fenced = !fenced;
			continue;
		}
		if (!fenced && text) prose.push(text);
	}
	return prose;
}

/** Counts doc lines that hold prose: not blank and not inside a code fence. */
export function proseLineCount(doc: string[]): number {
	return proseLines(doc).length;
}

/** Counts the words of the prose lines of a doc comment. */
export function proseWordCount(doc: string[]): number {
	return proseLines(doc).join(" ").split(/\s+/).filter(Boolean).length;
}

/** Returns each fenced code block of a doc comment, fences included. */
export function codeBlocks(doc: string[]): string[] {
	const blocks: string[] = [];
	let current: string[] | undefined;
	for (const line of doc) {
		if (line.trim().startsWith("```")) {
			if (current) {
				blocks.push([...current, line].join("\n"));
				current = undefined;
			} else {
				current = [line];
			}
		} else if (current) {
			current.push(line);
		}
	}
	return blocks;
}

/** Returns the text of every comment in `region`, one entry per line. */
export function commentLines(region: string): string[] {
	return region
		.split("\n")
		.filter(
			(line) => line.trim() !== "" && stripComments(line) !== line.trimEnd(),
		)
		.map((line) => line.slice(line.indexOf("//")).trim());
}

/**
 * Checks the layout that the rule documentation generator requires: a first
 * paragraph of one line, an `## Examples` section, and `### Invalid` before
 * `### Valid`.
 */
export function ruleDocStructureProblems(doc: string[]): string[] {
	const problems: string[] = [];
	const first = doc[0]?.trim() ?? "";
	if (!first || first.startsWith("#")) {
		problems.push("the doc does not start with a summary");
	}
	if (doc[1]?.trim()) problems.push("the first paragraph spans several lines");
	const heading = (text: string) =>
		doc.findIndex((line) => line.trim() === text);
	const examples = heading("## Examples");
	const invalid = heading("### Invalid");
	const valid = heading("### Valid");
	if (examples < 0) problems.push("no `## Examples` section");
	if (invalid < 0) problems.push("no `### Invalid` section");
	if (valid < 0) problems.push("no `### Valid` section");
	if (invalid >= 0 && valid >= 0 && invalid > valid) {
		problems.push("`### Valid` comes before `### Invalid`");
	}
	return problems;
}
