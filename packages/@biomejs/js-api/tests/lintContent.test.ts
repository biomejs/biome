import { afterEach, beforeEach, describe, expect, it } from "vitest";
import type { ProjectKey } from "../../backend-jsonrpc/dist";
import { Biome, Distribution } from "../dist";

describe("Biome WebAssembly lintContent", () => {
	const inputCode = `
	debugger;
	const b = /   /;
	`;

	let biome: Biome;
	let projectKey: ProjectKey;
	beforeEach(async () => {
		biome = await Biome.create({
			distribution: Distribution.NODE,
		});
		const result = biome.openProject();
		projectKey = result.projectKey;
	});

	afterEach(() => {
		biome.shutdown();
	});

	describe("fixFileMode is undefined/omitted", () => {
		it("should emit diagnostics", () => {
			const result = biome.lintContent(projectKey, inputCode, {
				filePath: "example.js",
			});
			const categories = result.diagnostics.map((d) => d.category);
			expect(categories).toMatchObject([
				"lint/suspicious/noDebugger",
				"lint/complexity/noAdjacentSpacesInRegex",
				"lint/correctness/noUnusedVariables",
			]);
		});
		it("should not fix the code", () => {
			const result = biome.lintContent(projectKey, inputCode, {
				filePath: "example.js",
			});
			expect(result.content).toMatchSnapshot();
		});
	});

	describe("fixFileMode is SafeFixes", () => {
		it("should emit diagnostics", () => {
			const result = biome.lintContent(projectKey, inputCode, {
				filePath: "example.js",
				fixFileMode: "safeFixes",
			});
			const categories = result.diagnostics.map((d) => d.category);
			expect(categories).toMatchObject([
				"lint/suspicious/noDebugger",
				"lint/correctness/noUnusedVariables",
			]);
		});
		it("should fix the SafeFixes only", () => {
			const result = biome.lintContent(projectKey, inputCode, {
				filePath: "example.js",
				fixFileMode: "safeFixes",
			});
			expect(result.content).toMatchSnapshot();
		});
	});

	describe("fixFileMode is SafeAndUnsafeFixes", () => {
		it("should emit diagnostics", () => {
			const result = biome.lintContent(projectKey, inputCode, {
				filePath: "example.js",
				fixFileMode: "safeAndUnsafeFixes",
			});
			expect(result.diagnostics).toHaveLength(0);
		});
		it("should fix the code", () => {
			const result = biome.lintContent(projectKey, inputCode, {
				filePath: "example.js",
				fixFileMode: "safeAndUnsafeFixes",
			});
			expect(result.content).toMatchSnapshot();
		});
	});

	describe("disabled linter", () => {
		const unsortedImports = `import b from "b";
import a from "a";
debugger;
`;
		const getCategories = (result: { diagnostics: { category?: string }[] }) =>
			result.diagnostics.map((d) => d.category);

		it("should not emit lint diagnostics when the linter is disabled", () => {
			biome.applyConfiguration(projectKey, { linter: { enabled: false } });

			const result = biome.lintContent(projectKey, inputCode, {
				filePath: "example.js",
			});

			expect(result).toEqual({ content: inputCode, diagnostics: [] });
		});

		it("should not apply lint fixes when the linter is disabled", () => {
			biome.applyConfiguration(projectKey, { linter: { enabled: false } });

			const result = biome.lintContent(projectKey, inputCode, {
				filePath: "example.js",
				fixFileMode: "safeAndUnsafeFixes",
			});

			expect(result).toEqual({ content: inputCode, diagnostics: [] });
		});

		it("should disable only the language whose linter is disabled", () => {
			biome.applyConfiguration(projectKey, {
				javascript: { linter: { enabled: false } },
			});

			const jsResult = biome.lintContent(projectKey, inputCode, {
				filePath: "example.js",
			});
			const jsonResult = biome.lintContent(projectKey, '{ "a": 1, "a": 2 }', {
				filePath: "example.json",
			});

			expect(jsResult.diagnostics).toEqual([]);
			expect(getCategories(jsonResult)).toEqual([
				"lint/suspicious/noDuplicateObjectKeys",
			]);
		});

		it("should respect overrides that disable the linter", () => {
			biome.applyConfiguration(projectKey, {
				overrides: [{ includes: ["**/*.gen.js"], linter: { enabled: false } }],
			});

			const generated = biome.lintContent(projectKey, inputCode, {
				filePath: "example.gen.js",
			});
			const other = biome.lintContent(projectKey, inputCode, {
				filePath: "example.js",
			});

			expect(generated.diagnostics).toEqual([]);
			expect(getCategories(other)).toContain("lint/suspicious/noDebugger");
		});

		it("should not lint protected files", () => {
			const result = biome.lintContent(projectKey, '{ "a": 1, "a": 2 }', {
				filePath: "package-lock.json",
			});

			expect(result.diagnostics).toEqual([]);
		});

		it("should still run assist actions when only the linter is disabled", () => {
			biome.applyConfiguration(projectKey, { linter: { enabled: false } });

			const result = biome.lintContent(projectKey, unsortedImports, {
				filePath: "example.js",
			});
			const fixed = biome.lintContent(projectKey, unsortedImports, {
				filePath: "example.js",
				fixFileMode: "safeAndUnsafeFixes",
			});

			expect(getCategories(result)).toEqual(["assist/source/organizeImports"]);
			expect(fixed.content).toEqual(`import a from "a";
import b from "b";

debugger;
`);
		});

		it("should still lint when only assist is disabled", () => {
			biome.applyConfiguration(projectKey, { assist: { enabled: false } });

			const categories = getCategories(
				biome.lintContent(projectKey, unsortedImports, {
					filePath: "example.js",
				}),
			);

			expect(categories).toContain("lint/suspicious/noDebugger");
			expect(categories).not.toContain("assist/source/organizeImports");
		});

		it("should return the content unchanged when the linter and assist are disabled", () => {
			biome.applyConfiguration(projectKey, {
				linter: { enabled: false },
				assist: { enabled: false },
			});

			const result = biome.lintContent(projectKey, unsortedImports, {
				filePath: "example.js",
				fixFileMode: "safeAndUnsafeFixes",
			});

			expect(result).toEqual({ content: unsortedImports, diagnostics: [] });
		});
	});
});
