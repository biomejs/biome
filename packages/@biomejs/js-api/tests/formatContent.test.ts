import { afterEach, beforeEach, describe, expect, it } from "vitest";
import type { ProjectKey } from "../../backend-jsonrpc/dist";
import { Biome, Distribution } from "../dist";

describe("Biome WebAssembly formatContent", () => {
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

	it("should format JavaScript content", () => {
		const result = biome.formatContent(projectKey, "function f   () {  }", {
			filePath: "example.js",
		});

		expect(result.content).toEqual("function f() {}\n");
		expect(result.diagnostics).toEqual([]);
	});

	it("should format JSON content", () => {
		const result = biome.formatContent(
			projectKey,
			'{ "lorem": "ipsum", "foo": false, "bar": 23, "lorem": "ipsum", "foo": false, "bar": 23 }',
			{ filePath: "example.json" },
		);

		expect(result.content).toEqual(
			'{\n\t"lorem": "ipsum",\n\t"foo": false,\n\t"bar": 23,\n\t"lorem": "ipsum",\n\t"foo": false,\n\t"bar": 23\n}\n',
		);
		expect(result.diagnostics).toEqual([]);
	});

	it("should not format and have diagnostics", () => {
		const content = "function   () {  }";
		const result = biome.formatContent(projectKey, content, {
			filePath: "example.js",
		});

		expect(result.content).toEqual(content);
		expect(result.diagnostics).toHaveLength(1);
		expect(result.diagnostics[0].description).toContain(
			"expected a name for the function in a function declaration, but found none",
		);
		expect(result.diagnostics).toMatchSnapshot("syntax error");
	});

	it("should format content in debug mode", () => {
		const result = biome.formatContent(projectKey, "function f() {}", {
			filePath: "example.js",
			debug: true,
		});

		expect(result.content).toEqual("function f() {}\n");
		expect(result.diagnostics).toEqual([]);
		expect(result.ir).toMatchInlineSnapshot(
			`"["function f", group(["()"]), " {}", hard_line_break]"`,
		);
	});

	it("should not format content with range", () => {
		const result = biome.formatContent(
			projectKey,
			"let a   ; function g () {  }",
			{ filePath: "file.js", range: [20, 25] },
		);

		expect(result.content).toEqual("function g() {}");
		expect(result.diagnostics).toEqual([]);
	});

	it("should not format content with range in debug mode", () => {
		const result = biome.formatContent(
			projectKey,
			"let a   ; function g () {  }",
			{
				filePath: "file.js",
				range: [20, 25],
				debug: true,
			},
		);

		expect(result.content).toEqual("function g() {}");
		expect(result.diagnostics).toEqual([]);
		expect(result.ir).toMatchInlineSnapshot(
			`
			"[
			  group(["let a"]),
			  ";",
			  hard_line_break,
			  "function g",
			  group(["()"]),
			  " {}",
			  hard_line_break
			]"
		`,
		);
	});

	it("should format content with custom configuration (8 spaces, single quotes, preserve quotes)", () => {
		const content = `function   f() { return { "foo": 'bar' }  }`;
		const formatted = `function f() {
        return { 'foo': 'bar' };
}
`;

		biome.applyConfiguration(projectKey, {
			formatter: {
				indentStyle: "space",
				indentWidth: 8,
			},
			javascript: {
				formatter: {
					quoteStyle: "single",
					quoteProperties: "preserve",
				},
			},
		});

		const result = biome.formatContent(projectKey, content, {
			filePath: "example.js",
		});

		expect(result.content).toEqual(formatted);
	});

	it("should format content with custom configuration (8 spaces, jsx single quotes, preserve quotes)", () => {
		const content = `<div bar="foo" baz={"foo"} />`;
		const formatted = `<div bar='foo' baz={"foo"} />;
`;

		biome.applyConfiguration(projectKey, {
			formatter: {
				indentStyle: "space",
				indentWidth: 8,
			},
			javascript: {
				formatter: {
					jsxQuoteStyle: "single",
					quoteProperties: "preserve",
				},
			},
		});

		const result = biome.formatContent(projectKey, content, {
			filePath: "example.js",
		});

		expect(result.content).toEqual(formatted);
	});

	describe("disabled formatter", () => {
		const content = "function f   () {  }";

		it("should return the content unchanged when the formatter is disabled", () => {
			biome.applyConfiguration(projectKey, { formatter: { enabled: false } });

			const result = biome.formatContent(projectKey, content, {
				filePath: "example.js",
			});

			expect(result).toEqual({ content, diagnostics: [] });
		});

		it("should not format a range when the formatter is disabled", () => {
			biome.applyConfiguration(projectKey, { formatter: { enabled: false } });

			const result = biome.formatContent(projectKey, content, {
				filePath: "example.js",
				range: [0, content.length],
			});

			expect(result).toEqual({ content, diagnostics: [] });
		});

		it("should return an empty IR in debug mode when the formatter is disabled", () => {
			biome.applyConfiguration(projectKey, { formatter: { enabled: false } });

			const result = biome.formatContent(projectKey, content, {
				filePath: "example.js",
				debug: true,
			});

			expect(result).toEqual({ content, diagnostics: [], ir: "" });
		});

		it("should disable only the language whose formatter is disabled", () => {
			biome.applyConfiguration(projectKey, {
				json: { formatter: { enabled: false } },
			});

			const json = '{ "lorem":   "ipsum" }';
			const jsonResult = biome.formatContent(projectKey, json, {
				filePath: "example.json",
			});
			const jsResult = biome.formatContent(projectKey, content, {
				filePath: "example.js",
			});

			expect(jsonResult.content).toEqual(json);
			expect(jsResult.content).toEqual("function f() {}\n");
		});

		it("should format a language that is enabled while the formatter is disabled", () => {
			biome.applyConfiguration(projectKey, {
				formatter: { enabled: false },
				javascript: { formatter: { enabled: true } },
			});

			const result = biome.formatContent(projectKey, content, {
				filePath: "example.js",
			});

			expect(result.content).toEqual("function f() {}\n");
		});

		it("should format HTML only when its formatter is enabled", () => {
			const html = "<p   >lorem</p>";

			const defaultResult = biome.formatContent(projectKey, html, {
				filePath: "example.html",
			});
			biome.applyConfiguration(projectKey, {
				html: { formatter: { enabled: true } },
			});
			const enabledResult = biome.formatContent(projectKey, html, {
				filePath: "example.html",
			});

			expect(defaultResult.content).toEqual(html);
			expect(enabledResult.content).toEqual("<p>lorem</p>\n");
		});

		it("should not format protected files", () => {
			const json = '{ "lorem":   "ipsum" }';

			const result = biome.formatContent(projectKey, json, {
				filePath: "package-lock.json",
			});

			expect(result).toEqual({ content: json, diagnostics: [] });
		});

		it("should still throw for unsupported files", () => {
			biome.applyConfiguration(projectKey, { formatter: { enabled: false } });

			expect(() =>
				biome.formatContent(projectKey, "lorem", {
					filePath: "example.unknown",
				}),
			).toThrow();
		});

		it("should respect overrides that disable the formatter", () => {
			biome.applyConfiguration(projectKey, {
				overrides: [
					{ includes: ["**/*.gen.js"], formatter: { enabled: false } },
				],
			});

			const generated = biome.formatContent(projectKey, content, {
				filePath: "example.gen.js",
			});
			const other = biome.formatContent(projectKey, content, {
				filePath: "example.js",
			});

			expect(generated.content).toEqual(content);
			expect(other.content).toEqual("function f() {}\n");
		});
	});
});
