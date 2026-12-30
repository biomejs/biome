import type {
	BiomePath,
	FeatureKind,
	FixFileMode,
	Module,
	OpenProjectResult,
	PatternId,
	ProjectKey,
	RuleCategories,
	SearchLanguage,
	Workspace,
} from "./wasm";
import { tryCatchWrapper, WasmError } from "./wasm";

export type { PatternId, SearchLanguage };

/**
 * Check if a code point is a UTF-16 high surrogate (U+D800-U+DBFF).
 */
function isHighSurrogate(code: number): boolean {
	return code >= 0xd800 && code <= 0xdbff;
}

/**
 * Check if a code point is a UTF-16 low surrogate (U+DC00-U+DFFF).
 */
function isLowSurrogate(code: number): boolean {
	return code >= 0xdc00 && code <= 0xdfff;
}

/**
 * Get the UTF-8 byte length for a code unit at a given index, with lookahead
 * for proper surrogate pair handling.
 *
 * When TextEncoder (used by wasm-bindgen) encounters an unpaired surrogate,
 * it replaces it with U+FFFD (3 bytes). This function handles that case.
 *
 * @param str The string containing the code unit
 * @param index The index of the code unit
 * @returns A tuple of [byteLength, codeUnitsConsumed]
 */
function getUtf8ByteLengthAt(str: string, index: number): [number, number] {
	const code = str.charCodeAt(index);

	// ASCII: 1 byte, 1 code unit
	if (code < 0x80) {
		return [1, 1];
	}

	// 2-byte UTF-8 (U+0080-U+07FF): 2 bytes, 1 code unit
	if (code < 0x800) {
		return [2, 1];
	}

	// High surrogate: check if followed by low surrogate
	if (isHighSurrogate(code)) {
		const nextCode = str.charCodeAt(index + 1);
		if (isLowSurrogate(nextCode)) {
			// Valid surrogate pair: 4 bytes, 2 code units
			return [4, 2];
		}
		// Unpaired high surrogate: replaced with U+FFFD (3 bytes), 1 code unit
		return [3, 1];
	}

	// Unpaired low surrogate: replaced with U+FFFD (3 bytes), 1 code unit
	if (isLowSurrogate(code)) {
		return [3, 1];
	}

	// BMP character (U+0800-U+FFFF, excluding surrogates): 3 bytes, 1 code unit
	return [3, 1];
}

/**
 * Convert a byte-based span to a UTF-16 code unit span.
 *
 * Biome internally uses UTF-8 byte offsets for spans, but JavaScript strings
 * use UTF-16 code units. This function converts a span from byte offsets to
 * code unit offsets, allowing you to use `string.slice(start, end)` correctly
 * with non-ASCII content.
 *
 * @param span A tuple of [startInBytes, endInBytes] from Biome diagnostics
 * @param str The original string that the span refers to
 * @returns A tuple of [startInCodeUnits, endInCodeUnits] for use with string.slice()
 *
 * @example
 * ```ts
 * const content = "/** Franççççais *\/ let a = 123";
 * const result = biome.lintContent(projectKey, content, { filePath: "example.js" });
 *
 * for (const diagnostic of result.diagnostics) {
 *     const [start, end] = spanInBytesToSpanInCodeUnits(
 *         diagnostic.location.span,
 *         content
 *     );
 *     const text = content.slice(start, end);
 *     console.log(text); // Correctly extracts the text
 * }
 * ```
 */
export function spanInBytesToSpanInCodeUnits(
	span: [number, number],
	str: string,
): [number, number] {
	const [startInBytes, endInBytes] = span;
	const spanInCodeUnits: [number, number] = [startInBytes, endInBytes];

	let currCodeUnitIndex = 0;
	let bytePos = 0;

	// Scan through the string, looking for the start of the substring
	while (bytePos < startInBytes && currCodeUnitIndex < str.length) {
		const [byteLength, codeUnitsConsumed] = getUtf8ByteLengthAt(
			str,
			currCodeUnitIndex,
		);
		bytePos += byteLength;
		currCodeUnitIndex += codeUnitsConsumed;
	}

	// We've found the start, we update the start of spanInCodeUnits
	spanInCodeUnits[0] = currCodeUnitIndex;

	// Now scan through the following string to find the end
	while (bytePos < endInBytes && currCodeUnitIndex < str.length) {
		const [byteLength, codeUnitsConsumed] = getUtf8ByteLengthAt(
			str,
			currCodeUnitIndex,
		);
		bytePos += byteLength;
		currCodeUnitIndex += codeUnitsConsumed;
	}

	// We've found the end, we update the end of spanInCodeUnits
	spanInCodeUnits[1] = currCodeUnitIndex;

	return spanInCodeUnits;
}

export interface FormatContentDebugOptions extends FormatContentOptions {
	/**
	 * If `true`, you'll be able to inspect the IR of the formatter
	 */
	debug: boolean;
}

export interface FormatContentOptions {
	/**
	 * A virtual path of the file. You should add the extension, so Biome knows
	 * how to parse the content
	 */
	filePath: string;
	/**
	 * The range where to format the content
	 */
	range?: [number, number];
}

export interface FormatResult<Diagnostic> {
	/**
	 * The new formatted content
	 */
	content: string;
	/**
	 * A series of errors encountered while executing an operation
	 */
	diagnostics: Diagnostic[];
}

export interface FormatDebugResult<Diagnostic>
	extends FormatResult<Diagnostic> {
	/**
	 * The IR emitted by the formatter
	 */
	ir: string;
}

export interface LintContentOptions {
	/**
	 * A virtual path of the file. You should add the extension, so Biome knows
	 * how to parse the content
	 */
	filePath: string;
	fixFileMode?: FixFileMode;
}

export interface LintResult<Diagnostic> {
	content: string;
	diagnostics: Diagnostic[];
}

export interface ParsePatternOptions {
	/**
	 * The language of the pattern's code snippets, unless the pattern declares
	 * its own language
	 */
	defaultLanguage: SearchLanguage;
}

export interface SearchContentOptions {
	/**
	 * A virtual path of the file. You should add the extension, so Biome knows
	 * how to parse the content
	 */
	filePath: string;
	/**
	 * The identifier returned by `parsePattern`
	 */
	patternId: PatternId;
}

export interface SearchResult {
	/**
	 * The `[start, end]` range of each match, as UTF-8 byte offsets into the
	 * content. Convert a range with {@link spanInBytesToSpanInCodeUnits} before
	 * using it with `String.prototype.slice`.
	 */
	matches: [number, number][];
}

function isFormatContentDebug(
	options: FormatContentOptions | FormatContentDebugOptions,
): options is FormatContentDebugOptions {
	return "debug" in options && options.debug !== undefined;
}

export interface PrintDiagnosticsOptions {
	/**
	 * The name of the file to print diagnostics for
	 */
	filePath: string;
	/**
	 * The content of the file the diagnostics were emitted for
	 */
	fileSource: string;
	/**
	 * Whether to print the diagnostics in verbose mode
	 */
	verbose?: boolean;
}

/**
 * List of modules that have been initialized.
 */
const initialized = new WeakSet();

/**
 * The fields of a diagnostic that `applyConfiguration` reads.
 */
interface DiagnosticSummary {
	description?: string;
	severity?: string;
}

export class BiomeCommon<Configuration, Diagnostic> {
	private readonly workspace: Workspace<Configuration, Diagnostic>;

	constructor(private readonly module: Module<Configuration, Diagnostic>) {
		if (!initialized.has(module)) {
			module.main();
			initialized.add(module);
		}

		this.workspace = new module.Workspace();
	}

	/**
	 * Stop this instance of Biome
	 *
	 * After calling `shutdown()` on this object, it should be considered
	 * unusable as calling any method on it will fail
	 */
	shutdown() {
		this.workspace.free();
	}

	/**
	 * Allows to apply a custom configuration.
	 *
	 * It fails when the configuration is incorrect, and the project then
	 * keeps its previous configuration.
	 *
	 * @param projectKey The identifier of the project
	 * @param configuration
	 */
	applyConfiguration(
		projectKey: ProjectKey,
		configuration: Configuration,
	): void {
		const { configurationApplied, diagnostics } = tryCatchWrapper(() =>
			this.workspace.scanProject({
				projectKey,
				configuration: { inline: configuration },
				scanKind: "noScanner",
				watch: false,
				force: false,
			}),
		);
		// An error can leave the configuration in effect, such as a missing
		// ignore file.
		if (configurationApplied) {
			return;
		}
		const errors = diagnostics
			.map((diagnostic) => diagnostic as DiagnosticSummary)
			.filter(
				(diagnostic) =>
					diagnostic.severity === "error" || diagnostic.severity === "fatal",
			);
		throw new WasmError(
			errors.map((diagnostic) => diagnostic.description ?? "").join("\n"),
		);
	}

	/**
	 * Open a possible workspace project folder. Returns the key of said project. Use this key when you want to switch to different projects.
	 *
	 * @param [path]
	 */
	openProject(path?: string): OpenProjectResult {
		return this.workspace.openProject({
			path: path || "",
			openUninitialized: true,
		});
	}

	private withFile<T>(
		projectKey: ProjectKey,
		path: string,
		content: string,
		func: (path: BiomePath) => T,
	): T {
		return tryCatchWrapper(() => {
			this.workspace.openFile({
				projectKey,
				content: { type: "fromClient", content, version: 0 },
				path,
			});

			try {
				return func(path);
			} finally {
				this.workspace.closeFile({
					projectKey,
					path,
				});
			}
		});
	}

	/**
	 * Whether the configuration lets a feature run on a file.
	 *
	 * It returns `true` for the files that Biome doesn't support, because opening
	 * them reports a more specific error. It doesn't check `includes`.
	 */
	private isFeatureEnabled(
		projectKey: ProjectKey,
		path: BiomePath,
		feature: FeatureKind,
	): boolean {
		const { featuresSupported } = tryCatchWrapper(() =>
			this.workspace.fileFeatures({
				projectKey,
				path,
				features: [feature],
				ignoreKind: "path",
				skipIgnoreCheck: true,
			}),
		);
		const support = featuresSupported[feature];
		// Biome never processes protected files, and reports them as protected
		// even when the feature is disabled.
		return support !== "featureNotEnabled" && support !== "protected";
	}

	formatContent(
		projectKey: ProjectKey,
		content: string,
		options: FormatContentOptions,
	): FormatResult<Diagnostic>;
	formatContent(
		projectKey: ProjectKey,
		content: string,
		options: FormatContentDebugOptions,
	): FormatDebugResult<Diagnostic>;

	/**
	 * It formats some content.
	 *
	 * When the formatter is disabled for the file, it returns the content
	 * unchanged and no diagnostics. In debug mode the IR is then empty.
	 *
	 * @param projectKey The identifier of the project
	 * @param content The content to format
	 * @param options Options needed when formatting some content
	 */
	formatContent(
		projectKey: ProjectKey,
		content: string,
		options: FormatContentOptions | FormatContentDebugOptions,
	): FormatResult<Diagnostic> | FormatDebugResult<Diagnostic> {
		if (!this.isFeatureEnabled(projectKey, options.filePath, "format")) {
			const result = { content, diagnostics: [] };
			return isFormatContentDebug(options) ? { ...result, ir: "" } : result;
		}

		return this.withFile(projectKey, options.filePath, content, (path) => {
			let code = content;

			const result = this.workspace.pullDiagnostics({
				projectKey,
				path,
				categories: ["syntax"],
				pullCodeActions: false,
			});

			if (0 === result.errors) {
				if (options.range) {
					const result = this.workspace.formatRange({
						projectKey,
						path,
						range: options.range,
					});
					code = result.code;
				} else {
					const result = this.workspace.formatFile({
						projectKey,
						path,
					});
					code = result.code;
				}

				if (isFormatContentDebug(options)) {
					const ir = this.workspace.getFormatterIr({
						projectKey,
						path,
					});

					return {
						content: code,
						diagnostics: result.diagnostics,
						ir,
					};
				}
			}

			return {
				content: code,
				diagnostics: result.diagnostics,
			};
		});
	}

	/**
	 * Lint the content of a file.
	 *
	 * It also runs the assist actions. When the linter or assist is disabled for
	 * the file, it runs only the other one. When both are disabled, it returns
	 * the content unchanged and no diagnostics.
	 *
	 * @param projectKey The identifier of the project
	 * @param content The content to lint
	 * @param options Options needed when linting some content
	 */
	lintContent(
		projectKey: ProjectKey,
		content: string,
		{ filePath, fixFileMode }: LintContentOptions,
	): LintResult<Diagnostic> {
		const categories: RuleCategories = ["syntax"];
		if (this.isFeatureEnabled(projectKey, filePath, "lint")) {
			categories.push("lint");
		}
		if (this.isFeatureEnabled(projectKey, filePath, "assist")) {
			categories.push("action");
		}
		if (categories.length === 1) {
			return { content, diagnostics: [] };
		}

		const maybeFixedContent = fixFileMode
			? this.withFile(projectKey, filePath, content, (path) => {
					const { code } = this.workspace.fixFile({
						projectKey,
						path,
						fixFileMode: fixFileMode,
						shouldFormat: false,
						ruleCategories: categories,
					});
					return code;
				})
			: content;

		return this.withFile(projectKey, filePath, maybeFixedContent, (path) => {
			const { diagnostics } = this.workspace.pullDiagnostics({
				projectKey,
				path,
				categories,
				pullCodeActions: false,
			});

			return {
				content: maybeFixedContent,
				diagnostics,
			};
		});
	}

	/**
	 * Print a list of diagnostics to an HTML string.
	 *
	 * @param diagnostics The list of diagnostics to print
	 * @param options Options needed for printing the diagnostics
	 */
	printDiagnostics(
		diagnostics: Diagnostic[],
		options: PrintDiagnosticsOptions,
	): string {
		return tryCatchWrapper(() => {
			const printer = new this.module.DiagnosticPrinter(
				options.filePath,
				options.fileSource,
			);

			try {
				for (const diag of diagnostics) {
					if (options.verbose) {
						printer.print_verbose(diag);
					} else {
						printer.print_simple(diag);
					}
				}
				return printer.finish();
			} catch (err) {
				// Only call `free` if the `print` method throws, `finish` will
				// take care of deallocating the printer even if it fails
				printer.free();
				throw err;
			}
		});
	}

	/**
	 * Parse a GritQL pattern for searching code.
	 *
	 * It fails when the pattern is invalid.
	 *
	 * @param pattern The GritQL pattern to parse
	 * @param options Options needed when parsing a pattern
	 * @returns The identifier of the parsed pattern. Pass it to `searchContent`,
	 * and to `dropPattern` once the pattern is no longer needed.
	 */
	parsePattern(
		pattern: string,
		{ defaultLanguage }: ParsePatternOptions,
	): PatternId {
		return tryCatchWrapper(() => {
			const { patternId } = this.workspace.parsePattern({
				pattern,
				defaultLanguage,
			});
			return patternId;
		});
	}

	/**
	 * Search the content of a file for matches of a parsed GritQL pattern.
	 *
	 * @param projectKey The identifier of the project
	 * @param content The content to search
	 * @param options Options needed when searching some content
	 */
	searchContent(
		projectKey: ProjectKey,
		content: string,
		{ filePath, patternId }: SearchContentOptions,
	): SearchResult {
		return this.withFile(projectKey, filePath, content, (path) => {
			const { matches } = this.workspace.searchPattern({
				projectKey,
				path,
				pattern: patternId,
			});
			return { matches };
		});
	}

	/**
	 * Release a pattern parsed by `parsePattern`.
	 *
	 * @param patternId The identifier of the pattern to release
	 */
	dropPattern(patternId: PatternId): void {
		tryCatchWrapper(() => {
			this.workspace.dropPattern({ pattern: patternId });
		});
	}
}
