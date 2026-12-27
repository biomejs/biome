import { docRange } from "./source";

/** One change to the text of a Rust source file. */
export type Edit =
	/** Replaces `replace`, which must occur exactly once. */
	| { replace: string; with: string }
	/** Replaces the text from `from` up to the next `until`. `until` stays. */
	| { from: string; until: string; with: string }
	/**
	 * Replaces the `///` comment of the item whose line contains `doc`. Each
	 * line of `text` becomes one comment line. An empty `text` removes the
	 * comment.
	 */
	| { doc: string; text: string }
	/** Replaces the part of a rule's `///` comment above `## Examples`. */
	| { intro: string; text: string }
	/**
	 * Inserts a `//` comment above `commentBefore`, which starts at the
	 * beginning of a line, indentation included, and must occur exactly once.
	 */
	| { commentBefore: string; text: string };

function once(source: string, text: string): number {
	const index = source.indexOf(text);
	if (index < 0 || source.indexOf(text, index + 1) >= 0) {
		throw new Error(`expected exactly one occurrence of: ${text.slice(0, 80)}`);
	}
	return index;
}

function indentOf(line: string): string {
	return /^\s*/.exec(line)?.[0] ?? "";
}

function docLines(indent: string, text: string): string[] {
	if (!text) return [];
	return text
		.split("\n")
		.map((line) => (line ? `${indent}/// ${line}` : `${indent}///`));
}

/** Applies `edits` to `source` in order and returns the result. */
export function applyEdits(source: string, edits: Edit[]): string {
	let text = source;
	for (const edit of edits) {
		if ("replace" in edit) {
			const start = once(text, edit.replace);
			text =
				text.slice(0, start) +
				edit.with +
				text.slice(start + edit.replace.length);
		} else if ("from" in edit) {
			const start = once(text, edit.from);
			const end = text.indexOf(edit.until, start + edit.from.length);
			if (end < 0) throw new Error(`no text after: ${edit.from.slice(0, 80)}`);
			text = text.slice(0, start) + edit.with + text.slice(end);
		} else if ("doc" in edit) {
			const lines = text.split("\n");
			const { start, item } = docRange(lines, edit.doc);
			const attributes = lines
				.slice(start, item)
				.filter((line) => line.trim().startsWith("#["));
			const doc = docLines(indentOf(lines[item]), edit.text);
			lines.splice(start, item - start, ...doc, ...attributes);
			text = lines.join("\n");
		} else if ("intro" in edit) {
			const lines = text.split("\n");
			const { start, item } = docRange(lines, edit.intro);
			const examples = lines.findIndex(
				(line, index) =>
					index >= start && index < item && line.trim() === "/// ## Examples",
			);
			if (examples < 0) throw new Error(`no examples section: ${edit.intro}`);
			const doc = docLines(indentOf(lines[examples]), edit.text);
			lines.splice(start, examples - start, ...doc);
			text = lines.join("\n");
		} else {
			const start = once(text, edit.commentBefore);
			const indent = indentOf(edit.commentBefore);
			const comment = edit.text
				.split("\n")
				.map((line) => `${indent}// ${line}\n`)
				.join("");
			text = text.slice(0, start) + comment + text.slice(start);
		}
	}
	return text;
}
