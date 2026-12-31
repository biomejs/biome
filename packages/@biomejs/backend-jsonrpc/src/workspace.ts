// Generated file, do not edit by hand, see `xtask/codegen`
import type { Transport } from "./transport";
export interface SupportsFeatureParams {
	features: FeatureName;
	/**
	 * Controls whether the ignore checks also cover the directories that contain the file.
	 */
	ignoreKind: IgnoreKind;
	inlineConfig?: Configuration;
	/**
	 * Features that shouldn't be enabled
	 */
	notRequestedFeatures?: FeatureName;
	path: BiomePath;
	projectKey: ProjectKey;
	skipIgnoreCheck?: boolean;
}
export type FeatureName = FeatureKind[];
/**
 * Selects which paths an ignore check matches against the `files.includes` patterns and the
 * version control ignore files.
 */
export type IgnoreKind = "path" | "ancestors";
/**
 * The configuration contained in `biome.json` or `biome.jsonc`.
 */
export interface Configuration {
	/**
	 * The JSON Schema used to validate the configuration and provide editor completion. Biome
	 * emits a diagnostic when a `biomejs.dev` schema URL specifies a version that differs from the
	 * running CLI version.
	 */
	$schema?: Schema;
	/**
	 * The assist configuration.
	 */
	assist?: AssistConfiguration;
	/**
	 * Configuration specific to CSS.
	 */
	css?: CssConfiguration;
	/**
	 * Extends the current configuration with settings from one or more other Biome configurations.
	 * Use `"//"` in a nested configuration to extend the root configuration at any nesting depth.
	 * Use an array to extend configurations by relative path or installed package specifier.
	 *
	 * Biome merges configurations from left to right. Later configurations take precedence for
	 * single-value options, list entries are combined, and the current file is applied last.
	 */
	extends?: Extends;
	/**
	 * Configures which files Biome can discover and process.
	 */
	files?: FilesConfiguration;
	/**
	 * Configures formatting for selected files.
	 */
	formatter?: FormatterConfiguration;
	/**
	 * Configuration specific to GraphQL.
	 */
	graphql?: GraphqlConfiguration;
	/**
	 * Configuration specific to GritQL.
	 */
	grit?: GritConfiguration;
	/**
	 * Configuration specific to HTML.
	 */
	html?: HtmlConfiguration;
	/**
	 * Configuration specific to JavaScript.
	 */
	javascript?: JsConfiguration;
	/**
	 * Configuration specific to JSON.
	 */
	json?: JsonConfiguration;
	/**
	 * The linter configuration.
	 */
	linter?: LinterConfiguration;
	/**
	 * Configuration specific to Markdown.
	 */
	markdown?: MarkdownConfiguration;
	/**
	 * Configures settings for files selected by each override. When multiple overrides configure
	 * the same single-value setting, the last matching override takes precedence.
	 */
	overrides?: Overrides;
	/**
	 * A list of GritQL plugins to load.
	 */
	plugins?: Plugins;
	/**
	 * Marks whether this file is the root configuration for a Biome project. The root configuration
	 * establishes the project's base settings, while `false` marks a configuration found inside the
	 * project as nested rather than a second project root.
	 *
	 * Defaults to `true`. Biome implicitly treats `root` as `false` when a nested configuration uses
	 * `"extends": "//"`. All other nested configurations must explicitly set `root` to `false`.
	 */
	root?: Bool;
	/**
	 * Configures how Biome recognizes Tailwind class strings.
	 */
	tailwind?: TailwindConfiguration;
	/**
	 * The version control integration configuration.
	 */
	vcs?: VcsConfiguration;
	/**
	 * Configuration specific to YAML.
	 */
	yaml?: YamlConfiguration;
}
export type BiomePath = string;
export type ProjectKey = number;
export type FeatureKind =
	"format" | "lint" | "search" | "assist" | "debug" | "htmlFullSupport";
export type Schema = string;
export interface AssistConfiguration {
	/**
	 * The assist-action configuration.
	 */
	actions?: Actions;
	/**
	 * Enables configured assist actions in the CLI and editor integrations. Defaults to `true`.
	 */
	enabled?: Bool;
	/**
	 * A list of glob patterns selecting files on which assist actions can run. If omitted, all files
	 * selected by `files.includes` remain eligible for assist actions. An empty list selects no
	 * files. This option can only narrow the files selected by `files.includes`.
	 */
	includes?: NormalizedGlob[];
}
/**
 * Options applied to CSS and languages that extend it.
 *
 * Language-specific settings take precedence over corresponding global settings. Global settings
 * apply when their language-specific counterparts are omitted, unless stated otherwise.
 */
export interface CssConfiguration {
	/**
	 * CSS assist options.
	 */
	assist?: CssAssistConfiguration;
	/**
	 * CSS formatter options.
	 */
	formatter?: CssFormatterConfiguration;
	/**
	 * Reserved for future CSS analyzer support. This option currently has no effect.
	 */
	globals?: string[];
	/**
	 * CSS linter options.
	 */
	linter?: CssLinterConfiguration;
	/**
	 * CSS parsing options.
	 */
	parser?: CssParserConfiguration;
}
/**
 * Extends the current configuration with settings from other Biome configurations. `//` extends the root configuration from any nesting depth. A list extends configurations by relative path or installed package specifier. Biome merges list entries from left to right: later configurations take precedence for single-value options, list entries are combined, and the current configuration is applied last.
 */
export type Extends = string[] | "//";
/**
 * The file handling configuration.
 */
export interface FilesConfiguration {
	/**
	 * **Deprecated:** Please use _force-ignore syntax_ in `files.includes`
	 * instead: <https://biomejs.dev/reference/configuration/#filesincludes>
	 *
	 * File or directory names that the scanner ignores unconditionally while crawling. Each value
	 * matches a complete path component, not a glob. Ignored files are not added to the module graph,
	 * so types are not inferred from them.
	 */
	experimentalScannerIgnores?: string[];
	/**
	 * Prevents Biome from emitting diagnostics for unrecognized file types. Defaults to `false`.
	 */
	ignoreUnknown?: Bool;
	/**
	 * A list of glob patterns selecting which files and directories Biome can process. If omitted,
	 * this option does not further restrict the supported files Biome can process. An empty list
	 * selects no files. Biome ignores files under `node_modules` even when they match a pattern.
	 *
	 * The scanner uses these patterns and, when enabled, VCS ignore files while discovering nested
	 * configuration and ignore files. When enabled rules use the `project` or `types` domains, it
	 * also indexes source files and project dependencies. It may still discover required metadata or
	 * index excluded source files needed for analysis. A pattern beginning with `!!` prevents the
	 * scanner from indexing matching paths. Patterns are evaluated in order, and a pattern beginning
	 * with `!` excludes matches.
	 */
	includes?: NormalizedGlob[];
	/**
	 * The maximum source-file size in bytes. Biome skips larger files and emits a warning
	 * diagnostic. Defaults to `1 MiB`.
	 */
	maxSize?: MaxSize;
}
/**
 * Configures formatting for selected files.
 */
export interface FormatterConfiguration {
	/**
	 * The attribute position style in HTML-like languages. Defaults to `auto`.
	 */
	attributePosition?: AttributePosition;
	/**
	 * Controls the placement of the closing bracket for multiline HTML and JSX opening tags. Biome
	 * places the bracket at the end of the last attribute line when enabled and on its own line when
	 * disabled. This also affects self-closing HTML elements, but self-closing JSX elements are
	 * unaffected. Defaults to `false`.
	 */
	bracketSameLine?: BracketSameLine;
	/**
	 * Controls spaces inside braces in supported single-line structures. The affected structures
	 * vary by language. Defaults to `true`.
	 */
	bracketSpacing?: BracketSpacing;
	/**
	 * Controls spaces immediately inside supported delimiters when their content fits on one line.
	 * It doesn't add spaces before opening delimiters or inside empty delimiters.
	 *
	 * The affected delimiters vary by language. Defaults to `false`.
	 */
	delimiterSpacing?: DelimiterSpacing;
	/**
	 * Enables or disables the formatter. Defaults to `true`.
	 */
	enabled?: Bool;
	/**
	 * Controls whether arrays and objects are formatted on one line or multiple lines.
	 *
	 * `auto` formats objects on multiple lines if the first property has a newline, and arrays on
	 * one line if they fit.
	 *
	 * `always` formats arrays and objects on multiple lines.
	 *
	 * `never` formats arrays and objects on one line if they fit.
	 *
	 * Defaults to `auto`.
	 *
	 * When formatting `package.json`, Biome uses `always` unless configured otherwise.
	 */
	expand?: Expand;
	/**
	 * Allows formatting files that contain syntax errors when set to `true`. Defaults to `false`.
	 */
	formatWithErrors?: Bool;
	/**
	 * A list of glob patterns selecting files to format. If omitted, all files selected by
	 * `files.includes` remain eligible for formatting. An empty list selects no files. This option
	 * can only narrow the files selected by `files.includes`.
	 */
	includes?: NormalizedGlob[];
	/**
	 * Uses tabs or spaces for indentation. Defaults to `tab`.
	 */
	indentStyle?: IndentStyle;
	/**
	 * Sets the indentation width. With space indentation, this is the number of spaces emitted per
	 * indentation level. With tab indentation, Biome emits one tab per level and uses this value as
	 * the tab's display width when calculating line length. Accepted values are `0` through `24`.
	 * Defaults to `2`.
	 */
	indentWidth?: IndentWidth;
	/**
	 * Selects the line ending. `auto` uses the platform convention. Defaults to `lf`.
	 */
	lineEnding?: LineEnding;
	/**
	 * Sets the preferred maximum line width used when deciding where to wrap code. Some content,
	 * such as long unbreakable strings, may still exceed this width. Accepted values are `1` through
	 * `320`. Defaults to `80`.
	 */
	lineWidth?: LineWidth;
	/**
	 * Whether to add a trailing newline at the end of the file. Defaults to `true`. Disabling
	 * this option can cause compatibility problems with other tools.
	 */
	trailingNewline?: TrailingNewline;
	/**
	 * Controls whether Biome loads formatter settings from an `.editorconfig` file. Biome reads
	 * `indent_style`, `indent_size`, `end_of_line`, and `insert_final_newline`. Settings in
	 * `biome.json` or `biome.jsonc` take precedence. Biome loads only one `.editorconfig`. Nested
	 * cascading configurations and the EditorConfig `root` property are not supported. Defaults to
	 * `false`.
	 */
	useEditorconfig?: Bool;
}
/**
 * Options applied to GraphQL files.
 *
 * Language-specific settings take precedence over corresponding global settings. Global settings
 * apply when their language-specific counterparts are omitted, unless stated otherwise.
 */
export interface GraphqlConfiguration {
	/**
	 * GraphQL assist options.
	 */
	assist?: GraphqlAssistConfiguration;
	/**
	 * GraphQL formatter options.
	 */
	formatter?: GraphqlFormatterConfiguration;
	/**
	 * GraphQL linter options.
	 */
	linter?: GraphqlLinterConfiguration;
}
/**
 * Options applied to GritQL files.
 *
 * Language-specific settings take precedence over corresponding global settings. Global settings
 * apply when their language-specific counterparts are omitted, unless stated otherwise.
 */
export interface GritConfiguration {
	/**
	 * GritQL assist options.
	 */
	assist?: GritAssistConfiguration;
	/**
	 * GritQL formatter options.
	 */
	formatter?: GritFormatterConfiguration;
	/**
	 * GritQL linter options.
	 */
	linter?: GritLinterConfiguration;
}
/**
 * Options applied to HTML and languages that extend it.
 *
 * Full HTML support and the HTML formatter are experimental. Biome aims to minimize breaking
 * changes, but bug fixes and new features may change formatting output or diagnostics.
 *
 * Language-specific settings take precedence over corresponding global settings. Global settings
 * apply when their language-specific counterparts are omitted, unless stated otherwise.
 */
export interface HtmlConfiguration {
	/**
	 * HTML assist options.
	 */
	assist?: HtmlAssistConfiguration;
	/**
	 * Enables Biome's experimental full support for `.html`, `.vue`, `.svelte`, and `.astro` files.
	 * In this mode, Biome parses the complete document and can analyze or format its markup and
	 * supported embedded languages.
	 *
	 * When disabled, `.vue`, `.svelte`, and `.astro` files use legacy handling, which extracts their
	 * JavaScript or TypeScript portions and leaves the rest unchanged. This option selects how
	 * these files are processed. It does not enable the HTML formatter. Set
	 * `html.formatter.enabled` to `true` to format complete HTML, Vue, Svelte, and Astro files.
	 * Defaults to `false`.
	 */
	experimentalFullSupportEnabled?: Bool;
	/**
	 * HTML formatter options.
	 */
	formatter?: HtmlFormatterConfiguration;
	/**
	 * HTML linter options.
	 */
	linter?: HtmlLinterConfiguration;
	/**
	 * HTML parsing options.
	 */
	parser?: HtmlParserConfiguration;
}
/**
 * Options applied to JavaScript, TypeScript, JSX, TSX, and supported languages that embed
 * JavaScript.
 *
 * Language-specific settings take precedence over corresponding global settings. Global settings
 * apply when their language-specific counterparts are omitted, unless stated otherwise.
 */
export interface JsConfiguration {
	/**
	 * JavaScript assist options.
	 */
	assist?: JsAssistConfiguration;
	/**
	 * Enables experimental parsing, formatting, linting, diagnostics, and fixes for CSS and
	 * GraphQL snippets embedded in JavaScript and TypeScript template literals.
	 *
	 * Biome recognizes CSS in `css` and `styled` templates and GraphQL in `gql` and `graphql`
	 * templates or calls. Templates containing interpolations are not currently supported.
	 * Defaults to `false`.
	 */
	experimentalEmbeddedSnippetsEnabled?: Bool;
	/**
	 * JavaScript formatter options.
	 */
	formatter?: JsFormatterConfiguration;
	/**
	 * A list of additional names that Biome's JavaScript linter treats as predefined global
	 * bindings.
	 *
	 * Use this for globals supplied by a runtime, framework, or external script that are not
	 * declared in the source file.
	 */
	globals?: string[];
	/**
	 * Configures how the analyzer accounts for imports used by JSX. This option does not transform
	 * JSX or select a runtime for a build tool. Defaults to `transparent`.
	 */
	jsxRuntime?: JsxRuntime;
	/**
	 * JavaScript linter options.
	 */
	linter?: JsLinterConfiguration;
	/**
	 * JavaScript parser options.
	 */
	parser?: JsParserConfiguration;
	/**
	 * JavaScript module and dependency resolver options.
	 */
	resolver?: JsResolverConfiguration;
}
/**
 * Options applied to JSON, JSONC, and recognized JSON-based configuration files.
 *
 * Language-specific settings take precedence over corresponding global settings. Global settings
 * apply when their language-specific counterparts are omitted, unless stated otherwise.
 */
export interface JsonConfiguration {
	/**
	 * Assist options
	 */
	assist?: JsonAssistConfiguration;
	/**
	 * Formatting options
	 */
	formatter?: JsonFormatterConfiguration;
	/**
	 * Linting options
	 */
	linter?: JsonLinterConfiguration;
	/**
	 * Parsing options
	 */
	parser?: JsonParserConfiguration;
}
export interface LinterConfiguration {
	/**
	 * Configures rules associated with a framework, library, project-wide analysis, or type
	 * analysis. Keys are domain names and values are `all`, `recommended`, or `none`.
	 * Enabling rules from the `project` or `types` domains activates project and dependency
	 * scanning. The `types` domain also enables type-aware resolution.
	 */
	domains?: RuleDomains;
	/**
	 * Enables or disables the linter. Defaults to `true`.
	 */
	enabled?: Bool;
	/**
	 * A list of glob patterns selecting files to lint. If omitted, all files selected by
	 * `files.includes` remain eligible for linting. An empty list selects no files. This option can
	 * only narrow the files selected by `files.includes`.
	 */
	includes?: NormalizedGlob[];
	/**
	 * The lint-rule configuration.
	 */
	rules?: Rules;
}
/**
 * Options applied to Markdown files
 */
export interface MarkdownConfiguration {
	/**
	 * Runs the linter and assist actions on the code inside fenced code blocks, frontmatter, and
	 * HTML blocks, with the rules and actions of the code's language. Defaults to `false`.
	 */
	analyzeEmbeds?: Bool;
	/**
	 * Formatter options
	 */
	formatter?: MarkdownFormatterConfiguration;
	/**
	 * Linter options
	 */
	linter?: MarkdownLinterConfiguration;
	/**
	 * Parsing options
	 */
	parser?: MarkdownParserConfiguration;
}
/**
 * Configures settings for files selected by each override. When multiple overrides configure the
 * same single-value setting, the last matching override takes precedence.
 */
export type Overrides = OverridePattern[];
export type Plugins = PluginConfiguration[];
export type Bool = boolean;
/**
 * Tells Biome where your code lists Tailwind CSS classes, so the Tailwind
 * lint rules know which strings to check.
 */
export interface TailwindConfiguration {
	/**
	 * Attributes whose values are Tailwind classes, such as `class` in
	 * `<div class="px-2 py-2">`.
	 *
	 * Defaults to `class` and `className`. In HTML, they are case-insensitive.
	 */
	attributes?: string[];
	/**
	 * Functions that combine Tailwind classes, such as `clsx` and `cn`.
	 *
	 * Biome checks every string passed to these functions, like both strings
	 * in `cn("px-2", "py-2")`. When an object is passed, Biome checks its
	 * keys: in `cn({ "px-2": isActive })`, it checks `"px-2"`.
	 *
	 * Properties of these functions are checked too, so listing `tw` also
	 * covers `` tw.div`px-2` `` and `tw.div("px-2")`.
	 *
	 * Defaults to `clsx`, `tw`, `twMerge`, `twJoin`, `cn`, `cc`, `cnb`, and
	 * `ctl`.
	 */
	mergeFunctions?: string[];
	/**
	 * The CSS file that holds your Tailwind CSS configuration, such as
	 * `"./src/app.css"`. A relative path starts from the folder of the Biome
	 * configuration file.
	 *
	 * Biome reads the `@theme`, `@utility`, and `@custom-variant` rules in
	 * this file and in the files it imports with `@import`, so that the
	 * Tailwind rules know your theme values, utilities, and variants.
	 *
	 * Setting this option also turns on `css.parser.tailwindDirectives`,
	 * unless you set that option yourself.
	 */
	stylesheet?: string;
	/**
	 * Functions that describe a component's styles with an object, such as
	 * `cva` and `tv`.
	 *
	 * Biome checks every string passed directly to these functions. In an
	 * object passed to them, Biome checks the classes under these properties:
	 *
	 * - `base`, `class`, and `className`: classes that always apply.
	 * - `variants`: classes for each version of the component, such as each
	 *   button size.
	 * - `slots`: classes for each part of the component, such as its icon.
	 * - `compoundVariants` and `compoundSlots`: only the `class` and
	 *   `className` of each entry.
	 *
	 * Other properties, such as `defaultVariants`, hold names rather than
	 * classes, so Biome skips them. For example, Biome checks `"rounded"`,
	 * `"px-2"`, and `"px-4"` here, but not `"small"`:
	 *
	 * ```js
	 * cva("rounded", {
	 *     variants: {
	 *         size: { small: "px-2", large: "px-4" },
	 *     },
	 *     defaultVariants: { size: "small" },
	 * });
	 * ```
	 *
	 * Defaults to `cva` and `tv`.
	 */
	variantFunctions?: string[];
}
/**
 * Configures how Biome integrates with a version control system.
 */
export interface VcsConfiguration {
	/**
	 * Selects the version-control client. Currently, only `git` is supported.
	 */
	clientKind?: VcsClientKind;
	/**
	 * Sets the base branch used by `--changed` when `--since` is not provided. If neither this option
	 * nor `--since` is set, commands using `--changed` fail because Biome cannot determine the
	 * comparison base.
	 */
	defaultBranch?: string;
	/**
	 * Enables or disables version-control integration. Defaults to `false`. Enabling integration
	 * requires `vcs.clientKind` to be set.
	 */
	enabled?: Bool;
	/**
	 * Sets the directory where Biome looks for version-control files. A relative value is resolved
	 * from the directory containing the current configuration file, while an absolute path is used
	 * directly.
	 *
	 * Defaults to the directory containing `biome.json` or `biome.jsonc`. If no configuration is
	 * found, Biome uses the current working directory.
	 *
	 * If neither directory is available, Biome disables version control integration and emits a
	 * diagnostic.
	 */
	root?: string;
	/**
	 * Controls whether Biome applies patterns from `.gitignore`, Git's local `.git/info/exclude`,
	 * and supported `.ignore` files, including nested ignore files. Patterns in the root ignore file
	 * are resolved from `vcs.root`. Patterns in nested ignore files are resolved from the directory
	 * containing that file. Defaults to `false`.
	 */
	useIgnoreFile?: Bool;
}
/**
 * Options applied to Yaml files
 */
export interface YamlConfiguration {
	/**
	 * Formatter options
	 */
	formatter?: YamlFormatterConfiguration;
	linter?: YamlLinterConfiguration;
}
export interface Actions {
	/**
	 * Selects the baseline set of assist actions. `recommended` enables Biome's
	 * recommended actions, `all` enables all actions, and `none` starts with no actions
	 * enabled. Group presets and explicit action settings override this preset.
	 * Defaults to `recommended`.
	 */
	preset?: PresetConfig;
	/**
	 * Enables or disables Biome's recommended assist actions across all action groups.
	 * Defaults to `true`.
	 */
	recommended?: boolean;
	/**
	 * Configures source-level actions such as organizing imports and sorting declarations. These actions are exposed through editor source actions and through CLI checking and application.
	 */
	source?: Source;
}
/**
 * Matches case-sensitive paths with `/` separators. Supports `*` within a path segment,
 * segment-only `**`, brace alternatives such as `{js,ts}`, backslash escaping, and leading `!` or
 * `!!` negation. Does not support `?`, character classes, nested brace alternatives, partial
 * globstars, or consecutive globstars. Leading `./` sequences are removed before parsing.
 */
export type NormalizedGlob = string;
/**
 * Options that change how CSS assist behaves.
 */
export interface CssAssistConfiguration {
	/**
	 * Enables or disables assist actions for CSS.
	 */
	enabled?: Bool;
}
/**
 * Options that change how the CSS formatter behaves.
 */
export interface CssFormatterConfiguration {
	/**
	 * Controls spaces inside CSS parentheses and square brackets when their content fits on one
	 * line. When enabled, `rgb(0, 0, 0)` becomes `rgb( 0, 0, 0 )` and `[data-attr]` becomes
	 * `[ data-attr ]`. Empty delimiters are unchanged.
	 *
	 * If unset, inherits the global delimiter spacing setting.
	 */
	delimiterSpacing?: DelimiterSpacing;
	/**
	 * Enables or disables the formatter for CSS and languages that extend it.
	 */
	enabled?: Bool;
	/**
	 * The indent style applied to CSS and languages that extend it. If unset, inherits the global
	 * indentation style.
	 */
	indentStyle?: IndentStyle;
	/**
	 * The indentation width applied to CSS and languages that extend it. If unset, inherits the
	 * global indentation width.
	 */
	indentWidth?: IndentWidth;
	/**
	 * The line ending applied to CSS and languages that extend it. If unset, inherits the global
	 * line ending.
	 */
	lineEnding?: LineEnding;
	/**
	 * The preferred maximum line width for CSS and languages that extend it. If unset, inherits
	 * the global line width.
	 */
	lineWidth?: LineWidth;
	/**
	 * Selects the preferred quote style for CSS strings. Biome may use the alternate quote when
	 * that avoids additional escaping. Quotes in `@charset` rules are currently preserved.
	 * Defaults to `double`.
	 */
	quoteStyle?: QuoteStyle;
	/**
	 * Whether to add a trailing newline at the end of the file. If unset, inherits the global
	 * trailing newline setting.
	 */
	trailingNewline?: TrailingNewline;
}
/**
 * Options that change how the CSS linter behaves.
 */
export interface CssLinterConfiguration {
	/**
	 * Enables or disables the linter for CSS.
	 */
	enabled?: Bool;
}
/**
 * Options that change how the CSS parser behaves.
 */
export interface CssParserConfiguration {
	/**
	 * Enables `//` line comments in plain CSS. Standard CSS treats `//` as delimiter characters
	 * rather than as a comment, and SCSS accepts `//` comments independently of this option.
	 * Defaults to `false`.
	 */
	allowWrongLineComments?: Bool;
	/**
	 * Enables CSS Modules-specific syntax such as `:local`, `:global`, `composes`, and `@value`.
	 * When unset, Biome enables this syntax automatically for files whose names end in
	 * `.module.css` or `.module.scss; otherwise, it defaults to `false`. Enable it explicitly when CSS Module files
	 * use another naming convention.
	 */
	cssModules?: Bool;
	/**
	 * Enables parsing Tailwind CSS 4.0 directives and functions, including `@theme`, `@utility`,
	 * `@variant`, `@source`, and `@apply`. Defaults to `false`.
	 */
	tailwindDirectives?: Bool;
}
export type MaxSize = number;
/**
 * Controls attribute placement in HTML-like languages.
 */
export type AttributePosition = "auto" | "multiline";
/**
 * Controls the placement of the closing bracket for multiline HTML and JSX opening tags. Biome
 * places the bracket at the end of the last attribute line when enabled and on its own line after
 * the last attribute when disabled. This option also affects self-closing HTML elements, but
 * self-closing JSX elements are unaffected.
 */
export type BracketSameLine = boolean;
export type BracketSpacing = boolean;
/**
 * Whether to insert spaces inside delimiters (after the opening delimiter and before the closing
 * delimiter), such as parentheses, brackets, angle brackets, and template literal interpolations.
 * Spaces are not added before the opening delimiter, and empty delimiters are not affected.
 * Only applies when the content fits on a single line; when content breaks across multiple lines,
 * no extra spaces are added. The specific delimiters affected depend on the language.
 */
export type DelimiterSpacing = boolean;
export type Expand = "auto" | "always" | "never";
export type IndentStyle = "tab" | "space";
/**
 * Sets the indentation width. With space indentation, this is the number of spaces emitted per
 * indentation level. With tab indentation, Biome emits one tab per level and uses this value as the
 * tab's display width when calculating line length.
 *
 * Accepted values range from 0 through 24.
 */
export type IndentWidth = number;
export type LineEnding = "lf" | "crlf" | "cr" | "auto";
/**
 * Sets the preferred maximum line width used when deciding where to wrap code. Some content, such
 * as long unbreakable strings, may still exceed this width.
 *
 * Accepted values range from 1 through 320.
 */
export type LineWidth = number;
export type TrailingNewline = boolean;
/**
 * Options that change how GraphQL assist behaves.
 */
export interface GraphqlAssistConfiguration {
	/**
	 * Enables or disables assist actions for GraphQL. Defaults to `false`.
	 */
	enabled?: Bool;
}
/**
 * Options that change how the GraphQL formatter behaves.
 */
export interface GraphqlFormatterConfiguration {
	/**
	 * Controls spaces inside the braces of single-line GraphQL object values. Biome formats
	 * `{name: "Biome"}` when disabled and `{ name: "Biome" }` when enabled. If unset, inherits the
	 * global bracket spacing setting.
	 */
	bracketSpacing?: BracketSpacing;
	/**
	 * Enables or disables the formatter for GraphQL.
	 */
	enabled?: Bool;
	/**
	 * The indent style applied to GraphQL files. If unset, inherits the global indentation style.
	 */
	indentStyle?: IndentStyle;
	/**
	 * The indentation width applied to GraphQL files. If unset, inherits the global indentation
	 * width.
	 */
	indentWidth?: IndentWidth;
	/**
	 * The line ending applied to GraphQL files. If unset, inherits the global line ending.
	 */
	lineEnding?: LineEnding;
	/**
	 * The preferred maximum line width for GraphQL files. If unset, inherits the global line
	 * width.
	 */
	lineWidth?: LineWidth;
	/**
	 * Reserved for future formatter support. The current formatter preserves standard
	 * double-quoted GraphQL strings and does not use this setting.
	 */
	quoteStyle?: QuoteStyle;
	/**
	 * Whether to add a trailing newline at the end of the file. If unset, inherits the global
	 * trailing newline setting.
	 */
	trailingNewline?: TrailingNewline;
}
/**
 * Options that change how the GraphQL linter behaves.
 */
export interface GraphqlLinterConfiguration {
	/**
	 * Enables or disables the linter for GraphQL.
	 */
	enabled?: Bool;
}
/**
 * Options that change how GritQL assist behaves.
 */
export interface GritAssistConfiguration {
	/**
	 * Enables or disables assist actions for GritQL.
	 */
	enabled?: Bool;
}
/**
 * Options that change how the GritQL formatter behaves.
 */
export interface GritFormatterConfiguration {
	/**
	 * Enables or disables the formatter for GritQL.
	 */
	enabled?: Bool;
	/**
	 * The indent style applied to GritQL files. If unset, inherits the global indentation style.
	 */
	indentStyle?: IndentStyle;
	/**
	 * The indentation width applied to GritQL files. If unset, inherits the global indentation
	 * width.
	 */
	indentWidth?: IndentWidth;
	/**
	 * The line ending applied to GritQL files. If unset, inherits the global line ending.
	 */
	lineEnding?: LineEnding;
	/**
	 * The preferred maximum line width for GritQL files. If unset, inherits the global line width.
	 */
	lineWidth?: LineWidth;
	/**
	 * Whether to add a trailing newline at the end of the file. If unset, inherits the global
	 * trailing newline setting.
	 */
	trailingNewline?: TrailingNewline;
}
/**
 * Options that change how the GritQL linter behaves.
 */
export interface GritLinterConfiguration {
	/**
	 * Enables or disables the linter for GritQL.
	 */
	enabled?: Bool;
}
/**
 * Options that change how HTML assist behaves.
 */
export interface HtmlAssistConfiguration {
	/**
	 * Enables or disables assist actions for HTML and languages that extend it.
	 */
	enabled?: Bool;
}
/**
 * Options that change how the HTML formatter behaves.
 */
export interface HtmlFormatterConfiguration {
	/**
	 * The attribute position style in HTML elements. If unset, inherits the global attribute
	 * position setting.
	 */
	attributePosition?: AttributePosition;
	/**
	 * Controls the placement of the closing bracket for multiline HTML opening tags. Biome places
	 * the bracket at the end of the last attribute line when enabled and on its own line after the
	 * last attribute when disabled. This option also affects self-closing HTML elements. If unset,
	 * inherits the global `bracketSameLine` setting.
	 */
	bracketSameLine?: BracketSameLine;
	/**
	 * Enables or disables the formatter for HTML and languages that extend it. The formatter is
	 * experimental and disabled by default. Formatting complete HTML, Vue, Svelte, and Astro files
	 * requires `html.experimentalFullSupportEnabled` to be `true`.
	 */
	enabled?: Bool;
	/**
	 * Controls whether the content of `<script>` and `<style>` tags is indented by one level in
	 * HTML, Vue, Svelte, and Astro files. Defaults to `false`.
	 */
	indentScriptAndStyle?: IndentScriptAndStyle;
	/**
	 * The indent style applied to HTML and languages that extend it. If unset, inherits the global
	 * indentation style.
	 */
	indentStyle?: IndentStyle;
	/**
	 * The indentation width applied to HTML and languages that extend it. If unset, inherits the
	 * global indentation width.
	 */
	indentWidth?: IndentWidth;
	/**
	 * The line ending applied to HTML and languages that extend it. If unset, inherits the global
	 * line ending.
	 */
	lineEnding?: LineEnding;
	/**
	 * The preferred maximum line width for HTML and languages that extend it. If unset, inherits
	 * the global line width.
	 */
	lineWidth?: LineWidth;
	/**
	 * Controls whether void elements are self-closed. Defaults to `never`.
	 */
	selfCloseVoidElements?: SelfCloseVoidElements;
	/**
	 * Whether to add a trailing newline at the end of the file. Unlike other language-specific
	 * trailing newline settings, this option defaults to `true` instead of inheriting the global
	 * setting.
	 */
	trailingNewline?: TrailingNewline;
	/**
	 * Controls how the formatter treats whitespace around text and child elements in HTML, Vue,
	 * Svelte, and Astro markup. The `ignore` setting should be used only when whitespace cannot
	 * affect rendered output. Defaults to `css`.
	 */
	whitespaceSensitivity?: WhitespaceSensitivity;
}
/**
 * Options that change how the HTML linter behaves.
 */
export interface HtmlLinterConfiguration {
	/**
	 * Enables or disables the linter for HTML and languages that extend it.
	 */
	enabled?: Bool;
}
/**
 * Options that change how the HTML parser behaves.
 */
export interface HtmlParserConfiguration {
	/**
	 * Enables double-curly interpolation expressions such as `{{ expression }}` in `.html` files.
	 * Defaults to `false`.
	 */
	interpolation?: Bool;
	/**
	 * Enables parsing Vue syntax (`v-if`, `v-bind`, etc.) in `.html` files. Enabling this option
	 * also enables `interpolation` implicitly.
	 *
	 * Biome will already automatically enable Vue parsing in `.vue` files, so you probably don't need
	 * to enable this option. This only affects `.html` files, and does not change how `.vue`, `.svelte`,
	 * or `.astro` files are parsed. Defaults to `false`.
	 */
	vue?: Bool;
}
/**
 * Assist options specific to the JavaScript assist
 */
export interface JsAssistConfiguration {
	/**
	 * Enables or disables assist actions for JavaScript and languages that extend it.
	 */
	enabled?: Bool;
}
/**
 * Formatting options specific to JavaScript and languages that extend it.
 */
export interface JsFormatterConfiguration {
	/**
	 * Controls parentheses around arrow-function parameters. `always` always prints parentheses,
	 * while `asNeeded` omits them when an arrow function has one parameter and the syntax permits
	 * it. Defaults to `always`.
	 */
	arrowParentheses?: ArrowParentheses;
	/**
	 * The attribute position style in JSX elements. If unset, inherits the global attribute
	 * position setting.
	 */
	attributePosition?: AttributePosition;
	/**
	 * Controls the placement of the closing bracket for multiline JSX opening tags. Biome places
	 * the bracket at the end of the last attribute line when enabled and on its own line after the
	 * last attribute when disabled. Self-closing JSX elements are unaffected. If unset, inherits
	 * the global bracket placement setting.
	 */
	bracketSameLine?: BracketSameLine;
	/**
	 * Controls spaces inside the braces of single-line object literals. Biome formats `{value: 1}`
	 * when disabled and `{ value: 1 }` when enabled. If unset, inherits the global bracket spacing
	 * setting.
	 */
	bracketSpacing?: BracketSpacing;
	/**
	 * Controls spaces immediately inside supported JavaScript and TypeScript delimiters when their
	 * content fits on one line. This affects parentheses, square brackets, template
	 * interpolations, TypeScript angle brackets, and JSX expression braces. Empty delimiters are
	 * unchanged.
	 *
	 * It also controls spacing after logical NOT operators. In a chain of logical NOT operators,
	 * only the final operator receives a following space. Biome doesn't add spaces before opening
	 * delimiters.
	 *
	 * If unset, inherits the global delimiter spacing setting.
	 */
	delimiterSpacing?: DelimiterSpacing;
	/**
	 * Enables or disables the formatter for JavaScript and languages that extend it.
	 */
	enabled?: Bool;
	/**
	 * Uses the same `auto`, `always`, and `never` behavior as the global expansion setting.
	 *
	 * If unset, inherits the global expansion setting.
	 */
	expand?: Expand;
	/**
	 * The indent style applied to JavaScript and languages that extend it. If unset, inherits the
	 * global indentation style.
	 */
	indentStyle?: IndentStyle;
	/**
	 * The indentation width applied to JavaScript and languages that extend it. If unset,
	 * inherits the global indentation width.
	 */
	indentWidth?: IndentWidth;
	/**
	 * Selects the preferred quote style for JSX attribute values. Defaults to `double`.
	 */
	jsxQuoteStyle?: QuoteStyle;
	/**
	 * The line ending applied to JavaScript and languages that extend it. If unset, inherits the
	 * global line ending.
	 */
	lineEnding?: LineEnding;
	/**
	 * The preferred maximum line width applied to JavaScript and languages that extend it. If
	 * unset, inherits the global line width.
	 */
	lineWidth?: LineWidth;
	/**
	 * When breaking binary expressions into multiple lines, whether to break them before or after
	 * the binary operator. Defaults to `after`.
	 */
	operatorLinebreak?: OperatorLinebreak;
	/**
	 * Controls whether quotes around object property names are preserved. `asNeeded` removes
	 * quotes when the property name is valid without them, while `preserve` keeps quotes around
	 * property names that were quoted in the input. Defaults to `asNeeded` in configuration
	 * (`as-needed` on the CLI).
	 */
	quoteProperties?: QuoteProperties;
	/**
	 * Selects the preferred quote style for JavaScript and TypeScript string literals. Biome may
	 * use the alternate quote when that avoids additional escaping. Defaults to `double`.
	 */
	quoteStyle?: QuoteStyle;
	/**
	 * Prints semicolons after every statement or only where needed to avoid automatic semicolon
	 * insertion hazards. Defaults to `always`.
	 */
	semicolons?: Semicolons;
	/**
	 * Controls trailing commas in multiline comma-separated structures. `all` adds trailing commas
	 * wherever syntax permits, including function parameters and calls. `es5` adds them only in
	 * constructs supported by ES5, such as array and object literals, and excludes function
	 * parameters, function calls, and TypeScript type parameters. `none` removes trailing commas.
	 * Defaults to `all`.
	 */
	trailingCommas?: JsTrailingCommas;
	/**
	 * Whether to add a trailing newline at the end of the file. If unset, inherits the global
	 * trailing newline setting.
	 */
	trailingNewline?: TrailingNewline;
}
/**
 * How Biome's analyzer accounts for imports used by JSX.
 */
export type JsxRuntime = "transparent" | "reactClassic";
/**
 * Linter options specific to the JavaScript linter
 */
export interface JsLinterConfiguration {
	/**
	 * Enables or disables the linter for JavaScript and languages that extend it.
	 */
	enabled?: Bool;
}
/**
 * Options that change how the JavaScript parser behaves.
 */
export interface JsParserConfiguration {
	/**
	 * Controls whether `.js`, `.mjs`, and `.cjs` files may contain JSX syntax. Disabling this
	 * option causes JSX in those files to raise a diagnostic. Defaults to `true`.
	 */
	jsxEverywhere?: Bool;
	/**
	 * Enables parsing decorators on class parameters. This syntax belongs to an old experimental
	 * proposal and may change. Defaults to `false`.
	 */
	unsafeParameterDecoratorsEnabled?: Bool;
}
/**
 * Resolver options specific to JavaScript files
 */
export interface JsResolverConfiguration {
	/**
	 * Enables pnpm workspace catalog resolution for JavaScript package manifests.
	 *
	 * Opt-in:
	 * - Set `javascript.resolver.experimentalPnpmCatalogs` to `true`.
	 *
	 * Scope:
	 * - Resolves `catalog:` and `catalog:<name>` dependency versions from
	 *   `package.json`.
	 * - Applies to `dependencies`, `devDependencies`, and `peerDependencies`.
	 *
	 * Fail-safe behavior:
	 * - If `pnpm-workspace.yaml` is missing, unreadable, or cannot be parsed,
	 *   Biome silently falls back to the default behavior (as if this option
	 *   were disabled).
	 * - Unknown keys and unsupported value shapes in `pnpm-workspace.yaml` are
	 *   ignored.
	 *
	 * Limitations:
	 * - Only `pnpm-workspace.yaml` is read.
	 * - Biome only reads top-level `catalog` / `catalogs` mappings and scalar
	 *   string entries.
	 *
	 * Defaults to `false`.
	 */
	experimentalPnpmCatalogs?: Bool;
}
/**
 * Assist options specific to the JSON linter
 */
export interface JsonAssistConfiguration {
	/**
	 * Enables or disables assist actions for JSON and languages that extend it.
	 */
	enabled?: Bool;
}
export interface JsonFormatterConfiguration {
	/**
	 * Whether to insert spaces inside braces in object literals. If unset, inherits the global
	 * bracket spacing setting.
	 */
	bracketSpacing?: BracketSpacing;
	/**
	 * Controls spaces inside JSON square brackets when their content fits on one line. When
	 * enabled, `[1, 2, 3]` becomes `[ 1, 2, 3 ]`. Empty brackets are unchanged.
	 *
	 * If unset, inherits the global delimiter spacing setting.
	 */
	delimiterSpacing?: DelimiterSpacing;
	/**
	 * Enables or disables the formatter for JSON and languages that extend it.
	 */
	enabled?: Bool;
	/**
	 * Uses the same `auto`, `always`, and `never` behavior as the global expansion setting.
	 *
	 * If unset, inherits the global expansion setting.
	 *
	 * When formatting `package.json`, Biome uses `always` unless configured otherwise.
	 */
	expand?: Expand;
	/**
	 * The indent style applied to JSON and languages that extend it. If unset, inherits the global
	 * indentation style.
	 */
	indentStyle?: IndentStyle;
	/**
	 * The indentation width applied to JSON and languages that extend it. If unset, inherits the
	 * global indentation width.
	 */
	indentWidth?: IndentWidth;
	/**
	 * The line ending applied to JSON and languages that extend it. If unset, inherits the global
	 * line ending.
	 */
	lineEnding?: LineEnding;
	/**
	 * The preferred maximum line width applied to JSON and languages that extend it. If unset,
	 * inherits the global line width.
	 */
	lineWidth?: LineWidth;
	/**
	 * Controls trailing commas in multiline JSON arrays and objects. `none` removes trailing
	 * commas, while `all` adds them wherever the JSON formatter supports them. Use `all` only for
	 * JSON variants that allow trailing commas, and ensure `json.parser.allowTrailingCommas` is
	 * enabled or automatically detected for those files. Defaults to `none`.
	 */
	trailingCommas?: JsonTrailingCommas;
	/**
	 * Whether to add a trailing newline at the end of the file. If unset, inherits the global
	 * trailing newline setting.
	 */
	trailingNewline?: TrailingNewline;
}
/**
 * Linter options specific to the JSON linter
 */
export interface JsonLinterConfiguration {
	/**
	 * Enables or disables the linter for JSON and languages that extend it.
	 */
	enabled?: Bool;
}
/**
 * Options that change how the JSON parser behaves.
 */
export interface JsonParserConfiguration {
	/**
	 * Controls whether comments are allowed in files parsed as JSON. When unset, Biome follows the
	 * file type's default behavior. An explicit value overrides that behavior, except that
	 * `biome.jsonc` always allows comments.
	 */
	allowComments?: Bool;
	/**
	 * Controls whether trailing commas are allowed in files parsed as JSON. When unset, Biome
	 * follows the file type's default behavior. An explicit value overrides that behavior, except
	 * that `biome.jsonc` always allows trailing commas.
	 */
	allowTrailingCommas?: Bool;
}
export interface RuleDomains {
	astro?: RuleDomainValue;
	biomePlugin?: RuleDomainValue;
	convex?: RuleDomainValue;
	drizzle?: RuleDomainValue;
	github?: RuleDomainValue;
	next?: RuleDomainValue;
	playwright?: RuleDomainValue;
	project?: RuleDomainValue;
	qwik?: RuleDomainValue;
	react?: RuleDomainValue;
	reactNative?: RuleDomainValue;
	solid?: RuleDomainValue;
	svelte?: RuleDomainValue;
	tailwind?: RuleDomainValue;
	tanstackQuery?: RuleDomainValue;
	test?: RuleDomainValue;
	turborepo?: RuleDomainValue;
	types?: RuleDomainValue;
	vue?: RuleDomainValue;
}
export interface Rules {
	a11y?: SeverityOrA11y;
	complexity?: SeverityOrComplexity;
	correctness?: SeverityOrCorrectness;
	nursery?: SeverityOrNursery;
	performance?: SeverityOrPerformance;
	/**
	 * Selects the baseline set of lint rules. `recommended` enables Biome's recommended
	 * non-nursery rules, `all` enables all non-nursery rules, and `none` starts with no
	 * rules enabled. Group-level settings and explicit rule settings override this
	 * preset. Defaults to `recommended`.
	 */
	preset?: PresetConfig;
	/**
	 * Enables or disables Biome's recommended non-nursery rules. Defaults to `true`.
	 *
	 * **Deprecated:** This option will be removed in the next major version. Use
	 * `linter.rules.preset` instead, or run `biome migrate` to update the configuration.
	 */
	recommended?: boolean;
	security?: SeverityOrSecurity;
	style?: SeverityOrStyle;
	suspicious?: SeverityOrSuspicious;
}
/**
 * Options that change how the Markdown formatter behaves
 */
export interface MarkdownFormatterConfiguration {
	/**
	 * Control the formatter for Markdown (and its super languages) files.
	 */
	enabled?: Bool;
	/**
	 * Formats the code inside fenced code blocks, frontmatter, and HTML blocks with the formatter
	 * of the code's language. Defaults to `true`.
	 *
	 * A block with a syntax error stays as written, and Biome still formats the rest of the file.
	 *
	 * When this option is `false`, Biome keeps every block as written.
	 */
	formatEmbeds?: Bool;
	/**
	 * The indent style applied to Markdown files.
	 */
	indentStyle?: IndentStyle;
	/**
	 * The size of the indentation applied to Markdown files. Defaults to 2.
	 */
	indentWidth?: IndentWidth;
	/**
	 * The type of line ending applied to Markdown (and its super languages) files. `auto` uses CRLF on Windows and LF on other platforms.
	 */
	lineEnding?: LineEnding;
	/**
	 * What's the max width of a line applied to Markdown files. Defaults to 80.
	 */
	lineWidth?: LineWidth;
	/**
	 * Controls whether Biome keeps, adds, or removes line breaks in Markdown paragraphs.
	 *
	 * Manual line breaks are always kept. In Markdown, a manual line break is created by ending a
	 * line with two spaces or a backslash.
	 */
	proseWrap?: ProseWrap;
	/**
	 * Whether to add a trailing newline at the end of the file.
	 *
	 * Setting this option to `false` is **highly discouraged** because it could cause many problems with other tools:
	 * - https://thoughtbot.com/blog/no-newline-at-end-of-file
	 * - https://callmeryan.medium.com/no-newline-at-end-of-file-navigating-gits-warning-for-android-developers-af14e73dd804
	 * - https://unix.stackexchange.com/questions/345548/how-to-cat-files-together-adding-missing-newlines-at-end-of-some-files
	 *
	 * Disable the option at your own risk.
	 *
	 * Defaults to true.
	 */
	trailingNewline?: TrailingNewline;
}
/**
 * Options that change how the Markdown linter behaves
 */
export interface MarkdownLinterConfiguration {
	/**
	 * Control the linter for Markdown files.
	 */
	enabled?: Bool;
}
/**
 * Options that change how the Markdown parser behaves
 */
export interface MarkdownParserConfiguration {
	/**
	 * Recognizes bold, italic, and strikethrough markers placed directly next to Chinese, Japanese, or Korean text. Defaults to `false`.
	 *
	 * Standard Markdown doesn't treat `**テスト。**テスト` as bold text, because the closing `**`
	 * is between a punctuation mark and a letter with no space around it. Languages that don't
	 * put spaces between words run into this often. When enabled, Biome follows the
	 * [CommonMark CJK-friendly amendments](https://github.com/tats-u/markdown-cjk-friendly/blob/main/specification.md)
	 * and treats such text as bold or italic. The option applies to `*`, `_`, and `~~` markers.
	 * After a variation selector (an invisible character that picks a glyph style for the
	 * character before it), Biome classifies a marker by the character before the selector.
	 *
	 * The option can also change markers that aren't next to Chinese, Japanese, or Korean text,
	 * because a marker that can now open or close formatting can take another marker's partner
	 * in the same paragraph, heading, or table cell. For example, standard Markdown shows
	 * `**テスト。**テスト a**` with `テスト a` in bold. With the option enabled, `テスト。` is bold
	 * and the last `**` is shown as written.
	 *
	 * The formatter and the linter both use this reading of the document. Enable the option only
	 * when the tool that renders your Markdown also supports these amendments. Otherwise, Biome
	 * treats as bold some text that your renderer shows with literal `**`, and formatting can
	 * change what your renderer shows. For example, the option makes `__` after a variation
	 * selector a bold marker, and the formatter rewrites it as `**`, which standard Markdown
	 * shows as bold even where it showed the original `__` as written.
	 */
	cjkFriendlyEmphasis?: Bool;
	/**
	 * Enables parsing frontmatter at the start of the file. Defaults to `false`.
	 */
	frontmatter?: Bool;
	/**
	 * Enables GitHub Flavored Markdown extensions. Defaults to `true`.
	 */
	gfm?: Bool;
}
export interface OverridePattern {
	/**
	 * Assist settings for matched files.
	 */
	assist?: OverrideAssistConfiguration;
	/**
	 * CSS-specific settings for matched files.
	 */
	css?: CssConfiguration;
	/**
	 * File-handling settings for matched files.
	 */
	files?: OverrideFilesConfiguration;
	/**
	 * Formatter settings for matched files.
	 */
	formatter?: OverrideFormatterConfiguration;
	/**
	 * GraphQL-specific settings for matched files.
	 */
	graphql?: GraphqlConfiguration;
	/**
	 * GritQL-specific settings for matched files.
	 */
	grit?: GritConfiguration;
	/**
	 * HTML-specific settings for matched files.
	 */
	html?: HtmlConfiguration;
	/**
	 * A list of glob patterns selecting the files to which this override applies. If omitted, the
	 * override applies to every file. An empty list applies to no files.
	 */
	includes?: OverrideGlobs;
	/**
	 * JavaScript-specific settings for matched files.
	 */
	javascript?: JsConfiguration;
	/**
	 * JSON-specific settings for matched files.
	 */
	json?: JsonConfiguration;
	/**
	 * Linter settings for matched files.
	 */
	linter?: OverrideLinterConfiguration;
	/**
	 * Specific configuration for the Markdown language
	 */
	markdown?: MarkdownConfiguration;
	/**
	 * Additional plugins for matched files.
	 */
	plugins?: Plugins;
	/**
	 * Specific configuration for the YAML language
	 */
	yaml?: YamlConfiguration;
}
/**
 * Configuration for one GritQL plugin.
 *
 * Can be either a path or package name string, or an object with options:
 *
 * ```json
 * {
 *   "plugins": [
 *     "simple-plugin.grit",
 *     "@scope/biome-plugin",
 *     { "path": "scoped-plugin.grit", "includes": ["src/**\/*.ts"] },
 *     { "path": "./local-plugin.grit", "includes": ["src/**\/*.ts"], "resolutionKind": "config" }
 *   ]
 * }
 * ```
 */
export type PluginConfiguration = string | PluginWithOptions;
export type VcsClientKind = "git";
/**
 * Options that change how the Yaml formatter behaves
 */
export interface YamlFormatterConfiguration {
	/**
	 * Whether to insert spaces inside non-empty flow mappings (`{ key: value }`)
	 * and sequences (`[ item ]`) that fit on one line. If unset, inherits the
	 * global bracket spacing setting. When neither is set, mappings have spaces
	 * and sequences do not.
	 */
	bracketSpacing?: BracketSpacing;
	/**
	 * Control the formatter for Yaml (and its super languages) files.
	 */
	enabled?: Bool;
	/**
	 * The size of the indentation applied to Yaml files. Defaults to 2.
	 */
	indentWidth?: IndentWidth;
	/**
	 * The type of line ending applied to Yaml (and its super languages) files. `auto` uses CRLF on Windows and LF on other platforms.
	 */
	lineEnding?: LineEnding;
	/**
	 * What's the max width of a line applied to Yaml files. Defaults to 80.
	 */
	lineWidth?: LineWidth;
	/**
	 * The type of quotes used in YAML code. Defaults to `double`.
	 */
	quoteStyle?: QuoteStyle;
	/**
	 * Whether to add a trailing newline at the end of the file.
	 *
	 * Setting this option to `false` is **highly discouraged** because it could cause many problems with other tools:
	 * - https://thoughtbot.com/blog/no-newline-at-end-of-file
	 * - https://callmeryan.medium.com/no-newline-at-end-of-file-navigating-gits-warning-for-android-developers-af14e73dd804
	 * - https://unix.stackexchange.com/questions/345548/how-to-cat-files-together-adding-missing-newlines-at-end-of-some-files
	 *
	 * Disable the option at your own risk.
	 *
	 * Defaults to true.
	 */
	trailingNewline?: TrailingNewline;
}
/**
 * Options that change how the Yaml linter behaves
 */
export interface YamlLinterConfiguration {
	/**
	 * Control the linter for Yaml files.
	 */
	enabled?: Bool;
}
/**
 * A preset configuration for enabling a set of rules.
 */
export type PresetConfig = "recommended" | "all" | "none";
/**
 * Configures one group of assist actions.
 */
export interface Source {
	/**
	 * Remove repeated CSS class names from HTML class attributes.
	 * See https://biomejs.dev/assist/actions/no-duplicate-classes
	 */
	noDuplicateClasses?: NoDuplicateClassesConfiguration;
	/**
	 * Organize imports and exports in JavaScript and TypeScript files.
	 * See https://biomejs.dev/assist/actions/organize-imports
	 */
	organizeImports?: OrganizeImportsConfiguration;
	/**
	 * Selects the baseline set of assist actions for this group. `recommended` enables
	 * the group's recommended actions, `all` enables all actions in the group, and
	 * `none` starts with no actions enabled in the group. Explicit action settings
	 * override this group preset, which overrides `assist.actions.preset` for the group.
	 */
	preset?: PresetConfig;
	/**
	 * Enables or disables the recommended actions in this group. The group's `preset`
	 * setting takes precedence when both options are set.
	 */
	recommended?: boolean;
	/**
	 * Sort the arguments of GraphQL fields and directives in natural order.
	 * See https://biomejs.dev/assist/actions/use-graphql-sorted-arguments
	 */
	useGraphqlSortedArguments?: UseGraphqlSortedArgumentsConfiguration;
	/**
	 * Sort the named definitions in a GraphQL document.
	 * See https://biomejs.dev/assist/actions/use-graphql-sorted-definitions
	 */
	useGraphqlSortedDefinitions?: UseGraphqlSortedDefinitionsConfiguration;
	/**
	 * Sort the variable definitions of GraphQL operations in natural order.
	 * See https://biomejs.dev/assist/actions/use-graphql-sorted-variables
	 */
	useGraphqlSortedVariables?: UseGraphqlSortedVariablesConfiguration;
	/**
	 * Sort HTML attributes and framework directives into a consistent order.
	 * See https://biomejs.dev/assist/actions/use-sorted-attributes
	 */
	useSortedAttributes?: UseSortedAttributesConfiguration;
	/**
	 * Sort GraphQL enum values in natural order.
	 * See https://biomejs.dev/assist/actions/use-sorted-enum-members
	 */
	useSortedEnumMembers?: UseSortedEnumMembersConfiguration;
	/**
	 * Sort named members of a TypeScript interface.
	 * See https://biomejs.dev/assist/actions/use-sorted-interface-members
	 */
	useSortedInterfaceMembers?: UseSortedInterfaceMembersConfiguration;
	/**
	 * Sort keys in a JSON object.
	 * See https://biomejs.dev/assist/actions/use-sorted-keys
	 */
	useSortedKeys?: UseSortedKeysConfiguration;
	/**
	 * Organize package.json fields according to established conventions.
	 * See https://biomejs.dev/assist/actions/use-sorted-package-json
	 */
	useSortedPackageJson?: UseSortedPackageJsonConfiguration;
	/**
	 * Sort CSS properties into a consistent order.
	 * See https://biomejs.dev/assist/actions/use-sorted-properties
	 */
	useSortedProperties?: UseSortedPropertiesConfiguration;
	/**
	 * Sort selections inside GraphQL operations and fragments.
	 * See https://biomejs.dev/assist/actions/use-sorted-selection-set
	 */
	useSortedSelectionSet?: UseSortedSelectionSetConfiguration;
	/**
	 * Sort fields in GraphQL type definitions by name.
	 * See https://biomejs.dev/assist/actions/use-sorted-type-fields
	 */
	useSortedTypeFields?: UseSortedTypeFieldsConfiguration;
}
export type QuoteStyle = "double" | "single";
/**
 * Controls whether the content of `<script>` and `<style>` tags is indented by one level in HTML,
 * Vue, Svelte, and Astro files.
 */
export type IndentScriptAndStyle = boolean;
/**
 * Controls whether HTML void elements such as `<img>` and `<input>` include a slash before `>`.
 */
export type SelfCloseVoidElements = "never" | "always";
/**
 * Controls how the formatter treats whitespace around text and child elements in HTML, Vue,
 * Svelte, and Astro markup.
 *
 * The following two cases won't produce the same output:
 *
 * |                |      html      |    output    |
 * | -------------- | :------------: | :----------: |
 * | with spaces    | `1<b> 2 </b>3` | 1<b> 2 </b>3 |
 * | without spaces |  `1<b>2</b>3`  |  1<b>2</b>3  |
 *
 * This happens because whitespace is significant in inline elements.
 *
 * As a consequence of this, the formatter must format blocks that look like this (assume a small line width, <20):
 * ```html
 * <span>really long content</span>
 * ```
 * as this, where the content hugs the tags:
 * ```html
 * <span
 *    >really long content</span
 * >
 * ```
 *
 * Note that this is only necessary for inline elements. Block elements do not have this restriction.
 */
export type WhitespaceSensitivity = "css" | "strict" | "ignore";
export type ArrowParentheses = "always" | "asNeeded";
export type OperatorLinebreak = "after" | "before";
export type QuoteProperties = "asNeeded" | "preserve";
export type Semicolons = "always" | "asNeeded";
/**
 * Print trailing commas wherever possible in multi-line comma-separated syntactic structures for JavaScript/TypeScript files.
 */
export type JsTrailingCommas = "all" | "es5" | "none";
/**
 * Controls trailing commas in multiline JSON arrays and objects. Use `all` only for JSON variants that allow trailing commas, and ensure `json.parser.allowTrailingCommas` is enabled or automatically detected for those files.
 */
export type JsonTrailingCommas = "none" | "all";
export type RuleDomainValue = "all" | "none" | "recommended";
export type SeverityOrA11y = GroupPlainConfiguration | A11y;
export type SeverityOrComplexity = GroupPlainConfiguration | Complexity;
export type SeverityOrCorrectness = GroupPlainConfiguration | Correctness;
export type SeverityOrNursery = GroupPlainConfiguration | Nursery;
export type SeverityOrPerformance = GroupPlainConfiguration | Performance;
export type SeverityOrSecurity = GroupPlainConfiguration | Security;
export type SeverityOrStyle = GroupPlainConfiguration | Style;
export type SeverityOrSuspicious = GroupPlainConfiguration | Suspicious;
/**
 * Controls whether Biome keeps, adds, or removes line breaks in Markdown paragraphs.
 *
 * Manual line breaks are always kept. In Markdown, a manual line break is created by ending a
 * line with two spaces or a backslash.
 */
export type ProseWrap = "preserve" | "always" | "never";
export interface OverrideAssistConfiguration {
	/**
	 * The assist-action configuration for matched files.
	 */
	actions?: Actions;
	/**
	 * Enables or disables assist actions for matched files.
	 */
	enabled?: Bool;
}
export interface OverrideFilesConfiguration {
	/**
	 * The maximum source-file size in bytes for matched files.
	 */
	maxSize?: MaxSize;
}
export interface OverrideFormatterConfiguration {
	/**
	 * The attribute position style in HTML-like languages.
	 */
	attributePosition?: AttributePosition;
	/**
	 * Controls the placement of the closing bracket for multiline HTML and JSX opening tags. Biome
	 * places the bracket at the end of the last attribute line when enabled and on its own line when
	 * disabled. This also affects self-closing HTML elements, but self-closing JSX elements are
	 * unaffected.
	 */
	bracketSameLine?: BracketSameLine;
	/**
	 * Controls spaces inside braces in supported single-line structures. The affected structures
	 * vary by language.
	 */
	bracketSpacing?: BracketSpacing;
	/**
	 * Controls spaces immediately inside supported delimiters when their content fits on one line.
	 * It doesn't add spaces before opening delimiters or inside empty delimiters.
	 *
	 * The affected delimiters vary by language. If unset, uses the configured formatter setting.
	 */
	delimiterSpacing?: DelimiterSpacing;
	/**
	 * Enables or disables the formatter for matched files.
	 */
	enabled?: Bool;
	/**
	 * Controls whether arrays and objects are formatted on one line or multiple lines.
	 *
	 * `auto` formats objects on multiple lines if the first property has a newline, and arrays on
	 * one line if they fit.
	 *
	 * `always` formats arrays and objects on multiple lines.
	 *
	 * `never` formats arrays and objects on one line if they fit.
	 *
	 * If unset, uses the configured formatter setting.
	 *
	 * When formatting `package.json`, Biome uses `always` unless configured otherwise.
	 */
	expand?: Expand;
	/**
	 * Allows formatting matched files that contain syntax errors.
	 */
	formatWithErrors?: Bool;
	/**
	 * The indentation width. Deprecated, use `indentWidth` instead.
	 */
	indentSize?: IndentWidth;
	/**
	 * Uses tabs or spaces for indentation.
	 */
	indentStyle?: IndentStyle;
	/**
	 * Sets the indentation width. With space indentation, this is the number of spaces emitted per
	 * indentation level. With tab indentation, Biome emits one tab per level and uses this value as
	 * the tab's display width when calculating line length. Accepted values are `0` through `24`.
	 */
	indentWidth?: IndentWidth;
	/**
	 * The line ending.
	 */
	lineEnding?: LineEnding;
	/**
	 * Sets the preferred maximum line width used when deciding where to wrap code. Some content,
	 * such as long unbreakable strings, may still exceed this width. Accepted values are `1` through
	 * `320`.
	 */
	lineWidth?: LineWidth;
	/**
	 * Prints trailing commas wherever possible in multiline comma-separated structures. This is a
	 * legacy override option. Prefer `javascript.formatter.trailingCommas`.
	 */
	trailingCommas?: JsTrailingCommas;
	/**
	 * Whether to add a trailing newline at the end of matched files. Disabling this option can
	 * cause compatibility problems with other tools.
	 */
	trailingNewline?: TrailingNewline;
}
export type OverrideGlobs = Glob[];
export interface OverrideLinterConfiguration {
	/**
	 * The lint-domain configuration for matched files.
	 */
	domains?: RuleDomains;
	/**
	 * Enables or disables the linter for matched files.
	 */
	enabled?: Bool;
	/**
	 * The lint-rule configuration for matched files.
	 */
	rules?: Rules;
}
/**
 * Plugin reference with additional options.
 */
export interface PluginWithOptions {
	/**
	 * A list of glob patterns selecting files on which the plugin can run. Include a positive
	 * pattern before exclusions such as `!**\/*.test.ts`. If omitted, the plugin runs on every
	 * supported file processed by the linter. An empty list matches no files.
	 */
	includes?: NormalizedGlob[];
	/**
	 * The path or installed package name.
	 */
	path: string;
	/**
	 * Controls how the plugin is resolved.
	 *
	 * This only affects plugin resolution. It does not change how `includes`
	 * are interpreted.
	 *
	 * When omitted, relative paths and package names are resolved from the
	 * consuming project.
	 */
	resolutionKind?: PluginResolvePath;
}
export type NoDuplicateClassesConfiguration =
	RuleAssistPlainConfiguration | RuleAssistWithNoDuplicateClassesOptions;
export type OrganizeImportsConfiguration =
	RuleAssistPlainConfiguration | RuleAssistWithOrganizeImportsOptions;
export type UseGraphqlSortedArgumentsConfiguration =
	RuleAssistPlainConfiguration | RuleAssistWithUseGraphqlSortedArgumentsOptions;
export type UseGraphqlSortedDefinitionsConfiguration =
	| RuleAssistPlainConfiguration
	| RuleAssistWithUseGraphqlSortedDefinitionsOptions;
export type UseGraphqlSortedVariablesConfiguration =
	RuleAssistPlainConfiguration | RuleAssistWithUseGraphqlSortedVariablesOptions;
export type UseSortedAttributesConfiguration =
	RuleAssistPlainConfiguration | RuleAssistWithUseSortedAttributesOptions;
export type UseSortedEnumMembersConfiguration =
	RuleAssistPlainConfiguration | RuleAssistWithUseSortedEnumMembersOptions;
export type UseSortedInterfaceMembersConfiguration =
	RuleAssistPlainConfiguration | RuleAssistWithUseSortedInterfaceMembersOptions;
export type UseSortedKeysConfiguration =
	RuleAssistPlainConfiguration | RuleAssistWithUseSortedKeysOptions;
export type UseSortedPackageJsonConfiguration =
	RuleAssistPlainConfiguration | RuleAssistWithUseSortedPackageJsonOptions;
export type UseSortedPropertiesConfiguration =
	RuleAssistPlainConfiguration | RuleAssistWithUseSortedPropertiesOptions;
export type UseSortedSelectionSetConfiguration =
	RuleAssistPlainConfiguration | RuleAssistWithUseSortedSelectionSetOptions;
export type UseSortedTypeFieldsConfiguration =
	RuleAssistPlainConfiguration | RuleAssistWithUseSortedTypeFieldsOptions;
export type GroupPlainConfiguration = "off" | "on" | "info" | "warn" | "error";
/**
 * Configures all rules in one lint group.
 */
export interface A11y {
	/**
	 * Disallow the accesskey attribute.
	 * See https://biomejs.dev/linter/rules/no-access-key
	 */
	noAccessKey?: NoAccessKeyConfiguration;
	/**
	 * Disallow ambiguous anchor descriptions.
	 * See https://biomejs.dev/linter/rules/no-ambiguous-anchor-text
	 */
	noAmbiguousAnchorText?: NoAmbiguousAnchorTextConfiguration;
	/**
	 * Enforce that aria-hidden="true" is not set on focusable elements.
	 * See https://biomejs.dev/linter/rules/no-aria-hidden-on-focusable
	 */
	noAriaHiddenOnFocusable?: NoAriaHiddenOnFocusableConfiguration;
	/**
	 * Disallow ARIA attributes on elements that cannot use them.
	 * See https://biomejs.dev/linter/rules/no-aria-unsupported-elements
	 */
	noAriaUnsupportedElements?: NoAriaUnsupportedElementsConfiguration;
	/**
	 * Enforce that the autofocus attribute is not used on elements.
	 * See https://biomejs.dev/linter/rules/no-autofocus
	 */
	noAutofocus?: NoAutofocusConfiguration;
	/**
	 * Enforces that no distracting elements are used.
	 * See https://biomejs.dev/linter/rules/no-distracting-elements
	 */
	noDistractingElements?: NoDistractingElementsConfiguration;
	/**
	 * The scope prop should be used only on \<th> elements.
	 * See https://biomejs.dev/linter/rules/no-header-scope
	 */
	noHeaderScope?: NoHeaderScopeConfiguration;
	/**
	 * Enforce that non-interactive ARIA roles are not assigned to interactive HTML elements.
	 * See https://biomejs.dev/linter/rules/no-interactive-element-to-noninteractive-role
	 */
	noInteractiveElementToNoninteractiveRole?: NoInteractiveElementToNoninteractiveRoleConfiguration;
	/**
	 * Enforce that a label element or component has a text label and an associated input.
	 * See https://biomejs.dev/linter/rules/no-label-without-control
	 */
	noLabelWithoutControl?: NoLabelWithoutControlConfiguration;
	/**
	 * Disallow use event handlers on non-interactive elements.
	 * See https://biomejs.dev/linter/rules/no-noninteractive-element-interactions
	 */
	noNoninteractiveElementInteractions?: NoNoninteractiveElementInteractionsConfiguration;
	/**
	 * Enforce that interactive ARIA roles are not assigned to non-interactive HTML elements.
	 * See https://biomejs.dev/linter/rules/no-noninteractive-element-to-interactive-role
	 */
	noNoninteractiveElementToInteractiveRole?: NoNoninteractiveElementToInteractiveRoleConfiguration;
	/**
	 * Require a negative integer tabindex on non-interactive elements.
	 * See https://biomejs.dev/linter/rules/no-noninteractive-tabindex
	 */
	noNoninteractiveTabindex?: NoNoninteractiveTabindexConfiguration;
	/**
	 * Disallow positive values for the tabindex attribute.
	 * See https://biomejs.dev/linter/rules/no-positive-tabindex
	 */
	noPositiveTabindex?: NoPositiveTabindexConfiguration;
	/**
	 * Enforce img alt prop does not contain the word "image", "picture", or "photo".
	 * See https://biomejs.dev/linter/rules/no-redundant-alt
	 */
	noRedundantAlt?: NoRedundantAltConfiguration;
	/**
	 * Enforce explicit role property is not the same as implicit/default role property on an element.
	 * See https://biomejs.dev/linter/rules/no-redundant-roles
	 */
	noRedundantRoles?: NoRedundantRolesConfiguration;
	/**
	 * Require an appropriate role when a non-interactive element has event handlers.
	 * See https://biomejs.dev/linter/rules/no-static-element-interactions
	 */
	noStaticElementInteractions?: NoStaticElementInteractionsConfiguration;
	/**
	 * Require a supported labeling pattern for non-decorative SVG elements.
	 * See https://biomejs.dev/linter/rules/no-svg-without-title
	 */
	noSvgWithoutTitle?: NoSvgWithoutTitleConfiguration;
	/**
	 * Selects the baseline set of lint rules for a non-nursery group. `recommended`
	 * enables the group's recommended rules, `all` enables all rules in the group, and
	 * `none` starts with no rules enabled in the group. Explicit rule settings override
	 * this group preset, which overrides `linter.rules.preset` for the group.
	 */
	preset?: PresetConfig;
	/**
	 * Enables or disables the recommended rules in a non-nursery group. The group's
	 * `preset` setting takes precedence when both options are set.
	 */
	recommended?: boolean;
	/**
	 * Enforce that all elements that require alternative text have meaningful information to relay back to the end user.
	 * See https://biomejs.dev/linter/rules/use-alt-text
	 */
	useAltText?: UseAltTextConfiguration;
	/**
	 * Enforce that anchors have content and that the content is accessible to screen readers.
	 * See https://biomejs.dev/linter/rules/use-anchor-content
	 */
	useAnchorContent?: UseAnchorContentConfiguration;
	/**
	 * Enforce that tabindex is assigned to non-interactive HTML elements with aria-activedescendant.
	 * See https://biomejs.dev/linter/rules/use-aria-activedescendant-with-tabindex
	 */
	useAriaActivedescendantWithTabindex?: UseAriaActivedescendantWithTabindexConfiguration;
	/**
	 * Enforce that elements with ARIA roles must have all required ARIA attributes for that role.
	 * See https://biomejs.dev/linter/rules/use-aria-props-for-role
	 */
	useAriaPropsForRole?: UseAriaPropsForRoleConfiguration;
	/**
	 * Enforce that ARIA properties are valid for the roles that are supported by the element.
	 * See https://biomejs.dev/linter/rules/use-aria-props-supported-by-role
	 */
	useAriaPropsSupportedByRole?: UseAriaPropsSupportedByRoleConfiguration;
	/**
	 * Require an explicit, valid type on every \<button>.
	 * See https://biomejs.dev/linter/rules/use-button-type
	 */
	useButtonType?: UseButtonTypeConfiguration;
	/**
	 * Elements with an interactive role and interaction handlers must be focusable.
	 * See https://biomejs.dev/linter/rules/use-focusable-interactive
	 */
	useFocusableInteractive?: UseFocusableInteractiveConfiguration;
	/**
	 * Require a generic fallback in font-family lists.
	 * See https://biomejs.dev/linter/rules/use-generic-font-names
	 */
	useGenericFontNames?: UseGenericFontNamesConfiguration;
	/**
	 * Enforce that heading elements (h1, h2, etc.) have content and that the content is accessible to screen readers.
	 * See https://biomejs.dev/linter/rules/use-heading-content
	 */
	useHeadingContent?: UseHeadingContentConfiguration;
	/**
	 * Require a lang attribute on the \<html> element.
	 * See https://biomejs.dev/linter/rules/use-html-lang
	 */
	useHtmlLang?: UseHtmlLangConfiguration;
	/**
	 * Require a title on every \<iframe>.
	 * See https://biomejs.dev/linter/rules/use-iframe-title
	 */
	useIframeTitle?: UseIframeTitleConfiguration;
	/**
	 * Enforce elements with a click event handler to also have at least one keyboard event handler.
	 * See https://biomejs.dev/linter/rules/use-key-with-click-events
	 */
	useKeyWithClickEvents?: UseKeyWithClickEventsConfiguration;
	/**
	 * Require keyboard equivalents for mouse hover events.
	 * See https://biomejs.dev/linter/rules/use-key-with-mouse-events
	 */
	useKeyWithMouseEvents?: UseKeyWithMouseEventsConfiguration;
	/**
	 * Enforces that audio and video elements must have a track for captions.
	 * See https://biomejs.dev/linter/rules/use-media-caption
	 */
	useMediaCaption?: UseMediaCaptionConfiguration;
	/**
	 * Enforces using semantic DOM elements over the ARIA role property.
	 * See https://biomejs.dev/linter/rules/use-semantic-elements
	 */
	useSemanticElements?: UseSemanticElementsConfiguration;
	/**
	 * Require anchors to provide a real navigation destination.
	 * See https://biomejs.dev/linter/rules/use-valid-anchor
	 */
	useValidAnchor?: UseValidAnchorConfiguration;
	/**
	 * Disallow unknown aria-* attributes.
	 * See https://biomejs.dev/linter/rules/use-valid-aria-props
	 */
	useValidAriaProps?: UseValidAriaPropsConfiguration;
	/**
	 * Elements with ARIA roles must use a valid, non-abstract ARIA role.
	 * See https://biomejs.dev/linter/rules/use-valid-aria-role
	 */
	useValidAriaRole?: UseValidAriaRoleConfiguration;
	/**
	 * Enforce that ARIA state and property values are valid.
	 * See https://biomejs.dev/linter/rules/use-valid-aria-values
	 */
	useValidAriaValues?: UseValidAriaValuesConfiguration;
	/**
	 * Use valid values for the autocomplete attribute on input elements.
	 * See https://biomejs.dev/linter/rules/use-valid-autocomplete
	 */
	useValidAutocomplete?: UseValidAutocompleteConfiguration;
	/**
	 * Require a supported language tag on the \<html> element.
	 * See https://biomejs.dev/linter/rules/use-valid-lang
	 */
	useValidLang?: UseValidLangConfiguration;
}
/**
 * Configures all rules in one lint group.
 */
export interface Complexity {
	/**
	 * Disallow unclear usage of consecutive space characters in regular expression literals.
	 * See https://biomejs.dev/linter/rules/no-adjacent-spaces-in-regex
	 */
	noAdjacentSpacesInRegex?: NoAdjacentSpacesInRegexConfiguration;
	/**
	 * Disallow the use of arguments.
	 * See https://biomejs.dev/linter/rules/no-arguments
	 */
	noArguments?: NoArgumentsConfiguration;
	/**
	 * Disallow primitive type aliases and misleading types.
	 * See https://biomejs.dev/linter/rules/no-banned-types
	 */
	noBannedTypes?: NoBannedTypesConfiguration;
	/**
	 * Disallow comma operator.
	 * See https://biomejs.dev/linter/rules/no-comma-operator
	 */
	noCommaOperator?: NoCommaOperatorConfiguration;
	/**
	 * Disallow equal signs explicitly at the beginning of regular expressions.
	 * See https://biomejs.dev/linter/rules/no-div-regex
	 */
	noDivRegex?: NoDivRegexConfiguration;
	/**
	 * Disallow empty type parameters in type aliases and interfaces.
	 * See https://biomejs.dev/linter/rules/no-empty-type-parameters
	 */
	noEmptyTypeParameters?: NoEmptyTypeParametersConfiguration;
	/**
	 * Disallow functions that exceed a given Cognitive Complexity score.
	 * See https://biomejs.dev/linter/rules/no-excessive-cognitive-complexity
	 */
	noExcessiveCognitiveComplexity?: NoExcessiveCognitiveComplexityConfiguration;
	/**
	 * Restrict the number of lines of code in a function.
	 * See https://biomejs.dev/linter/rules/no-excessive-lines-per-function
	 */
	noExcessiveLinesPerFunction?: NoExcessiveLinesPerFunctionConfiguration;
	/**
	 * Enforce a maximum depth that callbacks can be nested.
	 * See https://biomejs.dev/linter/rules/no-excessive-nested-callbacks
	 */
	noExcessiveNestedCallbacks?: NoExcessiveNestedCallbacksConfiguration;
	/**
	 * This rule enforces a maximum depth to nested describe() in test files.
	 * See https://biomejs.dev/linter/rules/no-excessive-nested-test-suites
	 */
	noExcessiveNestedTestSuites?: NoExcessiveNestedTestSuitesConfiguration;
	/**
	 * Limit the number of classes in a selector.
	 * See https://biomejs.dev/linter/rules/no-excessive-selector-classes
	 */
	noExcessiveSelectorClasses?: NoExcessiveSelectorClassesConfiguration;
	/**
	 * Disallow unnecessary boolean casts.
	 * See https://biomejs.dev/linter/rules/no-extra-boolean-cast
	 */
	noExtraBooleanCast?: NoExtraBooleanCastConfiguration;
	/**
	 * Disallow to use unnecessary callback on flatMap.
	 * See https://biomejs.dev/linter/rules/no-flat-map-identity
	 */
	noFlatMapIdentity?: NoFlatMapIdentityConfiguration;
	/**
	 * Prefer for...of statement instead of Array.forEach.
	 * See https://biomejs.dev/linter/rules/no-for-each
	 */
	noForEach?: NoForEachConfiguration;
	/**
	 * Encourage use of explicit type conversion functions over their shorthand counterparts.
	 * See https://biomejs.dev/linter/rules/no-implicit-coercions
	 */
	noImplicitCoercions?: NoImplicitCoercionsConfiguration;
	/**
	 * Disallow !important declarations.
	 * See https://biomejs.dev/linter/rules/no-important-styles
	 */
	noImportantStyles?: NoImportantStylesConfiguration;
	/**
	 * Disallow unnecessary await for Playwright methods that don't return promises.
	 * See https://biomejs.dev/linter/rules/no-playwright-useless-await
	 */
	noPlaywrightUselessAwait?: NoPlaywrightUselessAwaitConfiguration;
	/**
	 * Checks if a default export exports the same symbol as a named export.
	 * See https://biomejs.dev/linter/rules/no-redundant-default-export
	 */
	noRedundantDefaultExport?: NoRedundantDefaultExportConfiguration;
	/**
	 * This rule reports when a class has no non-static members, such as for a class used exclusively as a static namespace.
	 * See https://biomejs.dev/linter/rules/no-static-only-class
	 */
	noStaticOnlyClass?: NoStaticOnlyClassConfiguration;
	/**
	 * Disallow this and super in static contexts.
	 * See https://biomejs.dev/linter/rules/no-this-in-static
	 */
	noThisInStatic?: NoThisInStaticConfiguration;
	/**
	 * Disallow unnecessary template expressions.
	 * See https://biomejs.dev/linter/rules/no-unnecessary-template-expression
	 */
	noUnnecessaryTemplateExpression?: NoUnnecessaryTemplateExpressionConfiguration;
	/**
	 * Disallow unnecessary catch clauses.
	 * See https://biomejs.dev/linter/rules/no-useless-catch
	 */
	noUselessCatch?: NoUselessCatchConfiguration;
	/**
	 * Disallow unused error parameters in catch clauses.
	 * See https://biomejs.dev/linter/rules/no-useless-catch-binding
	 */
	noUselessCatchBinding?: NoUselessCatchBindingConfiguration;
	/**
	 * Disallow unnecessary constructors.
	 * See https://biomejs.dev/linter/rules/no-useless-constructor
	 */
	noUselessConstructor?: NoUselessConstructorConfiguration;
	/**
	 * Avoid using unnecessary continue.
	 * See https://biomejs.dev/linter/rules/no-useless-continue
	 */
	noUselessContinue?: NoUselessContinueConfiguration;
	/**
	 * Disallow empty exports that don't change anything in a module file.
	 * See https://biomejs.dev/linter/rules/no-useless-empty-export
	 */
	noUselessEmptyExport?: NoUselessEmptyExportConfiguration;
	/**
	 * Disallow unnecessary escape sequence in regular expression literals.
	 * See https://biomejs.dev/linter/rules/no-useless-escape-in-regex
	 */
	noUselessEscapeInRegex?: NoUselessEscapeInRegexConfiguration;
	/**
	 * Disallow unnecessary JSX fragments.
	 * See https://biomejs.dev/linter/rules/no-useless-fragments
	 */
	noUselessFragments?: NoUselessFragmentsConfiguration;
	/**
	 * Disallow unnecessary labels.
	 * See https://biomejs.dev/linter/rules/no-useless-label
	 */
	noUselessLabel?: NoUselessLabelConfiguration;
	/**
	 * Disallow unnecessary nested block statements.
	 * See https://biomejs.dev/linter/rules/no-useless-lone-block-statements
	 */
	noUselessLoneBlockStatements?: NoUselessLoneBlockStatementsConfiguration;
	/**
	 * Disallow renaming import, export, and destructured assignments to the same name.
	 * See https://biomejs.dev/linter/rules/no-useless-rename
	 */
	noUselessRename?: NoUselessRenameConfiguration;
	/**
	 * Disallow redundant return statements.
	 * See https://biomejs.dev/linter/rules/no-useless-return
	 */
	noUselessReturn?: NoUselessReturnConfiguration;
	/**
	 * Disallow unnecessary concatenation of string or template literals.
	 * See https://biomejs.dev/linter/rules/no-useless-string-concat
	 */
	noUselessStringConcat?: NoUselessStringConcatConfiguration;
	/**
	 * Disallow unnecessary String.raw function in template string literals without any escape sequence.
	 * See https://biomejs.dev/linter/rules/no-useless-string-raw
	 */
	noUselessStringRaw?: NoUselessStringRawConfiguration;
	/**
	 * Disallow useless case in switch statements.
	 * See https://biomejs.dev/linter/rules/no-useless-switch-case
	 */
	noUselessSwitchCase?: NoUselessSwitchCaseConfiguration;
	/**
	 * Disallow ternary operators when simpler alternatives exist.
	 * See https://biomejs.dev/linter/rules/no-useless-ternary
	 */
	noUselessTernary?: NoUselessTernaryConfiguration;
	/**
	 * Disallow aliases for this when this can be used directly.
	 * See https://biomejs.dev/linter/rules/no-useless-this-alias
	 */
	noUselessThisAlias?: NoUselessThisAliasConfiguration;
	/**
	 * Disallow using any or unknown as type constraint.
	 * See https://biomejs.dev/linter/rules/no-useless-type-constraint
	 */
	noUselessTypeConstraint?: NoUselessTypeConstraintConfiguration;
	/**
	 * Disallow the use of useless undefined.
	 * See https://biomejs.dev/linter/rules/no-useless-undefined
	 */
	noUselessUndefined?: NoUselessUndefinedConfiguration;
	/**
	 * Disallow initializing variables to undefined.
	 * See https://biomejs.dev/linter/rules/no-useless-undefined-initialization
	 */
	noUselessUndefinedInitialization?: NoUselessUndefinedInitializationConfiguration;
	/**
	 * Disallow the use of void operators, which is not a familiar operator.
	 * See https://biomejs.dev/linter/rules/no-void
	 */
	noVoid?: NoVoidConfiguration;
	/**
	 * Selects the baseline set of lint rules for a non-nursery group. `recommended`
	 * enables the group's recommended rules, `all` enables all rules in the group, and
	 * `none` starts with no rules enabled in the group. Explicit rule settings override
	 * this group preset, which overrides `linter.rules.preset` for the group.
	 */
	preset?: PresetConfig;
	/**
	 * Enables or disables the recommended rules in a non-nursery group. The group's
	 * `preset` setting takes precedence when both options are set.
	 */
	recommended?: boolean;
	/**
	 * Enforce the use of Array.prototype.find() over Array.prototype.filter() followed by [0] when looking for a single result.
	 * See https://biomejs.dev/linter/rules/use-array-find
	 */
	useArrayFind?: UseArrayFindConfiguration;
	/**
	 * Prefer Array.prototype.some() over verbose existence checks.
	 * See https://biomejs.dev/linter/rules/use-array-some
	 */
	useArraySome?: UseArraySomeConfiguration;
	/**
	 * Use arrow functions over function expressions.
	 * See https://biomejs.dev/linter/rules/use-arrow-function
	 */
	useArrowFunction?: UseArrowFunctionConfiguration;
	/**
	 * Use Date.now() to get the number of milliseconds since the Unix Epoch.
	 * See https://biomejs.dev/linter/rules/use-date-now
	 */
	useDateNow?: UseDateNowConfiguration;
	/**
	 * Promotes the use of .flatMap() when map().flat() are used together.
	 * See https://biomejs.dev/linter/rules/use-flat-map
	 */
	useFlatMap?: UseFlatMapConfiguration;
	/**
	 * Prefer Array#{indexOf,lastIndexOf}() over Array#{findIndex,findLastIndex}() when looking for the index of an item.
	 * See https://biomejs.dev/linter/rules/use-index-of
	 */
	useIndexOf?: UseIndexOfConfiguration;
	/**
	 * Enforce the usage of a literal access to properties over computed property access.
	 * See https://biomejs.dev/linter/rules/use-literal-keys
	 */
	useLiteralKeys?: UseLiteralKeysConfiguration;
	/**
	 * Prefer Math.min() and Math.max() over ternaries for simple comparisons.
	 * See https://biomejs.dev/linter/rules/use-math-min-max
	 */
	useMathMinMax?: UseMathMinMaxConfiguration;
	/**
	 * Enforce a maximum number of parameters in function definitions.
	 * See https://biomejs.dev/linter/rules/use-max-params
	 */
	useMaxParams?: UseMaxParamsConfiguration;
	/**
	 * Disallow parseInt() and Number.parseInt() in favor of binary, octal, and hexadecimal literals.
	 * See https://biomejs.dev/linter/rules/use-numeric-literals
	 */
	useNumericLiterals?: UseNumericLiteralsConfiguration;
	/**
	 * Enforce using concise optional chain instead of chained logical expressions.
	 * See https://biomejs.dev/linter/rules/use-optional-chain
	 */
	useOptionalChain?: UseOptionalChainConfiguration;
	/**
	 * Enforce the use of the regular expression literals instead of the RegExp constructor if possible.
	 * See https://biomejs.dev/linter/rules/use-regex-literals
	 */
	useRegexLiterals?: UseRegexLiteralsConfiguration;
	/**
	 * Enforce the use of RegExp.prototype.test() over String.prototype.match() and RegExp.prototype.exec() in boolean contexts.
	 * See https://biomejs.dev/linter/rules/use-regexp-test
	 */
	useRegexpTest?: UseRegexpTestConfiguration;
	/**
	 * Disallow number literal object member names which are not base 10 or use underscore as separator.
	 * See https://biomejs.dev/linter/rules/use-simple-number-keys
	 */
	useSimpleNumberKeys?: UseSimpleNumberKeysConfiguration;
	/**
	 * Discard redundant terms from logical expressions.
	 * See https://biomejs.dev/linter/rules/use-simplified-logic-expression
	 */
	useSimplifiedLogicExpression?: UseSimplifiedLogicExpressionConfiguration;
	/**
	 * Enforce the use of while loops instead of for loops when the initializer and update expressions are not needed.
	 * See https://biomejs.dev/linter/rules/use-while
	 */
	useWhile?: UseWhileConfiguration;
}
/**
 * Configures all rules in one lint group.
 */
export interface Correctness {
	/**
	 * Prevent usage of next/script's beforeInteractive strategy outside of pages/_document.js in a Next.js project.
	 * See https://biomejs.dev/linter/rules/no-before-interactive-script-outside-document
	 */
	noBeforeInteractiveScriptOutsideDocument?: NoBeforeInteractiveScriptOutsideDocumentConfiguration;
	/**
	 * Prevent passing of children as props.
	 * See https://biomejs.dev/linter/rules/no-children-prop
	 */
	noChildrenProp?: NoChildrenPropConfiguration;
	/**
	 * Disallows defining React components or custom hooks inside other functions.
	 * See https://biomejs.dev/linter/rules/no-component-hook-factories
	 */
	noComponentHookFactories?: NoComponentHookFactoriesConfiguration;
	/**
	 * Prevents from having const variables being re-assigned.
	 * See https://biomejs.dev/linter/rules/no-const-assign
	 */
	noConstAssign?: NoConstAssignConfiguration;
	/**
	 * Disallow constant expressions in conditions.
	 * See https://biomejs.dev/linter/rules/no-constant-condition
	 */
	noConstantCondition?: NoConstantConditionConfiguration;
	/**
	 * Disallow the use of Math.min and Math.max to clamp a value where the result itself is constant.
	 * See https://biomejs.dev/linter/rules/no-constant-math-min-max-clamp
	 */
	noConstantMathMinMaxClamp?: NoConstantMathMinMaxClampConfiguration;
	/**
	 * Disallow returning a value from a constructor.
	 * See https://biomejs.dev/linter/rules/no-constructor-return
	 */
	noConstructorReturn?: NoConstructorReturnConfiguration;
	/**
	 * Require unique argument names for fields and directives.
	 * See https://biomejs.dev/linter/rules/no-duplicate-argument-names
	 */
	noDuplicateArgumentNames?: NoDuplicateArgumentNamesConfiguration;
	/**
	 * Disallow duplication of attributes.
	 * See https://biomejs.dev/linter/rules/no-duplicate-attributes
	 */
	noDuplicateAttributes?: NoDuplicateAttributesConfiguration;
	/**
	 * Disallow duplicate names in GraphQL enums.
	 * See https://biomejs.dev/linter/rules/no-duplicate-enum-value-names
	 */
	noDuplicateEnumValueNames?: NoDuplicateEnumValueNamesConfiguration;
	/**
	 * Require all fields of a type to be unique.
	 * See https://biomejs.dev/linter/rules/no-duplicate-field-definition-names
	 */
	noDuplicateFieldDefinitionNames?: NoDuplicateFieldDefinitionNamesConfiguration;
	/**
	 * Require fields within an input object to be unique.
	 * See https://biomejs.dev/linter/rules/no-duplicate-input-field-names
	 */
	noDuplicateInputFieldNames?: NoDuplicateInputFieldNamesConfiguration;
	/**
	 * Require all variable definitions to be unique.
	 * See https://biomejs.dev/linter/rules/no-duplicate-variable-names
	 */
	noDuplicateVariableNames?: NoDuplicateVariableNamesConfiguration;
	/**
	 * Disallow empty character classes in regular expression literals.
	 * See https://biomejs.dev/linter/rules/no-empty-character-class-in-regex
	 */
	noEmptyCharacterClassInRegex?: NoEmptyCharacterClassInRegexConfiguration;
	/**
	 * Disallow empty object and array destructuring patterns.
	 * See https://biomejs.dev/linter/rules/no-empty-pattern
	 */
	noEmptyPattern?: NoEmptyPatternConfiguration;
	/**
	 * Disallow the use of __dirname and __filename in the global scope.
	 * See https://biomejs.dev/linter/rules/no-global-dirname-filename
	 */
	noGlobalDirnameFilename?: NoGlobalDirnameFilenameConfiguration;
	/**
	 * Disallow calling global object properties as functions.
	 * See https://biomejs.dev/linter/rules/no-global-object-calls
	 */
	noGlobalObjectCalls?: NoGlobalObjectCallsConfiguration;
	/**
	 * Disallow function and var declarations that are accessible outside their block.
	 * See https://biomejs.dev/linter/rules/no-inner-declarations
	 */
	noInnerDeclarations?: NoInnerDeclarationsConfiguration;
	/**
	 * Ensure that builtins are correctly instantiated.
	 * See https://biomejs.dev/linter/rules/no-invalid-builtin-instantiation
	 */
	noInvalidBuiltinInstantiation?: NoInvalidBuiltinInstantiationConfiguration;
	/**
	 * Prevents the incorrect use of super() inside classes. It also checks whether a call super() is missing from classes that extends other constructors.
	 * See https://biomejs.dev/linter/rules/no-invalid-constructor-super
	 */
	noInvalidConstructorSuper?: NoInvalidConstructorSuperConfiguration;
	/**
	 * Disallow non-standard directions in linear gradients.
	 * See https://biomejs.dev/linter/rules/no-invalid-direction-in-linear-gradient
	 */
	noInvalidDirectionInLinearGradient?: NoInvalidDirectionInLinearGradientConfiguration;
	/**
	 * Disallow invalid named areas in CSS grid templates.
	 * See https://biomejs.dev/linter/rules/no-invalid-grid-areas
	 */
	noInvalidGridAreas?: NoInvalidGridAreasConfiguration;
	/**
	 * Disallow @import after other rules.
	 * See https://biomejs.dev/linter/rules/no-invalid-position-at-import-rule
	 */
	noInvalidPositionAtImportRule?: NoInvalidPositionAtImportRuleConfiguration;
	/**
	 * Disallow the use of variables, function parameters, classes, and enums before their declaration.
	 * See https://biomejs.dev/linter/rules/no-invalid-use-before-declaration
	 */
	noInvalidUseBeforeDeclaration?: NoInvalidUseBeforeDeclarationConfiguration;
	/**
	 * Disallow JSX namespace syntax.
	 * See https://biomejs.dev/linter/rules/no-jsx-namespace
	 */
	noJsxNamespace?: NoJsxNamespaceConfiguration;
	/**
	 * Require var() when using a declared CSS custom property.
	 * See https://biomejs.dev/linter/rules/no-missing-var-function
	 */
	noMissingVarFunction?: NoMissingVarFunctionConfiguration;
	/**
	 * Disallows defining React components inside other components.
	 * See https://biomejs.dev/linter/rules/no-nested-component-definitions
	 */
	noNestedComponentDefinitions?: NoNestedComponentDefinitionsConfiguration;
	/**
	 * Prevent client components from being async functions.
	 * See https://biomejs.dev/linter/rules/no-next-async-client-component
	 */
	noNextAsyncClientComponent?: NoNextAsyncClientComponentConfiguration;
	/**
	 * Forbid the use of Node.js builtin modules.
	 * See https://biomejs.dev/linter/rules/no-nodejs-modules
	 */
	noNodejsModules?: NoNodejsModulesConfiguration;
	/**
	 * Disallow \8 and \9 escape sequences in string literals.
	 * See https://biomejs.dev/linter/rules/no-nonoctal-decimal-escape
	 */
	noNonoctalDecimalEscape?: NoNonoctalDecimalEscapeConfiguration;
	/**
	 * Enforce Playwright async APIs to be awaited or returned.
	 * See https://biomejs.dev/linter/rules/no-playwright-missing-await
	 */
	noPlaywrightMissingAwait?: NoPlaywrightMissingAwaitConfiguration;
	/**
	 * Disallow literal numbers that lose precision.
	 * See https://biomejs.dev/linter/rules/no-precision-loss
	 */
	noPrecisionLoss?: NoPrecisionLossConfiguration;
	/**
	 * Restrict imports of private exports.
	 * See https://biomejs.dev/linter/rules/no-private-imports
	 */
	noPrivateImports?: NoPrivateImportsConfiguration;
	/**
	 * Disallow the use of process global.
	 * See https://biomejs.dev/linter/rules/no-process-global
	 */
	noProcessGlobal?: NoProcessGlobalConfiguration;
	/**
	 * Disallow useVisibleTask$() functions in Qwik components.
	 * See https://biomejs.dev/linter/rules/no-qwik-use-visible-task
	 */
	noQwikUseVisibleTask?: NoQwikUseVisibleTaskConfiguration;
	/**
	 * Disallow raw text outside \<Text> components in React Native.
	 * See https://biomejs.dev/linter/rules/no-react-native-raw-text
	 */
	noReactNativeRawText?: NoReactNativeRawTextConfiguration;
	/**
	 * Disallow assigning to React component props.
	 * See https://biomejs.dev/linter/rules/no-react-prop-assignments
	 */
	noReactPropAssignments?: NoReactPropAssignmentsConfiguration;
	/**
	 * Prevent the usage of the return value of React.render.
	 * See https://biomejs.dev/linter/rules/no-render-return-value
	 */
	noRenderReturnValue?: NoRenderReturnValueConfiguration;
	/**
	 * Disallow the use of configured elements.
	 * See https://biomejs.dev/linter/rules/no-restricted-elements
	 */
	noRestrictedElements?: NoRestrictedElementsConfiguration;
	/**
	 * Disallow assignments where both sides are exactly the same.
	 * See https://biomejs.dev/linter/rules/no-self-assign
	 */
	noSelfAssign?: NoSelfAssignConfiguration;
	/**
	 * Disallow returning a value from a setter.
	 * See https://biomejs.dev/linter/rules/no-setter-return
	 */
	noSetterReturn?: NoSetterReturnConfiguration;
	/**
	 * Disallow destructuring props inside JSX components in Solid projects.
	 * See https://biomejs.dev/linter/rules/no-solid-destructured-props
	 */
	noSolidDestructuredProps?: NoSolidDestructuredPropsConfiguration;
	/**
	 * Disallow comparison of expressions modifying the string case with non-compliant value.
	 * See https://biomejs.dev/linter/rules/no-string-case-mismatch
	 */
	noStringCaseMismatch?: NoStringCaseMismatchConfiguration;
	/**
	 * Disallow declarations directly inside switch clauses.
	 * See https://biomejs.dev/linter/rules/no-switch-declarations
	 */
	noSwitchDeclarations?: NoSwitchDeclarationsConfiguration;
	/**
	 * Disallow the use of dependencies that aren't specified in the package.json.
	 * See https://biomejs.dev/linter/rules/no-undeclared-dependencies
	 */
	noUndeclaredDependencies?: NoUndeclaredDependenciesConfiguration;
	/**
	 * Prevents the usage of variables that haven't been declared inside the document.
	 * See https://biomejs.dev/linter/rules/no-undeclared-variables
	 */
	noUndeclaredVariables?: NoUndeclaredVariablesConfiguration;
	/**
	 * Disallow unrecognized CSS value functions.
	 * See https://biomejs.dev/linter/rules/no-unknown-function
	 */
	noUnknownFunction?: NoUnknownFunctionConfiguration;
	/**
	 * Disallow unrecognized feature names in media queries.
	 * See https://biomejs.dev/linter/rules/no-unknown-media-feature-name
	 */
	noUnknownMediaFeatureName?: NoUnknownMediaFeatureNameConfiguration;
	/**
	 * Disallow unrecognized CSS properties.
	 * See https://biomejs.dev/linter/rules/no-unknown-property
	 */
	noUnknownProperty?: NoUnknownPropertyConfiguration;
	/**
	 * Disallow unrecognized pseudo-class selectors.
	 * See https://biomejs.dev/linter/rules/no-unknown-pseudo-class
	 */
	noUnknownPseudoClass?: NoUnknownPseudoClassConfiguration;
	/**
	 * Disallow unrecognized pseudo-element selectors.
	 * See https://biomejs.dev/linter/rules/no-unknown-pseudo-element
	 */
	noUnknownPseudoElement?: NoUnknownPseudoElementConfiguration;
	/**
	 * Disallow unrecognized element names in type selectors.
	 * See https://biomejs.dev/linter/rules/no-unknown-type-selector
	 */
	noUnknownTypeSelector?: NoUnknownTypeSelectorConfiguration;
	/**
	 * Disallow unrecognized CSS units.
	 * See https://biomejs.dev/linter/rules/no-unknown-unit
	 */
	noUnknownUnit?: NoUnknownUnitConfiguration;
	/**
	 * Disallow An+B formulas that cannot select an element.
	 * See https://biomejs.dev/linter/rules/no-unmatchable-anb-selector
	 */
	noUnmatchableAnbSelector?: NoUnmatchableAnbSelectorConfiguration;
	/**
	 * Disallow code that can never run.
	 * See https://biomejs.dev/linter/rules/no-unreachable
	 */
	noUnreachable?: NoUnreachableConfiguration;
	/**
	 * Ensures the super() constructor is called exactly once on every code  path in a class constructor before this is accessed if the class has a superclass.
	 * See https://biomejs.dev/linter/rules/no-unreachable-super
	 */
	noUnreachableSuper?: NoUnreachableSuperConfiguration;
	/**
	 * Warn when importing non-existing exports.
	 * See https://biomejs.dev/linter/rules/no-unresolved-imports
	 */
	noUnresolvedImports?: NoUnresolvedImportsConfiguration;
	/**
	 * Disallow control flow statements in finally blocks.
	 * See https://biomejs.dev/linter/rules/no-unsafe-finally
	 */
	noUnsafeFinally?: NoUnsafeFinallyConfiguration;
	/**
	 * Disallow optional chaining where undefined is not a valid result.
	 * See https://biomejs.dev/linter/rules/no-unsafe-optional-chaining
	 */
	noUnsafeOptionalChaining?: NoUnsafeOptionalChainingConfiguration;
	/**
	 * Disallow unused function parameters.
	 * See https://biomejs.dev/linter/rules/no-unused-function-parameters
	 */
	noUnusedFunctionParameters?: NoUnusedFunctionParametersConfiguration;
	/**
	 * Disallow unused imports.
	 * See https://biomejs.dev/linter/rules/no-unused-imports
	 */
	noUnusedImports?: NoUnusedImportsConfiguration;
	/**
	 * Disallow new operators outside of assignments or comparisons.
	 * See https://biomejs.dev/linter/rules/no-unused-instantiation
	 */
	noUnusedInstantiation?: NoUnusedInstantiationConfiguration;
	/**
	 * Disallow unused labels.
	 * See https://biomejs.dev/linter/rules/no-unused-labels
	 */
	noUnusedLabels?: NoUnusedLabelsConfiguration;
	/**
	 * Disallow unused private class members.
	 * See https://biomejs.dev/linter/rules/no-unused-private-class-members
	 */
	noUnusedPrivateClassMembers?: NoUnusedPrivateClassMembersConfiguration;
	/**
	 * Disallow unused variables.
	 * See https://biomejs.dev/linter/rules/no-unused-variables
	 */
	noUnusedVariables?: NoUnusedVariablesConfiguration;
	/**
	 * Disallow children on HTML void elements.
	 * See https://biomejs.dev/linter/rules/no-void-elements-with-children
	 */
	noVoidElementsWithChildren?: NoVoidElementsWithChildrenConfiguration;
	/**
	 * Disallow returning a value from a function with the return type 'void'.
	 * See https://biomejs.dev/linter/rules/no-void-type-return
	 */
	noVoidTypeReturn?: NoVoidTypeReturnConfiguration;
	/**
	 * Enforce that Vue component data options are declared as functions.
	 * See https://biomejs.dev/linter/rules/no-vue-data-object-declaration
	 */
	noVueDataObjectDeclaration?: NoVueDataObjectDeclarationConfiguration;
	/**
	 * Disallow duplicate keys in Vue component data, methods, computed properties, and other options.
	 * See https://biomejs.dev/linter/rules/no-vue-duplicate-keys
	 */
	noVueDuplicateKeys?: NoVueDuplicateKeysConfiguration;
	/**
	 * Disallow importing Vue compiler macros.
	 * See https://biomejs.dev/linter/rules/no-vue-import-compiler-macros
	 */
	noVueImportCompilerMacros?: NoVueImportCompilerMacrosConfiguration;
	/**
	 * Disallow the use of value wrapped by ref()(Composition API) as operand.
	 * See https://biomejs.dev/linter/rules/no-vue-ref-as-operand
	 */
	noVueRefAsOperand?: NoVueRefAsOperandConfiguration;
	/**
	 * Disallow reserved keys in Vue component data and computed properties.
	 * See https://biomejs.dev/linter/rules/no-vue-reserved-keys
	 */
	noVueReservedKeys?: NoVueReservedKeysConfiguration;
	/**
	 * Disallow reserved names to be used as props.
	 * See https://biomejs.dev/linter/rules/no-vue-reserved-props
	 */
	noVueReservedProps?: NoVueReservedPropsConfiguration;
	/**
	 * Disallow destructuring of props passed to setup in Vue projects.
	 * See https://biomejs.dev/linter/rules/no-vue-setup-props-reactivity-loss
	 */
	noVueSetupPropsReactivityLoss?: NoVueSetupPropsReactivityLossConfiguration;
	/**
	 * Disallow using v-if, v-else-if, or v-else and v-for directives on the same element.
	 * See https://biomejs.dev/linter/rules/no-vue-v-if-with-v-for
	 */
	noVueVIfWithVFor?: NoVueVIfWithVForConfiguration;
	/**
	 * Disallow deprecated number modifiers on Vue v-on directives.
	 * See https://biomejs.dev/linter/rules/no-vue-v-on-number-values
	 */
	noVueVOnNumberValues?: NoVueVOnNumberValuesConfiguration;
	/**
	 * Selects the baseline set of lint rules for a non-nursery group. `recommended`
	 * enables the group's recommended rules, `all` enables all rules in the group, and
	 * `none` starts with no rules enabled in the group. Explicit rule settings override
	 * this group preset, which overrides `linter.rules.preset` for the group.
	 */
	preset?: PresetConfig;
	/**
	 * Enables or disables the recommended rules in a non-nursery group. The group's
	 * `preset` setting takes precedence when both options are set.
	 */
	recommended?: boolean;
	/**
	 * Enforce correct dependency usage within React hooks.
	 * See https://biomejs.dev/linter/rules/use-exhaustive-dependencies
	 */
	useExhaustiveDependencies?: UseExhaustiveDependenciesConfiguration;
	/**
	 * Require a name for every explicit GraphQL operation definition.
	 * See https://biomejs.dev/linter/rules/use-graphql-named-operations
	 */
	useGraphqlNamedOperations?: UseGraphqlNamedOperationsConfiguration;
	/**
	 * Enforce that all React hooks are being called from the Top Level component functions.
	 * See https://biomejs.dev/linter/rules/use-hook-at-top-level
	 */
	useHookAtTopLevel?: UseHookAtTopLevelConfiguration;
	/**
	 * Enforces that \<img> elements have both width and height attributes.
	 * See https://biomejs.dev/linter/rules/use-image-size
	 */
	useImageSize?: UseImageSizeConfiguration;
	/**
	 * Enforce file extensions for relative imports.
	 * See https://biomejs.dev/linter/rules/use-import-extensions
	 */
	useImportExtensions?: UseImportExtensionsConfiguration;
	/**
	 * Enforce id attribute on next/script components with inline content or dangerouslySetInnerHTML.
	 * See https://biomejs.dev/linter/rules/use-inline-script-id
	 */
	useInlineScriptId?: UseInlineScriptIdConfiguration;
	/**
	 * Require calls to isNaN() when checking for NaN.
	 * See https://biomejs.dev/linter/rules/use-is-nan
	 */
	useIsNan?: UseIsNanConfiguration;
	/**
	 * Enforces the use of with { type: "json" } for JSON module imports.
	 * See https://biomejs.dev/linter/rules/use-json-import-attributes
	 */
	useJsonImportAttributes?: UseJsonImportAttributesConfiguration;
	/**
	 * Disallow missing key props in iterators/collection literals.
	 * See https://biomejs.dev/linter/rules/use-jsx-key-in-iterable
	 */
	useJsxKeyInIterable?: UseJsxKeyInIterableConfiguration;
	/**
	 * Disallow an anonymous operation in a document with other operations.
	 * See https://biomejs.dev/linter/rules/use-lone-anonymous-operation
	 */
	useLoneAnonymousOperation?: UseLoneAnonymousOperationConfiguration;
	/**
	 * Enforce the consistent use of the radix argument when using parseInt().
	 * See https://biomejs.dev/linter/rules/use-parse-int-radix
	 */
	useParseIntRadix?: UseParseIntRadixConfiguration;
	/**
	 * Enforce valid describe() callback.
	 * See https://biomejs.dev/linter/rules/use-playwright-valid-describe-callback
	 */
	usePlaywrightValidDescribeCallback?: UsePlaywrightValidDescribeCallbackConfiguration;
	/**
	 * Prefer using the class prop as a classlist over the classnames helper.
	 * See https://biomejs.dev/linter/rules/use-qwik-classlist
	 */
	useQwikClasslist?: UseQwikClasslistConfiguration;
	/**
	 * Enforce that Qwik loader functions are declared in the correct location.
	 * See https://biomejs.dev/linter/rules/use-qwik-loader-location
	 */
	useQwikLoaderLocation?: UseQwikLoaderLocationConfiguration;
	/**
	 * Disallow use* hooks outside of component$ or other use* hooks in Qwik applications.
	 * See https://biomejs.dev/linter/rules/use-qwik-method-usage
	 */
	useQwikMethodUsage?: UseQwikMethodUsageConfiguration;
	/**
	 * Disallow unserializable expressions in Qwik dollar ($) scopes.
	 * See https://biomejs.dev/linter/rules/use-qwik-valid-lexical-scope
	 */
	useQwikValidLexicalScope?: UseQwikValidLexicalScopeConfiguration;
	/**
	 * Require functions with the "use server" directive to be async.
	 * See https://biomejs.dev/linter/rules/use-react-async-server-function
	 */
	useReactAsyncServerFunction?: UseReactAsyncServerFunctionConfiguration;
	/**
	 * Ensure that platform-specific React Native components are only imported in files named for that platform.
	 * See https://biomejs.dev/linter/rules/use-react-native-platform-components
	 */
	useReactNativePlatformComponents?: UseReactNativePlatformComponentsConfiguration;
	/**
	 * Enforce JSDoc comment lines to start with a single asterisk, except for the first one.
	 * See https://biomejs.dev/linter/rules/use-single-js-doc-asterisk
	 */
	useSingleJsDocAsterisk?: UseSingleJsDocAsteriskConfiguration;
	/**
	 * Disallow static id values on elements outside SVG contexts.
	 * See https://biomejs.dev/linter/rules/use-unique-element-ids
	 */
	useUniqueElementIds?: UseUniqueElementIdsConfiguration;
	/**
	 * Enforce "for" loop update clause moving the counter in the right direction.
	 * See https://biomejs.dev/linter/rules/use-valid-for-direction
	 */
	useValidForDirection?: UseValidForDirectionConfiguration;
	/**
	 * This rule checks that the result of a typeof expression is compared to a valid value.
	 * See https://biomejs.dev/linter/rules/use-valid-typeof
	 */
	useValidTypeof?: UseValidTypeofConfiguration;
	/**
	 * Enforce that elements using v-for also specify a unique key.
	 * See https://biomejs.dev/linter/rules/use-vue-v-for-key
	 */
	useVueVForKey?: UseVueVForKeyConfiguration;
	/**
	 * Enforce valid Vue \<template> root usage.
	 * See https://biomejs.dev/linter/rules/use-vue-valid-template-root
	 */
	useVueValidTemplateRoot?: UseVueValidTemplateRootConfiguration;
	/**
	 * Forbids v-bind directives with missing values or invalid modifiers.
	 * See https://biomejs.dev/linter/rules/use-vue-valid-v-bind
	 */
	useVueValidVBind?: UseVueValidVBindConfiguration;
	/**
	 * Enforce valid v-cloak Vue directives.
	 * See https://biomejs.dev/linter/rules/use-vue-valid-v-cloak
	 */
	useVueValidVCloak?: UseVueValidVCloakConfiguration;
	/**
	 * Enforce valid usage of v-else.
	 * See https://biomejs.dev/linter/rules/use-vue-valid-v-else
	 */
	useVueValidVElse?: UseVueValidVElseConfiguration;
	/**
	 * Enforce valid v-else-if directives.
	 * See https://biomejs.dev/linter/rules/use-vue-valid-v-else-if
	 */
	useVueValidVElseIf?: UseVueValidVElseIfConfiguration;
	/**
	 * Enforces valid v-for directives in Vue templates.
	 * See https://biomejs.dev/linter/rules/use-vue-valid-v-for
	 */
	useVueValidVFor?: UseVueValidVForConfiguration;
	/**
	 * Enforce valid v-html directives.
	 * See https://biomejs.dev/linter/rules/use-vue-valid-v-html
	 */
	useVueValidVHtml?: UseVueValidVHtmlConfiguration;
	/**
	 * Enforces valid v-if usage for Vue templates.
	 * See https://biomejs.dev/linter/rules/use-vue-valid-v-if
	 */
	useVueValidVIf?: UseVueValidVIfConfiguration;
	/**
	 * Enforce valid v-on directives with proper arguments, modifiers, and handlers.
	 * See https://biomejs.dev/linter/rules/use-vue-valid-v-on
	 */
	useVueValidVOn?: UseVueValidVOnConfiguration;
	/**
	 * Enforce valid v-once Vue directives.
	 * See https://biomejs.dev/linter/rules/use-vue-valid-v-once
	 */
	useVueValidVOnce?: UseVueValidVOnceConfiguration;
	/**
	 * Enforce valid v-pre Vue directives.
	 * See https://biomejs.dev/linter/rules/use-vue-valid-v-pre
	 */
	useVueValidVPre?: UseVueValidVPreConfiguration;
	/**
	 * Enforce valid v-text Vue directives.
	 * See https://biomejs.dev/linter/rules/use-vue-valid-v-text
	 */
	useVueValidVText?: UseVueValidVTextConfiguration;
	/**
	 * Require generator functions to contain yield.
	 * See https://biomejs.dev/linter/rules/use-yield
	 */
	useYield?: UseYieldConfiguration;
}
/**
 * Configures all rules in one lint group.
 */
export interface Nursery {
	/**
	 * Disallow bitwise operators where a logical operator was likely intended.
	 * See https://biomejs.dev/linter/rules/no-accidental-bitwise-operators
	 */
	noAccidentalBitwiseOperators?: NoAccidentalBitwiseOperatorsConfiguration;
	/**
	 * Disallow AMD require() and define() calls.
	 * See https://biomejs.dev/linter/rules/no-amd
	 */
	noAmd?: NoAmdConfiguration;
	/**
	 * Disallow the use of arguments.caller and arguments.callee.
	 * See https://biomejs.dev/linter/rules/no-arguments-caller-or-callee
	 */
	noArgumentsCallerOrCallee?: NoArgumentsCallerOrCalleeConfiguration;
	/**
	 * Disallow using the delete operator on array elements.
	 * See https://biomejs.dev/linter/rules/no-array-delete
	 */
	noArrayDelete?: NoArrayDeleteConfiguration;
	/**
	 * Disallow calling array methods on the arguments object.
	 * See https://biomejs.dev/linter/rules/no-array-methods-on-arguments
	 */
	noArrayMethodsOnArguments?: NoArrayMethodsOnArgumentsConfiguration;
	/**
	 * Disallow the reduce() and reduceRight() array methods.
	 * See https://biomejs.dev/linter/rules/no-array-reduce
	 */
	noArrayReduce?: NoArrayReduceConfiguration;
	/**
	 * Prefer toReversed() over reverse().
	 * See https://biomejs.dev/linter/rules/no-array-reverse
	 */
	noArrayReverse?: NoArrayReverseConfiguration;
	/**
	 * Disallow sorting an array only to read its smallest or largest value.
	 * See https://biomejs.dev/linter/rules/no-array-sort-for-min-max
	 */
	noArraySortForMinMax?: NoArraySortForMinMaxConfiguration;
	/**
	 * Disallow runtime default exports in Astro component frontmatter.
	 * See https://biomejs.dev/linter/rules/no-astro-component-default-export
	 */
	noAstroComponentDefaultExport?: NoAstroComponentDefaultExportConfiguration;
	/**
	 * Disallow conflicting content sources on Astro elements.
	 * See https://biomejs.dev/linter/rules/no-astro-conflicting-set-directives
	 */
	noAstroConflictingSetDirectives?: NoAstroConflictingSetDirectivesConfiguration;
	/**
	 * Disallow the use of Astro's set:html directive.
	 * See https://biomejs.dev/linter/rules/no-astro-set-html-directive
	 */
	noAstroSetHtmlDirective?: NoAstroSetHtmlDirectiveConfiguration;
	/**
	 * Disallow async functions as .finally() callbacks.
	 * See https://biomejs.dev/linter/rules/no-async-promise-finally
	 */
	noAsyncPromiseFinally?: NoAsyncPromiseFinallyConfiguration;
	/**
	 * Disallow using await inside the array passed to Promise.all(), Promise.allSettled(), Promise.any(), or Promise.race().
	 * See https://biomejs.dev/linter/rules/no-await-in-promise-methods
	 */
	noAwaitInPromiseMethods?: NoAwaitInPromiseMethodsConfiguration;
	/**
	 * Require stringification to avoid values that only use the default object representation.
	 * See https://biomejs.dev/linter/rules/no-base-to-string
	 */
	noBaseToString?: NoBaseToStringConfiguration;
	/**
	 * Disallow sort comparators that return a boolean.
	 * See https://biomejs.dev/linter/rules/no-boolean-sort-comparator
	 */
	noBooleanSortComparator?: NoBooleanSortComparatorConfiguration;
	/**
	 * Disallow break statements inside nested loops and inside switch statements in loops.
	 * See https://biomejs.dev/linter/rules/no-break-in-nested-loop
	 */
	noBreakInNestedLoop?: NoBreakInNestedLoopConfiguration;
	/**
	 * Disallow the deprecated Buffer() constructor in Node.js.
	 * See https://biomejs.dev/linter/rules/no-buffer-constructor
	 */
	noBufferConstructor?: NoBufferConstructorConfiguration;
	/**
	 * Forbid the use of Bun builtin modules.
	 * See https://biomejs.dev/linter/rules/no-bun-modules
	 */
	noBunModules?: NoBunModulesConfiguration;
	/**
	 * Disallow converting a canvas to an image only to draw it onto another canvas.
	 * See https://biomejs.dev/linter/rules/no-canvas-to-image
	 */
	noCanvasToImage?: NoCanvasToImageConfiguration;
	/**
	 * Disallow chaining comparisons, as in a \< b \< c.
	 * See https://biomejs.dev/linter/rules/no-chained-comparison
	 */
	noChainedComparison?: NoChainedComparisonConfiguration;
	/**
	 * Disallow using square brackets to read, write, or delete the entries of a Map, Set, WeakMap, or WeakSet.
	 * See https://biomejs.dev/linter/rules/no-collection-bracket-access
	 */
	noCollectionBracketAccess?: NoCollectionBracketAccessConfiguration;
	/**
	 * Disallow splice() and toSpliced() calls that are harder to read than the operation they perform.
	 * See https://biomejs.dev/linter/rules/no-confusing-array-splice
	 */
	noConfusingArraySplice?: NoConfusingArraySpliceConfiguration;
	/**
	 * Disallow leading and trailing spaces in console method arguments.
	 * See https://biomejs.dev/linter/rules/no-console-spaces
	 */
	noConsoleSpaces?: NoConsoleSpacesConfiguration;
	/**
	 * Disallow conditions that are always true, can never be true, or contain a check with no effect.
	 * See https://biomejs.dev/linter/rules/no-constant-comparisons
	 */
	noConstantComparisons?: NoConstantComparisonsConfiguration;
	/**
	 * Disallow loading every result of a Convex database query with .collect().
	 * See https://biomejs.dev/linter/rules/no-convex-collect-in-query
	 */
	noConvexCollectInQuery?: NoConvexCollectInQueryConfiguration;
	/**
	 * Disallow Convex database indexes whose fields are the first fields of another index on the same table.
	 * See https://biomejs.dev/linter/rules/no-convex-duplicate-indexes
	 */
	noConvexDuplicateIndexes?: NoConvexDuplicateIndexesConfiguration;
	/**
	 * Require the object syntax when registering Convex queries, mutations, and actions.
	 * See https://biomejs.dev/linter/rules/no-convex-old-registered-function-syntax
	 */
	noConvexOldRegisteredFunctionSyntax?: NoConvexOldRegisteredFunctionSyntaxConfiguration;
	/**
	 * Disallow process.env in Convex functions.
	 * See https://biomejs.dev/linter/rules/no-convex-process-env
	 */
	noConvexProcessEnv?: NoConvexProcessEnvConfiguration;
	/**
	 * Disallow calling .filter() on a Convex database query.
	 * See https://biomejs.dev/linter/rules/no-convex-query-filter
	 */
	noConvexQueryFilter?: NoConvexQueryFilterConfiguration;
	/**
	 * Disallow reading the current time or generating random values in Convex queries.
	 * See https://biomejs.dev/linter/rules/no-convex-time-or-random-in-queries
	 */
	noConvexTimeOrRandomInQueries?: NoConvexTimeOrRandomInQueriesConfiguration;
	/**
	 * Disallow scheduling Convex cron jobs at the start of the hour.
	 * See https://biomejs.dev/linter/rules/no-convex-top-of-hour-crons
	 */
	noConvexTopOfHourCrons?: NoConvexTopOfHourCronsConfiguration;
	/**
	 * Disallow importing Node.js runtime files from Convex runtime files.
	 * See https://biomejs.dev/linter/rules/no-convex-wrong-runtime-imports
	 */
	noConvexWrongRuntimeImports?: NoConvexWrongRuntimeImportsConfiguration;
	/**
	 * Disallow names that start or end with an underscore.
	 * See https://biomejs.dev/linter/rules/no-dangling-underscore
	 */
	noDanglingUnderscore?: NoDanglingUnderscoreConfiguration;
	/**
	 * Disallow declaring a variable before an early exit when the variable is only used after it.
	 * See https://biomejs.dev/linter/rules/no-declarations-before-early-exit
	 */
	noDeclarationsBeforeEarlyExit?: NoDeclarationsBeforeEarlyExitConfiguration;
	/**
	 * Discourages the disabled attribute on form controls and on elements that act as buttons.
	 * See https://biomejs.dev/linter/rules/no-disabled-attribute
	 */
	noDisabledAttribute?: NoDisabledAttributeConfiguration;
	/**
	 * Disallow two comparisons of the same values that can be combined into one.
	 * See https://biomejs.dev/linter/rules/no-double-comparison
	 */
	noDoubleComparison?: NoDoubleComparisonConfiguration;
	/**
	 * Disallow using a Drizzle ORM instance inside its own transaction callback.
	 * See https://biomejs.dev/linter/rules/no-drizzle-db-object-inside-transaction
	 */
	noDrizzleDbObjectInsideTransaction?: NoDrizzleDbObjectInsideTransactionConfiguration;
	/**
	 * Disallow exporting the same name more than once.
	 * See https://biomejs.dev/linter/rules/no-duplicate-exports
	 */
	noDuplicateExports?: NoDuplicateExportsConfiguration;
	/**
	 * Disallow two branches next to each other in an if statement from running the same code.
	 * See https://biomejs.dev/linter/rules/no-duplicate-if-branches
	 */
	noDuplicateIfBranches?: NoDuplicateIfBranchesConfiguration;
	/**
	 * Disallow using the same operand on both sides of && or ||.
	 * See https://biomejs.dev/linter/rules/no-duplicate-logical-operands
	 */
	noDuplicateLogicalOperands?: NoDuplicateLogicalOperandsConfiguration;
	/**
	 * Disallow two keys with the same name inside YAML maps.
	 * See https://biomejs.dev/linter/rules/no-duplicate-map-keys
	 */
	noDuplicateMapKeys?: NoDuplicateMapKeysConfiguration;
	/**
	 * Disallow duplicate types in union and intersection types.
	 * See https://biomejs.dev/linter/rules/no-duplicate-type-constituents
	 */
	noDuplicateTypeConstituents?: NoDuplicateTypeConstituentsConfiguration;
	/**
	 * Disallow using the delete operator with a property name that is computed at runtime.
	 * See https://biomejs.dev/linter/rules/no-dynamic-delete
	 */
	noDynamicDelete?: NoDynamicDeleteConfiguration;
	/**
	 * Disallow require() calls whose module name isn't a fixed string.
	 * See https://biomejs.dev/linter/rules/no-dynamic-require
	 */
	noDynamicRequire?: NoDynamicRequireConfiguration;
	/**
	 * Disallow .map() and .filter() calls in the header of for...of loops.
	 * See https://biomejs.dev/linter/rules/no-eager-array-methods-in-loops
	 */
	noEagerArrayMethodsInLoops?: NoEagerArrayMethodsInLoopsConfiguration;
	/**
	 * Disallow operations with zero that always result in zero.
	 * See https://biomejs.dev/linter/rules/no-erasing-operation
	 */
	noErasingOperation?: NoErasingOperationConfiguration;
	/**
	 * Enforce a maximum depth that blocks can be nested.
	 * See https://biomejs.dev/linter/rules/no-excessive-nested-blocks
	 */
	noExcessiveNestedBlocks?: NoExcessiveNestedBlocksConfiguration;
	/**
	 * Enforce a maximum depth for calls nested inside the arguments of other calls.
	 * See https://biomejs.dev/linter/rules/no-excessive-nested-calls
	 */
	noExcessiveNestedCalls?: NoExcessiveNestedCallsConfiguration;
	/**
	 * Limit how complex selectors can be, and disallow chosen parts of selectors.
	 * See https://biomejs.dev/linter/rules/no-excessive-selector-complexity
	 */
	noExcessiveSelectorComplexity?: NoExcessiveSelectorComplexityConfiguration;
	/**
	 * Enforce a maximum number of statements allowed in a function.
	 * See https://biomejs.dev/linter/rules/no-excessive-statements-per-function
	 */
	noExcessiveStatementsPerFunction?: NoExcessiveStatementsPerFunctionConfiguration;
	/**
	 * Disallow toHaveBeenCalledOnce() in favor of toHaveBeenCalledTimes(1).
	 * See https://biomejs.dev/linter/rules/no-expect-to-have-been-called-once
	 */
	noExpectToHaveBeenCalledOnce?: NoExpectToHaveBeenCalledOnceConfiguration;
	/**
	 * Disallow extending the prototype of built-in objects.
	 * See https://biomejs.dev/linter/rules/no-extend-native
	 */
	noExtendNative?: NoExtendNativeConfiguration;
	/**
	 * Require Promise-like statements to be handled appropriately.
	 * See https://biomejs.dev/linter/rules/no-floating-promises
	 */
	noFloatingPromises?: NoFloatingPromisesConfiguration;
	/**
	 * Disallow wildcard permissions in a GitHub Actions workflow.
	 * See https://biomejs.dev/linter/rules/no-github-actions-workflow-wildcard-permissions
	 */
	noGithubActionsWorkflowWildcardPermissions?: NoGithubActionsWorkflowWildcardPermissionsConfiguration;
	/**
	 * Disallow changing a value right after it is created.
	 * See https://biomejs.dev/linter/rules/no-immediate-mutation
	 */
	noImmediateMutation?: NoImmediateMutationConfiguration;
	/**
	 * Disallow the use of eval()-like methods.
	 * See https://biomejs.dev/linter/rules/no-implied-eval
	 */
	noImpliedEval?: NoImpliedEvalConfiguration;
	/**
	 * Disallow unreliable instanceof checks against built-in constructors.
	 * See https://biomejs.dev/linter/rules/no-instanceof-builtins
	 */
	noInstanceofBuiltins?: NoInstanceofBuiltinsConfiguration;
	/**
	 * Disallow a request body in fetch() and new Request() when the method is GET or HEAD.
	 * See https://biomejs.dev/linter/rules/no-invalid-fetch-options
	 */
	noInvalidFetchOptions?: NoInvalidFetchOptionsConfiguration;
	/**
	 * Disallow invalid accept values on file inputs.
	 * See https://biomejs.dev/linter/rules/no-invalid-file-input-accept
	 */
	noInvalidFileInputAccept?: NoInvalidFileInputAcceptConfiguration;
	/**
	 * Checks that the initial-value of an @property rule follows the value format declared by its syntax.
	 * See https://biomejs.dev/linter/rules/no-invalid-property-init-value
	 */
	noInvalidPropertyInitValue?: NoInvalidPropertyInitValueConfiguration;
	/**
	 * Disallow passing a newly created function to removeEventListener().
	 * See https://biomejs.dev/linter/rules/no-invalid-remove-event-listener
	 */
	noInvalidRemoveEventListener?: NoInvalidRemoveEventListenerConfiguration;
	/**
	 * Disallow this in places where it is undefined.
	 * See https://biomejs.dev/linter/rules/no-invalid-this
	 */
	noInvalidThis?: NoInvalidThisConfiguration;
	/**
	 * Disallow Jasmine globals in Jest tests.
	 * See https://biomejs.dev/linter/rules/no-jasmine-globals
	 */
	noJasmineGlobals?: NoJasmineGlobalsConfiguration;
	/**
	 * Disallow specific object properties.
	 * See https://biomejs.dev/linter/rules/no-js-restricted-properties
	 */
	noJsRestrictedProperties?: NoJsRestrictedPropertiesConfiguration;
	/**
	 * Disallow unsafe JSON values that may cause interoperability issues.
	 * See https://biomejs.dev/linter/rules/no-json-unsafe-values
	 */
	noJsonUnsafeValues?: NoJsonUnsafeValuesConfiguration;
	/**
	 * Disallow reading event.currentTarget after the browser has finished handling the event.
	 * See https://biomejs.dev/linter/rules/no-late-current-target-access
	 */
	noLateCurrentTargetAccess?: NoLateCurrentTargetAccessConfiguration;
	/**
	 * Disallow calling preventDefault(), stopPropagation(), or stopImmediatePropagation() after the browser has finished handling the event.
	 * See https://biomejs.dev/linter/rules/no-late-event-control
	 */
	noLateEventControl?: NoLateEventControlConfiguration;
	/**
	 * Disallow unexplained numbers as the depth argument of Array.prototype.flat().
	 * See https://biomejs.dev/linter/rules/no-magic-array-flat-depth
	 */
	noMagicArrayFlatDepth?: NoMagicArrayFlatDepthConfiguration;
	/**
	 * Disallow spreading objects or arrays in the values returned by map() and flatMap() callbacks.
	 * See https://biomejs.dev/linter/rules/no-map-spread
	 */
	noMapSpread?: NoMapSpreadConfiguration;
	/**
	 * Disallow void when it does not discard a call's return value or a thenable.
	 * See https://biomejs.dev/linter/rules/no-meaningless-void-operator
	 */
	noMeaninglessVoidOperator?: NoMeaninglessVoidOperatorConfiguration;
	/**
	 * Disallow line breaks that look like the end of a statement but aren't.
	 * See https://biomejs.dev/linter/rules/no-misleading-line-breaks
	 */
	noMisleadingLineBreaks?: NoMisleadingLineBreaksConfiguration;
	/**
	 * Detect return type annotations that are misleadingly wider than what the implementation actually returns.
	 * See https://biomejs.dev/linter/rules/no-misleading-return-type
	 */
	noMisleadingReturnType?: NoMisleadingReturnTypeConfiguration;
	/**
	 * Require a getter's return type to be accepted by the setter of the same property.
	 * See https://biomejs.dev/linter/rules/no-mismatched-accessor-types
	 */
	noMismatchedAccessorTypes?: NoMismatchedAccessorTypesConfiguration;
	/**
	 * Use an empty value of the same type as the other branch when spreading a conditional expression into an array.
	 * See https://biomejs.dev/linter/rules/no-mismatched-array-spread-fallback
	 */
	noMismatchedArraySpreadFallback?: NoMismatchedArraySpreadFallbackConfiguration;
	/**
	 * Disallow checking a map for one key and then using a different key.
	 * See https://biomejs.dev/linter/rules/no-mismatched-map-key
	 */
	noMismatchedMapKey?: NoMismatchedMapKeyConfiguration;
	/**
	 * Require \<li> elements with an HTML element parent to be children of \<ul>, \<ol>, or \<menu>.
	 * See https://biomejs.dev/linter/rules/no-misplaced-list-elements
	 */
	noMisplacedListElements?: NoMisplacedListElementsConfiguration;
	/**
	 * Disallow Sass variables and function calls in custom property values without #{} interpolation.
	 * See https://biomejs.dev/linter/rules/no-missing-scss-interpolation
	 */
	noMissingScssInterpolation?: NoMissingScssInterpolationConfiguration;
	/**
	 * Disallow creating an error with new without throwing it.
	 * See https://biomejs.dev/linter/rules/no-missing-throw
	 */
	noMissingThrow?: NoMissingThrowConfiguration;
	/**
	 * Disallow Promises to be used in places where they are almost certainly a mistake.
	 * See https://biomejs.dev/linter/rules/no-misused-promises
	 */
	noMisusedPromises?: NoMisusedPromisesConfiguration;
	/**
	 * Disallow spreading values in ways that can cause unexpected results.
	 * See https://biomejs.dev/linter/rules/no-misused-spread
	 */
	noMisusedSpread?: NoMisusedSpreadConfiguration;
	/**
	 * Require return statements in a function to either always or never return a value.
	 * See https://biomejs.dev/linter/rules/no-mixed-returns
	 */
	noMixedReturns?: NoMixedReturnsConfiguration;
	/**
	 * Disallow exporting variables declared with let or var.
	 * See https://biomejs.dev/linter/rules/no-mutable-exports
	 */
	noMutableExports?: NoMutableExportsConfiguration;
	/**
	 * Disallow negating the result of Array#some() or Array#every().
	 * See https://biomejs.dev/linter/rules/no-negated-array-predicate
	 */
	noNegatedArrayPredicate?: NoNegatedArrayPredicateConfiguration;
	/**
	 * Disallow negating a whole equality comparison.
	 * See https://biomejs.dev/linter/rules/no-negated-comparison
	 */
	noNegatedComparison?: NoNegatedComparisonConfiguration;
	/**
	 * Disallow negated expressions on the left side of an equality check.
	 * See https://biomejs.dev/linter/rules/no-negation-in-equality-check
	 */
	noNegationInEqualityCheck?: NoNegationInEqualityCheckConfiguration;
	/**
	 * Disallow switch statements inside other switch statements.
	 * See https://biomejs.dev/linter/rules/no-nested-switch
	 */
	noNestedSwitch?: NoNestedSwitchConfiguration;
	/**
	 * Disallow template literals inside other template literals.
	 * See https://biomejs.dev/linter/rules/no-nested-template-literals
	 */
	noNestedTemplateLiterals?: NoNestedTemplateLiteralsConfiguration;
	/**
	 * Disallow new Array() with a single argument.
	 * See https://biomejs.dev/linter/rules/no-new-array
	 */
	noNewArray?: NoNewArrayConfiguration;
	/**
	 * Disallow calling require with the new operator.
	 * See https://biomejs.dev/linter/rules/no-new-require
	 */
	noNewRequire?: NoNewRequireConfiguration;
	/**
	 * Disallow disabling zoom with user-scalable=no in the \<meta name="viewport"> element.
	 * See https://biomejs.dev/linter/rules/no-non-scalable-viewport
	 */
	noNonScalableViewport?: NoNonScalableViewportConfiguration;
	/**
	 * Disallow the use of the null literal.
	 * See https://biomejs.dev/linter/rules/no-null
	 */
	noNull?: NoNullConfiguration;
	/**
	 * Disallow number method arguments that are outside the range the method accepts.
	 * See https://biomejs.dev/linter/rules/no-number-argument-out-of-range
	 */
	noNumberArgumentOutOfRange?: NoNumberArgumentOutOfRangeConfiguration;
	/**
	 * Disallow calling Object without arguments to create an empty object.
	 * See https://biomejs.dev/linter/rules/no-object-constructor
	 */
	noObjectConstructor?: NoObjectConstructorConfiguration;
	/**
	 * Disallow comparing a value with an empty object {} or an empty array \[].
	 * See https://biomejs.dev/linter/rules/no-object-literal-comparison
	 */
	noObjectLiteralComparison?: NoObjectLiteralComparisonConfiguration;
	/**
	 * Disallow obsolete attributes on HTML elements.
	 * See https://biomejs.dev/linter/rules/no-obsolete-attributes
	 */
	noObsoleteAttributes?: NoObsoleteAttributesConfiguration;
	/**
	 * Disallow obsolete HTML elements.
	 * See https://biomejs.dev/linter/rules/no-obsolete-tags
	 */
	noObsoleteTags?: NoObsoleteTagsConfiguration;
	/**
	 * Disallow numbers written with an extra leading zero.
	 * See https://biomejs.dev/linter/rules/no-octal
	 */
	noOctal?: NoOctalConfiguration;
	/**
	 * Disallow using variables, this, and super from outside an isolated function.
	 * See https://biomejs.dev/linter/rules/no-outer-scope-in-isolated-functions
	 */
	noOuterScopeInIsolatedFunctions?: NoOuterScopeInIsolatedFunctionsConfiguration;
	/**
	 * Disallow building file paths and URLs by joining strings to __dirname, __filename, or import.meta values.
	 * See https://biomejs.dev/linter/rules/no-path-concat
	 */
	noPathConcat?: NoPathConcatConfiguration;
	/**
	 * Disallow selecting Playwright elements by position with first(), last(), and nth().
	 * See https://biomejs.dev/linter/rules/no-playwright-nth-methods
	 */
	noPlaywrightNthMethods?: NoPlaywrightNthMethodsConfiguration;
	/**
	 * Disallow using variables from outside the function passed to page.evaluate() and page.addInitScript().
	 * See https://biomejs.dev/linter/rules/no-playwright-unsafe-references
	 */
	noPlaywrightUnsafeReferences?: NoPlaywrightUnsafeReferencesConfiguration;
	/**
	 * Disallow the use of process.exit().
	 * See https://biomejs.dev/linter/rules/no-process-exit
	 */
	noProcessExit?: NoProcessExitConfiguration;
	/**
	 * Disallow returning values from the function passed to new Promise().
	 * See https://biomejs.dev/linter/rules/no-promise-executor-return
	 */
	noPromiseExecutorReturn?: NoPromiseExecutorReturnConfiguration;
	/**
	 * Disallow pseudo-elements inside :is(), :where(), :not() and :has().
	 * See https://biomejs.dev/linter/rules/no-pseudo-element-in-functional-pseudo-class
	 */
	noPseudoElementInFunctionalPseudoClass?: NoPseudoElementInFunctionalPseudoClassConfiguration;
	/**
	 * Disallow mutating this.state directly in React class components.
	 * See https://biomejs.dev/linter/rules/no-react-direct-state-mutation
	 */
	noReactDirectStateMutation?: NoReactDirectStateMutationConfiguration;
	/**
	 * Disallow array, object, and function values as default props in React components.
	 * See https://biomejs.dev/linter/rules/no-react-object-type-as-default-prop
	 */
	noReactObjectTypeAsDefaultProp?: NoReactObjectTypeAsDefaultPropConfiguration;
	/**
	 * Disallow members of union and intersection types that have no effect.
	 * See https://biomejs.dev/linter/rules/no-redundant-type-constituents
	 */
	noRedundantTypeConstituents?: NoRedundantTypeConstituentsConfiguration;
	/**
	 * Disallow dependencies that are known to have better alternatives.
	 * See https://biomejs.dev/linter/rules/no-restricted-dependencies
	 */
	noRestrictedDependencies?: NoRestrictedDependenciesConfiguration;
	/**
	 * Disallow using the return value of Array.prototype.push() and Array.prototype.unshift().
	 * See https://biomejs.dev/linter/rules/no-return-array-push
	 */
	noReturnArrayPush?: NoReturnArrayPushConfiguration;
	/**
	 * Disallow return statements in Promise.prototype.finally() callbacks.
	 * See https://biomejs.dev/linter/rules/no-return-in-finally
	 */
	noReturnInFinally?: NoReturnInFinallyConfiguration;
	/**
	 * Disallow return statements in tests.
	 * See https://biomejs.dev/linter/rules/no-return-in-test
	 */
	noReturnInTest?: NoReturnInTestConfiguration;
	/**
	 * Disallow the deprecated Sass functions that read one channel of a color.
	 * See https://biomejs.dev/linter/rules/no-scss-deprecated-color-functions
	 */
	noScssDeprecatedColorFunctions?: NoScssDeprecatedColorFunctionsConfiguration;
	/**
	 * Disallow comparing values to null in Sass @if conditions.
	 * See https://biomejs.dev/linter/rules/no-scss-null-comparison
	 */
	noScssNullComparison?: NoScssNullComparisonConfiguration;
	/**
	 * Forbid a module from importing itself.
	 * See https://biomejs.dev/linter/rules/no-self-import
	 */
	noSelfImport?: NoSelfImportConfiguration;
	/**
	 * Disallow nesting a cascade layer inside a layer with the same name.
	 * See https://biomejs.dev/linter/rules/no-self-nested-layer
	 */
	noSelfNestedLayer?: NoSelfNestedLayerConfiguration;
	/**
	 * Disallow the same code at the start or end of every branch of an if statement.
	 * See https://biomejs.dev/linter/rules/no-shared-branch-code
	 */
	noSharedBranchCode?: NoSharedBranchCodeConfiguration;
	/**
	 * Disallow animation and transition times that are shorter than a configured minimum.
	 * See https://biomejs.dev/linter/rules/no-short-time-values
	 */
	noShortTimeValues?: NoShortTimeValuesConfiguration;
	/**
	 * Disallow passing an array with a single element to Promise.all(), Promise.any(), or Promise.race().
	 * See https://biomejs.dev/linter/rules/no-single-promise-in-promise-methods
	 */
	noSinglePromiseInPromiseMethods?: NoSinglePromiseInPromiseMethodsConfiguration;
	/**
	 * Disallow early returns in Solid components.
	 * See https://biomejs.dev/linter/rules/no-solid-early-return
	 */
	noSolidEarlyReturn?: NoSolidEarlyReturnConfiguration;
	/**
	 * Disallow subtracting two values only to compare the result with 0.
	 * See https://biomejs.dev/linter/rules/no-subtraction-comparison
	 */
	noSubtractionComparison?: NoSubtractionComparisonConfiguration;
	/**
	 * Disallow addEventListener in Svelte files.
	 * See https://biomejs.dev/linter/rules/no-svelte-add-event-listener
	 */
	noSvelteAddEventListener?: NoSvelteAddEventListenerConfiguration;
	/**
	 * Disallow passing async functions to Svelte stores.
	 * See https://biomejs.dev/linter/rules/no-svelte-async-store
	 */
	noSvelteAsyncStore?: NoSvelteAsyncStoreConfiguration;
	/**
	 * Disallow the use of Svelte's {@debug} tag.
	 * See https://biomejs.dev/linter/rules/no-svelte-at-debug-tags
	 */
	noSvelteAtDebugTags?: NoSvelteAtDebugTagsConfiguration;
	/**
	 * Disallow the use of Svelte's {@html} tag.
	 * See https://biomejs.dev/linter/rules/no-svelte-at-html-tags
	 */
	noSvelteAtHtmlTags?: NoSvelteAtHtmlTagsConfiguration;
	/**
	 * Disallow bind:value on checkbox and radio inputs.
	 * See https://biomejs.dev/linter/rules/no-svelte-bind-value-on-checkable-inputs
	 */
	noSvelteBindValueOnCheckableInputs?: NoSvelteBindValueOnCheckableInputsConfiguration;
	/**
	 * Disallow Svelte's class: directive.
	 * See https://biomejs.dev/linter/rules/no-svelte-class-directive
	 */
	noSvelteClassDirective?: NoSvelteClassDirectiveConfiguration;
	/**
	 * Disallow declaring Svelte component props with export let.
	 * See https://biomejs.dev/linter/rules/no-svelte-export-let
	 */
	noSvelteExportLet?: NoSvelteExportLetConfiguration;
	/**
	 * Disallow ignoring the function returned by a store's subscribe() method.
	 * See https://biomejs.dev/linter/rules/no-svelte-ignored-unsubscribe
	 */
	noSvelteIgnoredUnsubscribe?: NoSvelteIgnoredUnsubscribeConfiguration;
	/**
	 * Disallow the use of the $inspect rune.
	 * See https://biomejs.dev/linter/rules/no-svelte-inspect
	 */
	noSvelteInspect?: NoSvelteInspectConfiguration;
	/**
	 * Disallow importing from svelte/internal.
	 * See https://biomejs.dev/linter/rules/no-svelte-internal
	 */
	noSvelteInternal?: NoSvelteInternalConfiguration;
	/**
	 * Disallow legacy Svelte {@const} tags.
	 * See https://biomejs.dev/linter/rules/no-svelte-legacy-const
	 */
	noSvelteLegacyConst?: NoSvelteLegacyConstConfiguration;
	/**
	 * Disallow objects, arrays, functions, and classes in Svelte text mustaches.
	 * See https://biomejs.dev/linter/rules/no-svelte-object-in-text-mustaches
	 */
	noSvelteObjectInTextMustaches?: NoSvelteObjectInTextMustachesConfiguration;
	/**
	 * Disallow unnecessary $state wrapping of reactive classes.
	 * See https://biomejs.dev/linter/rules/no-svelte-unnecessary-state-wrap
	 */
	noSvelteUnnecessaryStateWrap?: NoSvelteUnnecessaryStateWrapConfiguration;
	/**
	 * Disallow $derived.by() when $derived() is sufficient.
	 * See https://biomejs.dev/linter/rules/no-svelte-useless-derived-by
	 */
	noSvelteUselessDerivedBy?: NoSvelteUselessDerivedByConfiguration;
	/**
	 * Disallow calling synchronous methods, such as fs.readFileSync().
	 * See https://biomejs.dev/linter/rules/no-sync-methods
	 */
	noSyncMethods?: NoSyncMethodsConfiguration;
	/**
	 * Disallow arbitrary values in Tailwind CSS utility classes.
	 * See https://biomejs.dev/linter/rules/no-tailwind-arbitrary-value
	 */
	noTailwindArbitraryValue?: NoTailwindArbitraryValueConfiguration;
	/**
	 * Disallow Tailwind CSS classes that set the same CSS properties on an element.
	 * See https://biomejs.dev/linter/rules/no-tailwind-conflicting-classes
	 */
	noTailwindConflictingClasses?: NoTailwindConflictingClassesConfiguration;
	/**
	 * Disallow the leading ! important modifier in Tailwind CSS classes.
	 * See https://biomejs.dev/linter/rules/no-tailwind-legacy-important
	 */
	noTailwindLegacyImportant?: NoTailwindLegacyImportantConfiguration;
	/**
	 * Disallow Tailwind CSS utility classes that Tailwind CSS only keeps for backward compatibility.
	 * See https://biomejs.dev/linter/rules/no-tailwind-legacy-utilities
	 */
	noTailwindLegacyUtilities?: NoTailwindLegacyUtilitiesConfiguration;
	/**
	 * Disallow Tailwind CSS utility classes that use raw palette colors.
	 * See https://biomejs.dev/linter/rules/no-tailwind-raw-colors
	 */
	noTailwindRawColors?: NoTailwindRawColorsConfiguration;
	/**
	 * Disallow Tailwind CSS classes and variants that your project doesn't allow.
	 * See https://biomejs.dev/linter/rules/no-tailwind-restricted-classes
	 */
	noTailwindRestrictedClasses?: NoTailwindRestrictedClassesConfiguration;
	/**
	 * Disallow Tailwind utilities that override the appearance of components.
	 * See https://biomejs.dev/linter/rules/no-tailwind-restyled-components
	 */
	noTailwindRestyledComponents?: NoTailwindRestyledComponentsConfiguration;
	/**
	 * Disallow rest destructuring and object spread on TanStack Query results.
	 * See https://biomejs.dev/linter/rules/no-tanstack-query-rest-destructuring
	 */
	noTanstackQueryRestDestructuring?: NoTanstackQueryRestDestructuringConfiguration;
	/**
	 * Disallow using the result of a TanStack Query hook as a React hook dependency.
	 * See https://biomejs.dev/linter/rules/no-tanstack-query-unstable-deps
	 */
	noTanstackQueryUnstableDeps?: NoTanstackQueryUnstableDepsConfiguration;
	/**
	 * Disallow TanStack Query functions that don't return any data.
	 * See https://biomejs.dev/linter/rules/no-tanstack-query-void-query-fn
	 */
	noTanstackQueryVoidQueryFn?: NoTanstackQueryVoidQueryFnConfiguration;
	/**
	 * Disallow using test APIs as global variables.
	 * See https://biomejs.dev/linter/rules/no-test-globals
	 */
	noTestGlobals?: NoTestGlobalsConfiguration;
	/**
	 * Disallow setup and teardown hooks in tests.
	 * See https://biomejs.dev/linter/rules/no-test-hooks
	 */
	noTestHooks?: NoTestHooksConfiguration;
	/**
	 * Disallow this outside of classes.
	 * See https://biomejs.dev/linter/rules/no-this-outside-of-class
	 */
	noThisOutsideOfClass?: NoThisOutsideOfClassConfiguration;
	/**
	 * Disallow triple-slash reference comments that can be replaced by imports.
	 * See https://biomejs.dev/linter/rules/no-triple-slash-reference
	 */
	noTripleSlashReference?: NoTripleSlashReferenceConfiguration;
	/**
	 * Reports CSS class names in HTML class attributes that are not defined in any \<style> block or linked stylesheet available to the file.
	 * See https://biomejs.dev/linter/rules/no-undeclared-classes
	 */
	noUndeclaredClasses?: NoUndeclaredClassesConfiguration;
	/**
	 * Disallow undeclared CSS custom properties in inline styles.
	 * See https://biomejs.dev/linter/rules/no-undeclared-custom-properties
	 */
	noUndeclaredCustomProperties?: NoUndeclaredCustomPropertiesConfiguration;
	/**
	 * Disallow array methods with callbacks on arrays that only have empty slots.
	 * See https://biomejs.dev/linter/rules/no-uninvoked-array-callback
	 */
	noUninvokedArrayCallback?: NoUninvokedArrayCallbackConfiguration;
	/**
	 * Disallow unknown descriptors in at-rules.
	 * See https://biomejs.dev/linter/rules/no-unknown-at-rule-descriptor
	 */
	noUnknownAtRuleDescriptor?: NoUnknownAtRuleDescriptorConfiguration;
	/**
	 * Disallow unknown values for media features.
	 * See https://biomejs.dev/linter/rules/no-unknown-media-feature-value
	 */
	noUnknownMediaFeatureValue?: NoUnknownMediaFeatureValueConfiguration;
	/**
	 * Disallow loop conditions whose variables are never modified in the loop.
	 * See https://biomejs.dev/linter/rules/no-unmodified-loop-condition
	 */
	noUnmodifiedLoopCondition?: NoUnmodifiedLoopConditionConfiguration;
	/**
	 * Disallow trim() before startsWith() or endsWith() when only one side of the string matters.
	 * See https://biomejs.dev/linter/rules/no-unnecessary-string-trim
	 */
	noUnnecessaryStringTrim?: NoUnnecessaryStringTrimConfiguration;
	/**
	 * Disallow complex expressions as the value that a for...of loop goes through.
	 * See https://biomejs.dev/linter/rules/no-unreadable-for-of-expression
	 */
	noUnreadableForOfExpression?: NoUnreadableForOfExpressionConfiguration;
	/**
	 * Disallow immediately called arrow functions whose body is wrapped in parentheses.
	 * See https://biomejs.dev/linter/rules/no-unreadable-iife
	 */
	noUnreadableIife?: NoUnreadableIifeConfiguration;
	/**
	 * Disallow default imports from modules that have no default export.
	 * See https://biomejs.dev/linter/rules/no-unresolved-default-import
	 */
	noUnresolvedDefaultImport?: NoUnresolvedDefaultImportConfiguration;
	/**
	 * Disallow allow-scripts together with allow-same-origin in an iframe sandbox.
	 * See https://biomejs.dev/linter/rules/no-unsafe-iframe-sandbox
	 */
	noUnsafeIframeSandbox?: NoUnsafeIframeSandboxConfiguration;
	/**
	 * Disallow accessing members of a value typed as any.
	 * See https://biomejs.dev/linter/rules/no-unsafe-member-access
	 */
	noUnsafeMemberAccess?: NoUnsafeMemberAccessConfiguration;
	/**
	 * Disallow + operations with operands that are known to be unsafe.
	 * See https://biomejs.dev/linter/rules/no-unsafe-plus-operands
	 */
	noUnsafePlusOperands?: NoUnsafePlusOperandsConfiguration;
	/**
	 * Disallow returning a value typed as any from a function.
	 * See https://biomejs.dev/linter/rules/no-unsafe-return
	 */
	noUnsafeReturn?: NoUnsafeReturnConfiguration;
	/**
	 * Disallow inserting values into SQL strings passed to the exec() and prepare() methods of node:sqlite databases.
	 * See https://biomejs.dev/linter/rules/no-unsafe-sqlite-interpolation
	 */
	noUnsafeSqliteInterpolation?: NoUnsafeSqliteInterpolationConfiguration;
	/**
	 * Disallow TypeScript type assertions other than const assertions.
	 * See https://biomejs.dev/linter/rules/no-unsafe-type-assertion
	 */
	noUnsafeTypeAssertion?: NoUnsafeTypeAssertionConfiguration;
	/**
	 * Require the operand of unary - to be a number or a bigint.
	 * See https://biomejs.dev/linter/rules/no-unsafe-unary-minus
	 */
	noUnsafeUnaryMinus?: NoUnsafeUnaryMinusConfiguration;
	/**
	 * Reports CSS class selectors that are never referenced in any JSX or HTML file.
	 * See https://biomejs.dev/linter/rules/no-unused-classes
	 */
	noUnusedClasses?: NoUnusedClassesConfiguration;
	/**
	 * Disallow assignments whose value is never read.
	 * See https://biomejs.dev/linter/rules/no-useless-assignment
	 */
	noUselessAssignment?: NoUselessAssignmentConfiguration;
	/**
	 * Disallow await on values that are never promises.
	 * See https://biomejs.dev/linter/rules/no-useless-await
	 */
	noUselessAwait?: NoUselessAwaitConfiguration;
	/**
	 * Disallow unnecessary .bind() calls on functions.
	 * See https://biomejs.dev/linter/rules/no-useless-bind
	 */
	noUselessBind?: NoUselessBindConfiguration;
	/**
	 * Disallow unnecessary .call() and .apply().
	 * See https://biomejs.dev/linter/rules/no-useless-call
	 */
	noUselessCall?: NoUselessCallConfiguration;
	/**
	 * Disallow calling .getTime() on a date before passing it to the Date constructor.
	 * See https://biomejs.dev/linter/rules/no-useless-date-get-time
	 */
	noUselessDateGetTime?: NoUselessDateGetTimeConfiguration;
	/**
	 * Disallow default values that can never be used.
	 * See https://biomejs.dev/linter/rules/no-useless-default-assignment
	 */
	noUselessDefaultAssignment?: NoUselessDefaultAssignmentConfiguration;
	/**
	 * Disallow empty object fallbacks when spreading a value into an object.
	 * See https://biomejs.dev/linter/rules/no-useless-fallback-in-spread
	 */
	noUselessFallbackInSpread?: NoUselessFallbackInSpreadConfiguration;
	/**
	 * Disallow checking the length of an array when the result doesn't depend on it.
	 * See https://biomejs.dev/linter/rules/no-useless-length-check
	 */
	noUselessLengthCheck?: NoUselessLengthCheckConfiguration;
	/**
	 * Disallow nested ternary expressions that can be merged into one.
	 * See https://biomejs.dev/linter/rules/no-useless-nested-ternary
	 */
	noUselessNestedTernary?: NoUselessNestedTernaryConfiguration;
	/**
	 * Disallow assigning a parameter property to itself in the constructor.
	 * See https://biomejs.dev/linter/rules/no-useless-parameter-property-assignment
	 */
	noUselessParameterPropertyAssignment?: NoUselessParameterPropertyAssignmentConfiguration;
	/**
	 * Disallow unnecessary namespace and enum qualifiers.
	 * See https://biomejs.dev/linter/rules/no-useless-qualifier
	 */
	noUselessQualifier?: NoUselessQualifierConfiguration;
	/**
	 * Disallow export * from a module that has no named exports.
	 * See https://biomejs.dev/linter/rules/no-useless-re-export-all
	 */
	noUselessReExportAll?: NoUselessReExportAllConfiguration;
	/**
	 * Disallow functions that return a call to themselves when a loop can do the same work.
	 * See https://biomejs.dev/linter/rules/no-useless-recursion
	 */
	noUselessRecursion?: NoUselessRecursionConfiguration;
	/**
	 * Disallow creating a Set that a Set method such as union() doesn't need.
	 * See https://biomejs.dev/linter/rules/no-useless-set-construction
	 */
	noUselessSetConstruction?: NoUselessSetConstructionConfiguration;
	/**
	 * Disallow splice() calls that have a simpler alternative.
	 * See https://biomejs.dev/linter/rules/no-useless-splice
	 */
	noUselessSplice?: NoUselessSpliceConfiguration;
	/**
	 * Disallow spread syntax that has no effect.
	 * See https://biomejs.dev/linter/rules/no-useless-spread
	 */
	noUselessSpread?: NoUselessSpreadConfiguration;
	/**
	 * Disallow type assertions that don't change the type of an expression.
	 * See https://biomejs.dev/linter/rules/no-useless-type-assertion
	 */
	noUselessTypeAssertion?: NoUselessTypeAssertionConfiguration;
	/**
	 * Disallow type conversions that do not change the type of an expression.
	 * See https://biomejs.dev/linter/rules/no-useless-type-conversion
	 */
	noUselessTypeConversion?: NoUselessTypeConversionConfiguration;
	/**
	 * Disallow asynchronous code in Vue computed properties.
	 * See https://biomejs.dev/linter/rules/no-vue-async-computed
	 */
	noVueAsyncComputed?: NoVueAsyncComputedConfiguration;
	/**
	 * Disallow default values for Boolean props in Vue components.
	 * See https://biomejs.dev/linter/rules/no-vue-boolean-default
	 */
	noVueBooleanDefault?: NoVueBooleanDefaultConfiguration;
	/**
	 * Disallow content inside elements whose content is replaced by v-html or v-text.
	 * See https://biomejs.dev/linter/rules/no-vue-child-content
	 */
	noVueChildContent?: NoVueChildContentConfiguration;
	/**
	 * Disallow using computed properties inside the data function of a Vue component.
	 * See https://biomejs.dev/linter/rules/no-vue-computed-properties-in-data
	 */
	noVueComputedPropertiesInData?: NoVueComputedPropertiesInDataConfiguration;
	/**
	 * Disallow calling a Vue computed property whose value is not a function.
	 * See https://biomejs.dev/linter/rules/no-vue-computed-property-call
	 */
	noVueComputedPropertyCall?: NoVueComputedPropertyCallConfiguration;
	/**
	 * Disallow content outside of the top-level blocks in Vue components.
	 * See https://biomejs.dev/linter/rules/no-vue-content-outside-block
	 */
	noVueContentOutsideBlock?: NoVueContentOutsideBlockConfiguration;
	/**
	 * Disallow default values in Vue's defineModel().
	 * See https://biomejs.dev/linter/rules/no-vue-define-model-default
	 */
	noVueDefineModelDefault?: NoVueDefineModelDefaultConfiguration;
	/**
	 * Disallow the deprecated Vue.config.keyCodes option.
	 * See https://biomejs.dev/linter/rules/no-vue-deprecated-config-key-codes
	 */
	noVueDeprecatedConfigKeyCodes?: NoVueDeprecatedConfigKeyCodesConfiguration;
	/**
	 * Disallow the $set and $delete functions that Vue 3 removed.
	 * See https://biomejs.dev/linter/rules/no-vue-deprecated-delete-set
	 */
	noVueDeprecatedDeleteSet?: NoVueDeprecatedDeleteSetConfiguration;
	/**
	 * Disallow the deprecated destroyed and beforeDestroy lifecycle hooks in Vue components.
	 * See https://biomejs.dev/linter/rules/no-vue-deprecated-destroyed-lifecycle
	 */
	noVueDeprecatedDestroyedLifecycle?: NoVueDeprecatedDestroyedLifecycleConfiguration;
	/**
	 * Disallow the Vue $on, $off, and $once instance methods.
	 * See https://biomejs.dev/linter/rules/no-vue-deprecated-events-api
	 */
	noVueDeprecatedEventsApi?: NoVueDeprecatedEventsApiConfiguration;
	/**
	 * Disallow the filter syntax that Vue 3 removed.
	 * See https://biomejs.dev/linter/rules/no-vue-deprecated-filter
	 */
	noVueDeprecatedFilter?: NoVueDeprecatedFilterConfiguration;
	/**
	 * Disallow the deprecated functional attribute on the \<template> of a Vue component.
	 * See https://biomejs.dev/linter/rules/no-vue-deprecated-functional-template
	 */
	noVueDeprecatedFunctionalTemplate?: NoVueDeprecatedFunctionalTemplateConfiguration;
	/**
	 * Disallow the is attribute on HTML elements in Vue templates.
	 * See https://biomejs.dev/linter/rules/no-vue-deprecated-html-element-is
	 */
	noVueDeprecatedHtmlElementIs?: NoVueDeprecatedHtmlElementIsConfiguration;
	/**
	 * Disallow the inline-template attribute on Vue components.
	 * See https://biomejs.dev/linter/rules/no-vue-deprecated-inline-template
	 */
	noVueDeprecatedInlineTemplate?: NoVueDeprecatedInlineTemplateConfiguration;
	/**
	 * Disallow the deprecated Vue $listeners API.
	 * See https://biomejs.dev/linter/rules/no-vue-deprecated-listeners
	 */
	noVueDeprecatedListeners?: NoVueDeprecatedListenersConfiguration;
	/**
	 * Disallow the deprecated model option in Vue components.
	 * See https://biomejs.dev/linter/rules/no-vue-deprecated-model-definition
	 */
	noVueDeprecatedModelDefinition?: NoVueDeprecatedModelDefinitionConfiguration;
	/**
	 * Disallow this in the default value function of a Vue prop.
	 * See https://biomejs.dev/linter/rules/no-vue-deprecated-props-default-this
	 */
	noVueDeprecatedPropsDefaultThis?: NoVueDeprecatedPropsDefaultThisConfiguration;
	/**
	 * Disallow the tag prop on RouterLink.
	 * See https://biomejs.dev/linter/rules/no-vue-deprecated-router-link-tag-prop
	 */
	noVueDeprecatedRouterLinkTagProp?: NoVueDeprecatedRouterLinkTagPropConfiguration;
	/**
	 * Disallow the scope attribute on \<template> elements in Vue templates.
	 * See https://biomejs.dev/linter/rules/no-vue-deprecated-scope-attribute
	 */
	noVueDeprecatedScopeAttribute?: NoVueDeprecatedScopeAttributeConfiguration;
	/**
	 * Disallow the deprecated Vue $scopedSlots API.
	 * See https://biomejs.dev/linter/rules/no-vue-deprecated-scoped-slots
	 */
	noVueDeprecatedScopedSlots?: NoVueDeprecatedScopedSlotsConfiguration;
	/**
	 * Disallow the deprecated slot attribute in Vue templates.
	 * See https://biomejs.dev/linter/rules/no-vue-deprecated-slot-attribute
	 */
	noVueDeprecatedSlotAttribute?: NoVueDeprecatedSlotAttributeConfiguration;
	/**
	 * Disallow the deprecated slot-scope attribute in Vue templates.
	 * See https://biomejs.dev/linter/rules/no-vue-deprecated-slot-scope
	 */
	noVueDeprecatedSlotScope?: NoVueDeprecatedSlotScopeConfiguration;
	/**
	 * Disallow the .sync modifier on Vue v-bind directives.
	 * See https://biomejs.dev/linter/rules/no-vue-deprecated-v-bind-sync
	 */
	noVueDeprecatedVBindSync?: NoVueDeprecatedVBindSyncConfiguration;
	/**
	 * Disallow the deprecated Vue v-is directive.
	 * See https://biomejs.dev/linter/rules/no-vue-deprecated-v-is
	 */
	noVueDeprecatedVIs?: NoVueDeprecatedVIsConfiguration;
	/**
	 * Disallow the .native modifier on Vue's v-on directive.
	 * See https://biomejs.dev/linter/rules/no-vue-deprecated-v-on-native-modifier
	 */
	noVueDeprecatedVOnNativeModifier?: NoVueDeprecatedVOnNativeModifierConfiguration;
	/**
	 * Disallow duplicate conditions in v-if / v-else-if chains.
	 * See https://biomejs.dev/linter/rules/no-vue-duplicate-v-else-if
	 */
	noVueDuplicateVElseIf?: NoVueDuplicateVElseIfConfiguration;
	/**
	 * Limit the number of props a Vue component can declare.
	 * See https://biomejs.dev/linter/rules/no-vue-excessive-props
	 */
	noVueExcessiveProps?: NoVueExcessivePropsConfiguration;
	/**
	 * Disallow export in \<script setup>.
	 * See https://biomejs.dev/linter/rules/no-vue-export-in-script-setup
	 */
	noVueExportInScriptSetup?: NoVueExportInScriptSetupConfiguration;
	/**
	 * Disallow calling expose() or defineExpose() after an await in setup().
	 * See https://biomejs.dev/linter/rules/no-vue-expose-after-await
	 */
	noVueExposeAfterAwait?: NoVueExposeAfterAwaitConfiguration;
	/**
	 * Disallow registering Vue lifecycle hooks after an await in setup().
	 * See https://biomejs.dev/linter/rules/no-vue-lifecycle-after-await
	 */
	noVueLifecycleAfterAwait?: NoVueLifecycleAfterAwaitConfiguration;
	/**
	 * Disallow \<template> elements in a Vue template that don't use v-if, v-else-if, v-else, v-for, or v-slot.
	 * See https://biomejs.dev/linter/rules/no-vue-lone-template
	 */
	noVueLoneTemplate?: NoVueLoneTemplateConfiguration;
	/**
	 * Disallow the mixins option in Vue components.
	 * See https://biomejs.dev/linter/rules/no-vue-mixin
	 */
	noVueMixin?: NoVueMixinConfiguration;
	/**
	 * Disallow more than one object in an array passed to :class.
	 * See https://biomejs.dev/linter/rules/no-vue-multiple-objects-in-class
	 */
	noVueMultipleObjectsInClass?: NoVueMultipleObjectsInClassConfiguration;
	/**
	 * Disallow passing more than one argument to a Vue slot.
	 * See https://biomejs.dev/linter/rules/no-vue-multiple-slot-args
	 */
	noVueMultipleSlotArgs?: NoVueMultipleSlotArgsConfiguration;
	/**
	 * Disallow changing the props of a Vue component.
	 * See https://biomejs.dev/linter/rules/no-vue-mutating-props
	 */
	noVueMutatingProps?: NoVueMutatingPropsConfiguration;
	/**
	 * Disallow negated conditions in v-if and v-else-if when a v-else branch follows.
	 * See https://biomejs.dev/linter/rules/no-vue-negation-else
	 */
	noVueNegationElse?: NoVueNegationElseConfiguration;
	/**
	 * Disallow reading the value of a Vue ref in a place where the read runs only once.
	 * See https://biomejs.dev/linter/rules/no-vue-ref-object-reactivity-loss
	 */
	noVueRefObjectReactivityLoss?: NoVueRefObjectReactivityLossConfiguration;
	/**
	 * Disallow props that are both required and have a default value.
	 * See https://biomejs.dev/linter/rules/no-vue-required-prop-with-default
	 */
	noVueRequiredPropWithDefault?: NoVueRequiredPropWithDefaultConfiguration;
	/**
	 * Disallow calling configured functions after an await in setup().
	 * See https://biomejs.dev/linter/rules/no-vue-restricted-call-after-await
	 */
	noVueRestrictedCallAfterAwait?: NoVueRestrictedCallAfterAwaitConfiguration;
	/**
	 * Disallow configured options in Vue components.
	 * See https://biomejs.dev/linter/rules/no-vue-restricted-component-options
	 */
	noVueRestrictedComponentOptions?: NoVueRestrictedComponentOptionsConfiguration;
	/**
	 * Disallow configured event listeners in v-on directives.
	 * See https://biomejs.dev/linter/rules/no-vue-restricted-v-on
	 */
	noVueRestrictedVOn?: NoVueRestrictedVOnConfiguration;
	/**
	 * Disallow v-if on the root element of a Vue component template.
	 * See https://biomejs.dev/linter/rules/no-vue-root-v-if
	 */
	noVueRootVIf?: NoVueRootVIfConfiguration;
	/**
	 * Disallow Vue component events named after built-in browser events.
	 * See https://biomejs.dev/linter/rules/no-vue-shadow-native-events
	 */
	noVueShadowNativeEvents?: NoVueShadowNativeEventsConfiguration;
	/**
	 * Disallow changing state inside Vue computed properties.
	 * See https://biomejs.dev/linter/rules/no-vue-side-effects-in-computed
	 */
	noVueSideEffectsInComputed?: NoVueSideEffectsInComputedConfiguration;
	/**
	 * Disallow the key attribute on \<template> elements in Vue.
	 * See https://biomejs.dev/linter/rules/no-vue-template-key
	 */
	noVueTemplateKey?: NoVueTemplateKeyConfiguration;
	/**
	 * Disallow template variables that reuse the name of a variable from an outer scope.
	 * See https://biomejs.dev/linter/rules/no-vue-template-shadow
	 */
	noVueTemplateShadow?: NoVueTemplateShadowConfiguration;
	/**
	 * Disallow {{ }} text interpolation inside a Vue \<textarea>.
	 * See https://biomejs.dev/linter/rules/no-vue-textarea-mustache
	 */
	noVueTextareaMustache?: NoVueTextareaMustacheConfiguration;
	/**
	 * Disallow this in the beforeRouteEnter navigation guard of a Vue component.
	 * See https://biomejs.dev/linter/rules/no-vue-this-in-before-route-enter
	 */
	noVueThisInBeforeRouteEnter?: NoVueThisInBeforeRouteEnterConfiguration;
	/**
	 * Disallow this in Vue templates.
	 * See https://biomejs.dev/linter/rules/no-vue-this-in-template
	 */
	noVueThisInTemplate?: NoVueThisInTemplateConfiguration;
	/**
	 * Disallow custom Vue directives that are not declared.
	 * See https://biomejs.dev/linter/rules/no-vue-undeclared-directives
	 */
	noVueUndeclaredDirectives?: NoVueUndeclaredDirectivesConfiguration;
	/**
	 * Require Vue components to declare the events they emit.
	 * See https://biomejs.dev/linter/rules/no-vue-undeclared-emits
	 */
	noVueUndeclaredEmits?: NoVueUndeclaredEmitsConfiguration;
	/**
	 * Disallow using properties that a Vue component doesn't declare.
	 * See https://biomejs.dev/linter/rules/no-vue-undeclared-properties
	 */
	noVueUndeclaredProperties?: NoVueUndeclaredPropertiesConfiguration;
	/**
	 * Disallow \<slot> elements whose slot isn't declared in the component's types.
	 * See https://biomejs.dev/linter/rules/no-vue-undeclared-slots
	 */
	noVueUndeclaredSlots?: NoVueUndeclaredSlotsConfiguration;
	/**
	 * Disallow declaring events that a Vue component never emits.
	 * See https://biomejs.dev/linter/rules/no-vue-unused-emit-declarations
	 */
	noVueUnusedEmitDeclarations?: NoVueUnusedEmitDeclarationsConfiguration;
	/**
	 * Disallow template refs that are never used.
	 * See https://biomejs.dev/linter/rules/no-vue-unused-refs
	 */
	noVueUnusedRefs?: NoVueUnusedRefsConfiguration;
	/**
	 * Disallow attributes and directives that have no effect on \<template> elements.
	 * See https://biomejs.dev/linter/rules/no-vue-useless-template-attributes
	 */
	noVueUselessTemplateAttributes?: NoVueUselessTemplateAttributesConfiguration;
	/**
	 * Disallow v-bind directives whose value is a fixed string.
	 * See https://biomejs.dev/linter/rules/no-vue-useless-v-bind
	 */
	noVueUselessVBind?: NoVueUselessVBindConfiguration;
	/**
	 * Disallow placing the key of a \<template v-for> on its child elements.
	 * See https://biomejs.dev/linter/rules/no-vue-v-for-template-key-on-child
	 */
	noVueVForTemplateKeyOnChild?: NoVueVForTemplateKeyOnChildConfiguration;
	/**
	 * Disallow the use of Vue's v-html directive.
	 * See https://biomejs.dev/linter/rules/no-vue-v-html
	 */
	noVueVHtml?: NoVueVHtmlConfiguration;
	/**
	 * Disallow the use of Vue's v-text directive.
	 * See https://biomejs.dev/linter/rules/no-vue-v-text
	 */
	noVueVText?: NoVueVTextConfiguration;
	/**
	 * Disallow v-text and v-html on components.
	 * See https://biomejs.dev/linter/rules/no-vue-v-text-v-html-on-component
	 */
	noVueVTextVHtmlOnComponent?: NoVueVTextVHtmlOnComponentConfiguration;
	/**
	 * Disallow creating Vue watchers after an await in setup().
	 * See https://biomejs.dev/linter/rules/no-vue-watch-after-await
	 */
	noVueWatchAfterAwait?: NoVueWatchAfterAwaitConfiguration;
	/**
	 * Disallow the bitwise XOR operator where exponentiation was likely intended.
	 * See https://biomejs.dev/linter/rules/no-xor-as-exponentiation
	 */
	noXorAsExponentiation?: NoXorAsExponentiationConfiguration;
	/**
	 * Disallow boolean values as keys in YAML.
	 * See https://biomejs.dev/linter/rules/no-yaml-boolean-keys
	 */
	noYamlBooleanKeys?: NoYamlBooleanKeysConfiguration;
	/**
	 * Disallow empty keys in YAML maps.
	 * See https://biomejs.dev/linter/rules/no-yaml-empty-map-keys
	 */
	noYamlEmptyMapKeys?: NoYamlEmptyMapKeysConfiguration;
	/**
	 * Disallow keys without a value in YAML maps.
	 * See https://biomejs.dev/linter/rules/no-yaml-empty-map-values
	 */
	noYamlEmptyMapValues?: NoYamlEmptyMapValuesConfiguration;
	/**
	 * Disallow empty items in YAML lists.
	 * See https://biomejs.dev/linter/rules/no-yaml-empty-sequence-entries
	 */
	noYamlEmptySequenceEntries?: NoYamlEmptySequenceEntriesConfiguration;
	/**
	 * Disallow number literals with zero fractions or dangling dots.
	 * See https://biomejs.dev/linter/rules/no-zero-fractions
	 */
	noZeroFractions?: NoZeroFractionsConfiguration;
	/**
	 * Disallow units on zero lengths.
	 * See https://biomejs.dev/linter/rules/no-zero-length-unit
	 */
	noZeroLengthUnit?: NoZeroLengthUnitConfiguration;
	/**
	 * Require a getter for every setter in objects and classes.
	 * See https://biomejs.dev/linter/rules/use-accessor-pairs
	 */
	useAccessorPairs?: UseAccessorPairsConfiguration;
	/**
	 * Require a value for Astro's client:only directive.
	 * See https://biomejs.dev/linter/rules/use-astro-client-only-directive-value
	 */
	useAstroClientOnlyDirectiveValue?: UseAstroClientOnlyDirectiveValueConfiguration;
	/**
	 * Require functions that return a Promise to be async.
	 * See https://biomejs.dev/linter/rules/use-async-promise-function
	 */
	useAsyncPromiseFunction?: UseAsyncPromiseFunctionConfiguration;
	/**
	 * Disallow assignments that can be based on outdated values because of await or yield.
	 * See https://biomejs.dev/linter/rules/use-atomic-updates
	 */
	useAtomicUpdates?: UseAtomicUpdatesConfiguration;
	/**
	 * Require await instead of .then(), .catch(), and .finally() to read promise results.
	 * See https://biomejs.dev/linter/rules/use-await-instead-of-then
	 */
	useAwaitInsteadOfThen?: UseAwaitInsteadOfThenConfiguration;
	/**
	 * Enforce that await is only used on Promise values.
	 * See https://biomejs.dev/linter/rules/use-await-thenable
	 */
	useAwaitThenable?: UseAwaitThenableConfiguration;
	/**
	 * Prefer modern DOM traversal APIs over positional indexes and chained walks.
	 * See https://biomejs.dev/linter/rules/use-better-dom-traversing
	 */
	useBetterDomTraversing?: UseBetterDomTraversingConfiguration;
	/**
	 * Enforce the use of bigint literals over the BigInt() constructor.
	 * See https://biomejs.dev/linter/rules/use-bigint-literals
	 */
	useBigintLiterals?: UseBigintLiteralsConfiguration;
	/**
	 * Require kind sets instead of comparing kind names one by one in Biome JS plugins.
	 * See https://biomejs.dev/linter/rules/use-biome-kind-sets
	 */
	useBiomeKindSets?: UseBiomeKindSetsConfiguration;
	/**
	 * Require kind sets in Biome JS plugins to be created at the top level of the module.
	 * See https://biomejs.dev/linter/rules/use-biome-top-level-types
	 */
	useBiomeTopLevelTypes?: UseBiomeTopLevelTypesConfiguration;
	/**
	 * Prefer block statements over functions that are called immediately only to create a scope.
	 * See https://biomejs.dev/linter/rules/use-block-statement-over-iife
	 */
	useBlockStatementOverIife?: UseBlockStatementOverIifeConfiguration;
	/**
	 * Enforce using toHaveBeenCalledWith() to check the arguments of a function call.
	 * See https://biomejs.dev/linter/rules/use-called-with
	 */
	useCalledWith?: UseCalledWithConfiguration;
	/**
	 * Require constructor names to begin with a capital letter.
	 * See https://biomejs.dev/linter/rules/use-capitalized-constructors
	 */
	useCapitalizedConstructors?: UseCapitalizedConstructorsConfiguration;
	/**
	 * Require a specific name for caught errors.
	 * See https://biomejs.dev/linter/rules/use-catch-error-name
	 */
	useCatchErrorName?: UseCatchErrorNameConfiguration;
	/**
	 * Enforce which languages the top-level blocks of Vue and Svelte components use.
	 * See https://biomejs.dev/linter/rules/use-consistent-block-lang
	 */
	useConsistentBlockLang?: UseConsistentBlockLangConfiguration;
	/**
	 * Require boolean names to start with a prefix such as is or has, and reserve those prefixes for booleans.
	 * See https://biomejs.dev/linter/rules/use-consistent-boolean-name
	 */
	useConsistentBooleanName?: UseConsistentBooleanNameConfiguration;
	/**
	 * Require a consistent style for JSX props with the value true.
	 * See https://biomejs.dev/linter/rules/use-consistent-boolean-props
	 */
	useConsistentBooleanProps?: UseConsistentBooleanPropsConfiguration;
	/**
	 * Enforce a consistent style for default-exported functions and classes.
	 * See https://biomejs.dev/linter/rules/use-consistent-default-export-style
	 */
	useConsistentDefaultExportStyle?: UseConsistentDefaultExportStyleConfiguration;
	/**
	 * Enforce comparing with -1 when checking whether indexOf(), lastIndexOf(), findIndex(), or findLastIndex() found an element.
	 * See https://biomejs.dev/linter/rules/use-consistent-existence-index-check
	 */
	useConsistentExistenceIndexCheck?: UseConsistentExistenceIndexCheckConfiguration;
	/**
	 * Enforce a consistent notation for font weights.
	 * See https://biomejs.dev/linter/rules/use-consistent-font-weight-notation
	 */
	useConsistentFontWeightNotation?: UseConsistentFontWeightNotationConfiguration;
	/**
	 * Enforce consistent use of function declarations or expressions assigned to variables.
	 * See https://biomejs.dev/linter/rules/use-consistent-function-style
	 */
	useConsistentFunctionStyle?: UseConsistentFunctionStyleConfiguration;
	/**
	 * Require the type arguments of a constructor call to be written in a consistent place.
	 * See https://biomejs.dev/linter/rules/use-consistent-generic-constructors
	 */
	useConsistentGenericConstructors?: UseConsistentGenericConstructorsConfiguration;
	/**
	 * Enforce that all heading levels are consistent and ordered.
	 * See https://biomejs.dev/linter/rules/use-consistent-heading-level
	 */
	useConsistentHeadingLevel?: UseConsistentHeadingLevelConfiguration;
	/**
	 * Require a consistent style for object types with arbitrary keys.
	 * See https://biomejs.dev/linter/rules/use-consistent-indexed-object-style
	 */
	useConsistentIndexedObjectStyle?: UseConsistentIndexedObjectStyleConfiguration;
	/**
	 * Enforce a consistent way of reading JSON files before passing them to JSON.parse().
	 * See https://biomejs.dev/linter/rules/use-consistent-json-file-read
	 */
	useConsistentJsonFileRead?: UseConsistentJsonFileReadConfiguration;
	/**
	 * Enforce a consistent notation for the lightness of colors.
	 * See https://biomejs.dev/linter/rules/use-consistent-lightness-notation
	 */
	useConsistentLightnessNotation?: UseConsistentLightnessNotationConfiguration;
	/**
	 * Enforce JSON keys with consistent Unicode representation.
	 * See https://biomejs.dev/linter/rules/use-consistent-object-keys
	 */
	useConsistentObjectKeys?: UseConsistentObjectKeysConfiguration;
	/**
	 * Require either all or none of the elements of a tuple type to have labels.
	 * See https://biomejs.dev/linter/rules/use-consistent-tuple-labels
	 */
	useConsistentTupleLabels?: UseConsistentTupleLabelsConfiguration;
	/**
	 * Require or disallow a Unicode byte order mark at the beginning of a file.
	 * See https://biomejs.dev/linter/rules/use-consistent-unicode-bom
	 */
	useConsistentUnicodeBom?: UseConsistentUnicodeBomConfiguration;
	/**
	 * Enforce that interactive control elements have an accessible label.
	 * See https://biomejs.dev/linter/rules/use-control-label
	 */
	useControlLabel?: UseControlLabelConfiguration;
	/**
	 * Require public Convex functions to call an access control function.
	 * See https://biomejs.dev/linter/rules/use-convex-access-control
	 */
	useConvexAccessControl?: UseConvexAccessControlConfiguration;
	/**
	 * Require an args validator in Convex queries, mutations, and actions.
	 * See https://biomejs.dev/linter/rules/use-convex-args-validator
	 */
	useConvexArgsValidator?: UseConvexArgsValidatorConfiguration;
	/**
	 * Require the table name as the first argument of Convex database calls.
	 * See https://biomejs.dev/linter/rules/use-convex-explicit-table-ids
	 */
	useConvexExplicitTableIds?: UseConvexExplicitTableIdsConfiguration;
	/**
	 * Enforce a consistent way of defining custom error classes.
	 * See https://biomejs.dev/linter/rules/use-custom-error-definition
	 */
	useCustomErrorDefinition?: UseCustomErrorDefinitionConfiguration;
	/**
	 * Require passing an imported function as a test suite title instead of a string with its name.
	 * See https://biomejs.dev/linter/rules/use-describe-function-title
	 */
	useDescribeFunctionTitle?: UseDescribeFunctionTitleConfiguration;
	/**
	 * Detects a disposable object assigned to a variable without using or await using syntax.
	 * See https://biomejs.dev/linter/rules/use-disposables
	 */
	useDisposables?: UseDisposablesConfiguration;
	/**
	 * Require an early continue instead of an if statement that wraps the rest of a loop body.
	 * See https://biomejs.dev/linter/rules/use-early-continue
	 */
	useEarlyContinue?: UseEarlyContinueConfiguration;
	/**
	 * Require else if when adjacent if statements compare the same value against different values.
	 * See https://biomejs.dev/linter/rules/use-else-if
	 */
	useElseIf?: UseElseIfConfiguration;
	/**
	 * Require switch-case statements to be exhaustive.
	 * See https://biomejs.dev/linter/rules/use-exhaustive-switch-cases
	 */
	useExhaustiveSwitchCases?: UseExhaustiveSwitchCasesConfiguration;
	/**
	 * Enforce using an equality matcher instead of comparing values with === or !== inside expect().
	 * See https://biomejs.dev/linter/rules/use-expect-equality-matcher
	 */
	useExpectEqualityMatcher?: UseExpectEqualityMatcherConfiguration;
	/**
	 * Enforce using toContain() to check whether an array or string contains a value.
	 * See https://biomejs.dev/linter/rules/use-expect-to-contain
	 */
	useExpectToContain?: UseExpectToContainConfiguration;
	/**
	 * Enforce using toHaveBeenCalled() to check whether a mock function was called.
	 * See https://biomejs.dev/linter/rules/use-expect-to-have-been-called
	 */
	useExpectToHaveBeenCalled?: UseExpectToHaveBeenCalledConfiguration;
	/**
	 * Enforce using toHaveBeenCalledTimes() to check how many times a mock function was called.
	 * See https://biomejs.dev/linter/rules/use-expect-to-have-been-called-times
	 */
	useExpectToHaveBeenCalledTimes?: UseExpectToHaveBeenCalledTimesConfiguration;
	/**
	 * Enforce using toHaveLength() to check the length of an array or string.
	 * See https://biomejs.dev/linter/rules/use-expect-to-have-length
	 */
	useExpectToHaveLength?: UseExpectToHaveLengthConfiguration;
	/**
	 * Enforce using toStrictEqual() instead of toEqual() to compare values in tests.
	 * See https://biomejs.dev/linter/rules/use-expect-to-strict-equal
	 */
	useExpectToStrictEqual?: UseExpectToStrictEqualConfiguration;
	/**
	 * Require explicit return types on functions and class methods.
	 * See https://biomejs.dev/linter/rules/use-explicit-return-type
	 */
	useExplicitReturnType?: UseExplicitReturnTypeConfiguration;
	/**
	 * Enforce types in functions, methods, variables, and parameters.
	 * See https://biomejs.dev/linter/rules/use-explicit-type
	 */
	useExplicitType?: UseExplicitTypeConfiguration;
	/**
	 * Enforce that fenced code blocks specify a code tag (language).
	 * See https://biomejs.dev/linter/rules/use-fenced-code-language
	 */
	useFencedCodeLanguage?: UseFencedCodeLanguageConfiguration;
	/**
	 * Prefer flat Math.min() and Math.max() calls over nested calls of the same method.
	 * See https://biomejs.dev/linter/rules/use-flat-math-min-max
	 */
	useFlatMathMinMax?: UseFlatMathMinMaxConfiguration;
	/**
	 * Require an explicit, valid method attribute on every \<form> element.
	 * See https://biomejs.dev/linter/rules/use-form-method
	 */
	useFormMethod?: UseFormMethodConfiguration;
	/**
	 * Require a name for the jobs of GitHub Actions workflows.
	 * See https://biomejs.dev/linter/rules/use-github-actions-workflow-job-name
	 */
	useGithubActionsWorkflowJobName?: UseGithubActionsWorkflowJobNameConfiguration;
	/**
	 * Require a name for GitHub Actions workflows.
	 * See https://biomejs.dev/linter/rules/use-github-actions-workflow-name
	 */
	useGithubActionsWorkflowName?: UseGithubActionsWorkflowNameConfiguration;
	/**
	 * Require a name for the steps of GitHub Actions workflows.
	 * See https://biomejs.dev/linter/rules/use-github-actions-workflow-step-name
	 */
	useGithubActionsWorkflowStepName?: UseGithubActionsWorkflowStepNameConfiguration;
	/**
	 * Require regular expressions passed to matchAll() to have the g flag.
	 * See https://biomejs.dev/linter/rules/use-global-regex-in-match-all
	 */
	useGlobalRegexInMatchAll?: UseGlobalRegexInMatchAllConfiguration;
	/**
	 * Require regular expressions passed to replaceAll() to use the global flag.
	 * See https://biomejs.dev/linter/rules/use-global-regex-in-replace-all
	 */
	useGlobalRegexInReplaceAll?: UseGlobalRegexInReplaceAllConfiguration;
	/**
	 * Prefer Array#includes() over Array#indexOf(), Array#lastIndexOf(), and Array#some() when checking for existence or non-existence.
	 * See https://biomejs.dev/linter/rules/use-includes
	 */
	useIncludes?: UseIncludesConfiguration;
	/**
	 * Prefer Iterator.zip() over reading several arrays with the same index.
	 * See https://biomejs.dev/linter/rules/use-iterator-zip
	 */
	useIteratorZip?: UseIteratorZipConfiguration;
	/**
	 * Enforce style rules to be defined within a cascade layer.
	 * See https://biomejs.dev/linter/rules/use-layered-styles
	 */
	useLayeredStyles?: UseLayeredStylesConfiguration;
	/**
	 * Prefer logical CSS properties over physical properties.
	 * See https://biomejs.dev/linter/rules/use-logical-properties
	 */
	useLogicalProperties?: UseLogicalPropertiesConfiguration;
	/**
	 * Require test and test suite titles to start with a lowercase letter.
	 * See https://biomejs.dev/linter/rules/use-lowercase-test-title
	 */
	useLowercaseTestTitle?: UseLowercaseTestTitleConfiguration;
	/**
	 * Require function names to match the name of the variable or property they are assigned to.
	 * See https://biomejs.dev/linter/rules/use-matching-function-name
	 */
	useMatchingFunctionName?: UseMatchingFunctionNameConfiguration;
	/**
	 * Prefer Math.abs() over manual absolute value calculations and range checks.
	 * See https://biomejs.dev/linter/rules/use-math-abs
	 */
	useMathAbs?: UseMathAbsConfiguration;
	/**
	 * Require Math.trunc() instead of tricks that remove the decimal part of a number.
	 * See https://biomejs.dev/linter/rules/use-math-trunc
	 */
	useMathTrunc?: UseMathTruncConfiguration;
	/**
	 * Use modern Math APIs for common mathematical operations.
	 * See https://biomejs.dev/linter/rules/use-modern-math-apis
	 */
	useModernMathApis?: UseModernMathApisConfiguration;
	/**
	 * Require function expressions to have a name.
	 * See https://biomejs.dev/linter/rules/use-named-function
	 */
	useNamedFunction?: UseNamedFunctionConfiguration;
	/**
	 * Disallow anonymous cascade layers.
	 * See https://biomejs.dev/linter/rules/use-named-layer
	 */
	useNamedLayer?: UseNamedLayerConfiguration;
	/**
	 * Prefer negative indexes over subtracting from .length.
	 * See https://biomejs.dev/linter/rules/use-negative-index
	 */
	useNegativeIndex?: UseNegativeIndexConfiguration;
	/**
	 * Enforce the use of the @next/third-parties/google components to load Google Analytics and Google Tag Manager.
	 * See https://biomejs.dev/linter/rules/use-next-script-for-google-analytics
	 */
	useNextScriptForGoogleAnalytics?: UseNextScriptForGoogleAnalyticsConfiguration;
	/**
	 * Enforce using the nullish coalescing operator (??) instead of logical or (||).
	 * See https://biomejs.dev/linter/rules/use-nullish-coalescing
	 */
	useNullishCoalescing?: UseNullishCoalescingConfiguration;
	/**
	 * Enforce using Object.fromEntries() to build an object from a list of key-value pairs.
	 * See https://biomejs.dev/linter/rules/use-object-from-entries
	 */
	useObjectFromEntries?: UseObjectFromEntriesConfiguration;
	/**
	 * Require the cpu field in package.json.
	 * See https://biomejs.dev/linter/rules/use-package-json-cpu
	 */
	usePackageJsonCpu?: UsePackageJsonCpuConfiguration;
	/**
	 * Require the engines field in package.json.
	 * See https://biomejs.dev/linter/rules/use-package-json-engines
	 */
	usePackageJsonEngines?: UsePackageJsonEnginesConfiguration;
	/**
	 * Require the cpu field in package.json to be a valid list of processor types.
	 * See https://biomejs.dev/linter/rules/use-package-json-valid-cpu
	 */
	usePackageJsonValidCpu?: UsePackageJsonValidCpuConfiguration;
	/**
	 * Enforce that the engines field in package.json is valid.
	 * See https://biomejs.dev/linter/rules/use-package-json-valid-engines
	 */
	usePackageJsonValidEngines?: UsePackageJsonValidEnginesConfiguration;
	/**
	 * Require the license field in package.json to be a valid license.
	 * See https://biomejs.dev/linter/rules/use-package-json-valid-license
	 */
	usePackageJsonValidLicense?: UsePackageJsonValidLicenseConfiguration;
	/**
	 * Require the os field in package.json to be a valid list of operating systems.
	 * See https://biomejs.dev/linter/rules/use-package-json-valid-os
	 */
	usePackageJsonValidOs?: UsePackageJsonValidOsConfiguration;
	/**
	 * Use retrying Playwright assertions to check locator state.
	 * See https://biomejs.dev/linter/rules/use-playwright-web-first-assertions
	 */
	usePlaywrightWebFirstAssertions?: UsePlaywrightWebFirstAssertionsConfiguration;
	/**
	 * Enforce standard names for the parameters of the function passed to new Promise().
	 * See https://biomejs.dev/linter/rules/use-promise-param-names
	 */
	usePromiseParamNames?: UsePromiseParamNamesConfiguration;
	/**
	 * Require Error objects as Promise rejection reasons.
	 * See https://biomejs.dev/linter/rules/use-promise-reject-errors
	 */
	usePromiseRejectErrors?: UsePromiseRejectErrorsConfiguration;
	/**
	 * Validate files with React Compiler.
	 * See https://biomejs.dev/linter/rules/use-react-compiler
	 */
	useReactCompiler?: UseReactCompilerConfiguration;
	/**
	 * Enforce a specific function type for React function components.
	 * See https://biomejs.dev/linter/rules/use-react-function-component-definition
	 */
	useReactFunctionComponentDefinition?: UseReactFunctionComponentDefinitionConfiguration;
	/**
	 * Enforces naming conventions for React createContext, useId, and useRef.
	 * See https://biomejs.dev/linter/rules/use-react-naming-convention
	 */
	useReactNamingConvention?: UseReactNamingConventionConfiguration;
	/**
	 * Require PlatformColor() and DynamicColorIOS() calls to use values written directly in the call.
	 * See https://biomejs.dev/linter/rules/use-react-native-valid-platform-colors
	 */
	useReactNativeValidPlatformColors?: UseReactNativeValidPlatformColorsConfiguration;
	/**
	 * Require the i flag when it makes a regular expression simpler.
	 * See https://biomejs.dev/linter/rules/use-regex-ignore-case
	 */
	useRegexIgnoreCase?: UseRegexIgnoreCaseConfiguration;
	/**
	 * Enforce RegExp#exec over String#match if no global flag is provided.
	 * See https://biomejs.dev/linter/rules/use-regexp-exec
	 */
	useRegexpExec?: UseRegexpExecConfiguration;
	/**
	 * Prefer a Set and its has() method over an array and its includes() method when checking whether a value is present.
	 * See https://biomejs.dev/linter/rules/use-set-has
	 */
	useSetHas?: UseSetHasConfiguration;
	/**
	 * Prefer the methods of Set for combining and comparing Sets.
	 * See https://biomejs.dev/linter/rules/use-set-methods
	 */
	useSetMethods?: UseSetMethodsConfiguration;
	/**
	 * Prefer reading the size property of a Set over converting the Set to an array to read its length.
	 * See https://biomejs.dev/linter/rules/use-set-size
	 */
	useSetSize?: UseSetSizeConfiguration;
	/**
	 * Return conditions directly instead of using if statements that only return true or false.
	 * See https://biomejs.dev/linter/rules/use-simplified-boolean-return
	 */
	useSimplifiedBooleanReturn?: UseSimplifiedBooleanReturnConfiguration;
	/**
	 * Enforce that a Markdown document has a single top-level heading.
	 * See https://biomejs.dev/linter/rules/use-single-top-level-heading
	 */
	useSingleTopLevelHeading?: UseSingleTopLevelHeadingConfiguration;
	/**
	 * Enforce using jest.spyOn() or vi.spyOn() instead of overwriting a property with a mock function.
	 * See https://biomejs.dev/linter/rules/use-spy-on
	 */
	useSpyOn?: UseSpyOnConfiguration;
	/**
	 * Require unambiguous boolean expressions in conditions.
	 * See https://biomejs.dev/linter/rules/use-strict-boolean-expressions
	 */
	useStrictBooleanExpressions?: UseStrictBooleanExpressionsConfiguration;
	/**
	 * Prefer String#startsWith() and String#endsWith() over verbose prefix and suffix checks.
	 * See https://biomejs.dev/linter/rules/use-string-starts-ends-with
	 */
	useStringStartsEndsWith?: UseStringStartsEndsWithConfiguration;
	/**
	 * Require createEventDispatcher calls to declare the types of their events.
	 * See https://biomejs.dev/linter/rules/use-svelte-event-dispatcher-types
	 */
	useSvelteEventDispatcherTypes?: UseSvelteEventDispatcherTypesConfiguration;
	/**
	 * Require internal navigation in SvelteKit apps to use paths built with resolve().
	 * See https://biomejs.dev/linter/rules/use-svelte-kit-resolve
	 */
	useSvelteKitResolve?: UseSvelteKitResolveConfiguration;
	/**
	 * Require importing SvelteKit's app state from $app/state instead of $app/stores.
	 * See https://biomejs.dev/linter/rules/use-svelte-kit-rune-imports
	 */
	useSvelteKitRuneImports?: UseSvelteKitRuneImportsConfiguration;
	/**
	 * Require the reactive classes from svelte/reactivity instead of built-in objects that are modified.
	 * See https://biomejs.dev/linter/rules/use-svelte-reactive-classes
	 */
	useSvelteReactiveClasses?: UseSvelteReactiveClassesConfiguration;
	/**
	 * Require keyed {#each} blocks in Svelte templates.
	 * See https://biomejs.dev/linter/rules/use-svelte-require-each-key
	 */
	useSvelteRequireEachKey?: UseSvelteRequireEachKeyConfiguration;
	/**
	 * Enforce the shorthand syntax for Svelte bind:, class:, and style: directives.
	 * See https://biomejs.dev/linter/rules/use-svelte-shorthand-directive
	 */
	useSvelteShorthandDirective?: UseSvelteShorthandDirectiveConfiguration;
	/**
	 * Require Svelte stores to be created with an initial value.
	 * See https://biomejs.dev/linter/rules/use-svelte-store-initial-value
	 */
	useSvelteStoreInitialValue?: UseSvelteStoreInitialValueConfiguration;
	/**
	 * Require a non-empty viewBox attribute on \<svg> elements.
	 * See https://biomejs.dev/linter/rules/use-svg-view-box
	 */
	useSvgViewBox?: UseSvgViewBoxConfiguration;
	/**
	 * Enforce using fewer Tailwind utilities instead of multiple utilities that are functionally the same.
	 * See https://biomejs.dev/linter/rules/use-tailwind-shorthand-classes
	 */
	useTailwindShorthandClasses?: UseTailwindShorthandClassesConfiguration;
	/**
	 * Enforce the sorting of Tailwind CSS classes.
	 * See https://biomejs.dev/linter/rules/use-tailwind-sorted-classes
	 */
	useTailwindSortedClasses?: UseTailwindSortedClassesConfiguration;
	/**
	 * Require complete, statically written class names.
	 * See https://biomejs.dev/linter/rules/use-tailwind-static-class-strings
	 */
	useTailwindStaticClassStrings?: UseTailwindStaticClassStringsConfiguration;
	/**
	 * Enforce the shorthand syntax for CSS variables in Tailwind CSS classes.
	 * See https://biomejs.dev/linter/rules/use-tailwind-variables-shorthand
	 */
	useTailwindVariablesShorthand?: UseTailwindVariablesShorthandConfiguration;
	/**
	 * Require query keys to include every value that the query function uses.
	 * See https://biomejs.dev/linter/rules/use-tanstack-query-exhaustive-dependencies
	 */
	useTanstackQueryExhaustiveDependencies?: UseTanstackQueryExhaustiveDependenciesConfiguration;
	/**
	 * Enforce a consistent property order in the options of TanStack Query infinite query functions.
	 * See https://biomejs.dev/linter/rules/use-tanstack-query-infinite-query-property-order
	 */
	useTanstackQueryInfiniteQueryPropertyOrder?: UseTanstackQueryInfiniteQueryPropertyOrderConfiguration;
	/**
	 * Enforce that onMutate comes before onError and onSettled in the options of TanStack Query mutations.
	 * See https://biomejs.dev/linter/rules/use-tanstack-query-mutation-property-order
	 */
	useTanstackQueryMutationPropertyOrder?: UseTanstackQueryMutationPropertyOrderConfiguration;
	/**
	 * Require TanStack Query options to be created with queryOptions().
	 * See https://biomejs.dev/linter/rules/use-tanstack-query-query-options
	 */
	useTanstackQueryQueryOptions?: UseTanstackQueryQueryOptionsConfiguration;
	/**
	 * Require the TanStack Query QueryClient to be created once, not on every render.
	 * See https://biomejs.dev/linter/rules/use-tanstack-query-stable-query-client
	 */
	useTanstackQueryStableQueryClient?: UseTanstackQueryStableQueryClientConfiguration;
	/**
	 * Require tests and hooks to be inside a describe block.
	 * See https://biomejs.dev/linter/rules/use-top-level-describe
	 */
	useTopLevelDescribe?: UseTopLevelDescribeConfiguration;
	/**
	 * Require Markdown documents to start with a top-level heading.
	 * See https://biomejs.dev/linter/rules/use-top-level-heading
	 */
	useTopLevelHeading?: UseTopLevelHeadingConfiguration;
	/**
	 * Require require() calls to be placed at the top level of the module.
	 * See https://biomejs.dev/linter/rules/use-top-level-require
	 */
	useTopLevelRequire?: UseTopLevelRequireConfiguration;
	/**
	 * Enforce the use of the unary minus operator over multiplying or dividing by -1.
	 * See https://biomejs.dev/linter/rules/use-unary-minus
	 */
	useUnaryMinus?: UseUnaryMinusConfiguration;
	/**
	 * Disallow comparing a single character with a string that has more than one character.
	 * See https://biomejs.dev/linter/rules/use-valid-character-comparison
	 */
	useValidCharacterComparison?: UseValidCharacterComparisonConfiguration;
	/**
	 * Require that names read from a namespace import are exported by the imported module.
	 * See https://biomejs.dev/linter/rules/use-valid-namespace-imports
	 */
	useValidNamespaceImports?: UseValidNamespaceImportsConfiguration;
	/**
	 * Enforce valid titles for unit test cases and test suites.
	 * See https://biomejs.dev/linter/rules/use-valid-test-title
	 */
	useValidTestTitle?: UseValidTestTitleConfiguration;
	/**
	 * Enforce importing Vue's public entry point instead of internal Vue packages.
	 * See https://biomejs.dev/linter/rules/use-vue-base-import
	 */
	useVueBaseImport?: UseVueBaseImportConfiguration;
	/**
	 * Enforce the order of the top-level blocks in Vue components.
	 * See https://biomejs.dev/linter/rules/use-vue-block-order
	 */
	useVueBlockOrder?: UseVueBlockOrderConfiguration;
	/**
	 * Require Boolean to be the first type of Vue props that accept several types.
	 * See https://biomejs.dev/linter/rules/use-vue-boolean-prop-type-first
	 */
	useVueBooleanPropTypeFirst?: UseVueBooleanPropTypeFirstConfiguration;
	/**
	 * Require \<component> elements to bind the is attribute.
	 * See https://biomejs.dev/linter/rules/use-vue-component-is
	 */
	useVueComponentIs?: UseVueComponentIsConfiguration;
	/**
	 * Require computed properties in Vue components to return a value.
	 * See https://biomejs.dev/linter/rules/use-vue-computed-property-return
	 */
	useVueComputedPropertyReturn?: UseVueComputedPropertyReturnConfiguration;
	/**
	 * Enforce a consistent style for component props set to true.
	 * See https://biomejs.dev/linter/rules/use-vue-consistent-boolean-prop-style
	 */
	useVueConsistentBooleanPropStyle?: UseVueConsistentBooleanPropStyleConfiguration;
	/**
	 * Enforce a consistent declaration style for Vue's defineEmits macro.
	 * See https://biomejs.dev/linter/rules/use-vue-consistent-define-emits-declaration
	 */
	useVueConsistentDefineEmitsDeclaration?: UseVueConsistentDefineEmitsDeclarationConfiguration;
	/**
	 * Enforce a consistent hyphenation style for event names in v-on directives on custom components.
	 * See https://biomejs.dev/linter/rules/use-vue-consistent-event-hyphenation
	 */
	useVueConsistentEventHyphenation?: UseVueConsistentEventHyphenationConfiguration;
	/**
	 * Enforce a consistent casing style for prop names in Vue components.
	 * See https://biomejs.dev/linter/rules/use-vue-consistent-prop-name-casing
	 */
	useVueConsistentPropNameCasing?: UseVueConsistentPropNameCasingConfiguration;
	/**
	 * Enforce a consistent delimiter between the item and the list in v-for directives.
	 * See https://biomejs.dev/linter/rules/use-vue-consistent-v-for-delimiter
	 */
	useVueConsistentVForDelimiter?: UseVueConsistentVForDelimiterConfiguration;
	/**
	 * Enforce a consistent style for event handlers in Vue v-on directives.
	 * See https://biomejs.dev/linter/rules/use-vue-consistent-v-on-handler-style
	 */
	useVueConsistentVOnHandlerStyle?: UseVueConsistentVOnHandlerStyleConfiguration;
	/**
	 * Enforce a consistent style for v-slot in Vue templates.
	 * See https://biomejs.dev/linter/rules/use-vue-consistent-v-slot-style
	 */
	useVueConsistentVSlotStyle?: UseVueConsistentVSlotStyleConfiguration;
	/**
	 * Require the \<script> block of a Vue component to have a default export.
	 * See https://biomejs.dev/linter/rules/use-vue-default-export
	 */
	useVueDefaultExport?: UseVueDefaultExportConfiguration;
	/**
	 * Require a default value for optional props in Vue components.
	 * See https://biomejs.dev/linter/rules/use-vue-default-prop
	 */
	useVueDefaultProp?: UseVueDefaultPropConfiguration;
	/**
	 * Enforce defineOptions() instead of a default export in components that use \<script setup>.
	 * See https://biomejs.dev/linter/rules/use-vue-define-options
	 */
	useVueDefineOptions?: UseVueDefineOptionsConfiguration;
	/**
	 * Require destructuring the props returned by Vue's defineProps macro.
	 * See https://biomejs.dev/linter/rules/use-vue-define-props-destructuring
	 */
	useVueDefinePropsDestructuring?: UseVueDefinePropsDestructuringConfiguration;
	/**
	 * Require a validator function for each event declared in the emits option or in defineEmits().
	 * See https://biomejs.dev/linter/rules/use-vue-emit-validator
	 */
	useVueEmitValidator?: UseVueEmitValidatorConfiguration;
	/**
	 * Require the validator function of a Vue event to return a true value when the event is valid.
	 * See https://biomejs.dev/linter/rules/use-vue-emits-validator-return
	 */
	useVueEmitsValidatorReturn?: UseVueEmitsValidatorReturnConfiguration;
	/**
	 * Require Vue components to declare which properties parent components can access.
	 * See https://biomejs.dev/linter/rules/use-vue-expose
	 */
	useVueExpose?: UseVueExposeConfiguration;
	/**
	 * Require specific variable names for the results of defineProps(), defineEmits(), defineSlots(), useSlots() and useAttrs().
	 * See https://biomejs.dev/linter/rules/use-vue-macro-variable-name
	 */
	useVueMacroVariableName?: UseVueMacroVariableNameConfiguration;
	/**
	 * Enforce that the name of a Vue component matches its file name.
	 * See https://biomejs.dev/linter/rules/use-vue-matching-component-file-name
	 */
	useVueMatchingComponentFileName?: UseVueMatchingComponentFileNameConfiguration;
	/**
	 * Enforce that each file defines at most one Vue component.
	 * See https://biomejs.dev/linter/rules/use-vue-one-component-per-file
	 */
	useVueOneComponentPerFile?: UseVueOneComponentPerFileConfiguration;
	/**
	 * Require the type of a Vue prop to be a constructor.
	 * See https://biomejs.dev/linter/rules/use-vue-prop-type-constructor
	 */
	useVuePropTypeConstructor?: UseVuePropTypeConstructorConfiguration;
	/**
	 * Enforce a consistent casing style for the names of components registered in the components option of Vue components.
	 * See https://biomejs.dev/linter/rules/use-vue-registered-component-name-casing
	 */
	useVueRegisteredComponentNameCasing?: UseVueRegisteredComponentNameCasingConfiguration;
	/**
	 * Require the render function of a Vue component to return a value.
	 * See https://biomejs.dev/linter/rules/use-vue-render-return
	 */
	useVueRenderReturn?: UseVueRenderReturnConfiguration;
	/**
	 * Require static class names to be in a separate class attribute.
	 * See https://biomejs.dev/linter/rules/use-vue-separate-static-class
	 */
	useVueSeparateStaticClass?: UseVueSeparateStaticClassConfiguration;
	/**
	 * Require Vue component events to carry at most one value.
	 * See https://biomejs.dev/linter/rules/use-vue-single-event-payload
	 */
	useVueSingleEventPayload?: UseVueSingleEventPayloadConfiguration;
	/**
	 * Enforce a consistent casing for the names of Vue slots.
	 * See https://biomejs.dev/linter/rules/use-vue-slot-name-casing
	 */
	useVueSlotNameCasing?: UseVueSlotNameCasingConfiguration;
	/**
	 * Require the slots in this.$slots to be called as functions.
	 * See https://biomejs.dev/linter/rules/use-vue-slots-as-functions
	 */
	useVueSlotsAsFunctions?: UseVueSlotsAsFunctionsConfiguration;
	/**
	 * Require useTemplateRef() instead of ref() or shallowRef() to access elements of the template.
	 * See https://biomejs.dev/linter/rules/use-vue-template-ref
	 */
	useVueTemplateRef?: UseVueTemplateRefConfiguration;
	/**
	 * Require the element inside a Vue \<Transition> to be shown and hidden with v-if or v-show.
	 * See https://biomejs.dev/linter/rules/use-vue-toggle-inside-transition
	 */
	useVueToggleInsideTransition?: UseVueToggleInsideTransitionConfiguration;
	/**
	 * Require a TypeScript type for Vue props declared with Object or Array.
	 * See https://biomejs.dev/linter/rules/use-vue-typed-object-props
	 */
	useVueTypedObjectProps?: UseVueTypedObjectPropsConfiguration;
	/**
	 * Require a type for every prop of a Vue component.
	 * See https://biomejs.dev/linter/rules/use-vue-typed-props
	 */
	useVueTypedProps?: UseVueTypedPropsConfiguration;
	/**
	 * Require a type for refs created with ref() or shallowRef() in TypeScript.
	 * See https://biomejs.dev/linter/rules/use-vue-typed-ref
	 */
	useVueTypedRef?: UseVueTypedRefConfiguration;
	/**
	 * Enforce v-model instead of a prop binding paired with an update: listener that writes the value back.
	 * See https://biomejs.dev/linter/rules/use-vue-v-model
	 */
	useVueVModel?: UseVueVModelConfiguration;
	/**
	 * Enforce the .exact modifier on v-on directives when another listener for the same event needs more modifier keys.
	 * See https://biomejs.dev/linter/rules/use-vue-v-on-exact
	 */
	useVueVOnExact?: UseVueVOnExactConfiguration;
	/**
	 * Require valid attribute names in Vue templates.
	 * See https://biomejs.dev/linter/rules/use-vue-valid-attribute-name
	 */
	useVueValidAttributeName?: UseVueValidAttributeNameConfiguration;
	/**
	 * Require the default value of a Vue prop to match the type of the prop.
	 * See https://biomejs.dev/linter/rules/use-vue-valid-default-prop
	 */
	useVueValidDefaultProp?: UseVueValidDefaultPropConfiguration;
	/**
	 * Enforce valid usage of Vue's defineEmits macro.
	 * See https://biomejs.dev/linter/rules/use-vue-valid-define-emits
	 */
	useVueValidDefineEmits?: UseVueValidDefineEmitsConfiguration;
	/**
	 * Enforce valid usage of Vue's defineOptions() macro.
	 * See https://biomejs.dev/linter/rules/use-vue-valid-define-options
	 */
	useVueValidDefineOptions?: UseVueValidDefineOptionsConfiguration;
	/**
	 * Enforce valid defineProps() calls in Vue components.
	 * See https://biomejs.dev/linter/rules/use-vue-valid-define-props
	 */
	useVueValidDefineProps?: UseVueValidDefinePropsConfiguration;
	/**
	 * Enforce valid calls to Vue's nextTick function.
	 * See https://biomejs.dev/linter/rules/use-vue-valid-next-tick
	 */
	useVueValidNextTick?: UseVueValidNextTickConfiguration;
	/**
	 * Enforce valid v-is Vue directives.
	 * See https://biomejs.dev/linter/rules/use-vue-valid-v-is
	 */
	useVueValidVIs?: UseVueValidVIsConfiguration;
	/**
	 * Enforce valid v-memo Vue directives.
	 * See https://biomejs.dev/linter/rules/use-vue-valid-v-memo
	 */
	useVueValidVMemo?: UseVueValidVMemoConfiguration;
	/**
	 * Enforce valid v-model directives.
	 * See https://biomejs.dev/linter/rules/use-vue-valid-v-model
	 */
	useVueValidVModel?: UseVueValidVModelConfiguration;
	/**
	 * Enforce valid v-show directives.
	 * See https://biomejs.dev/linter/rules/use-vue-valid-v-show
	 */
	useVueValidVShow?: UseVueValidVShowConfiguration;
	/**
	 * Enforce valid v-slot directives in Vue templates.
	 * See https://biomejs.dev/linter/rules/use-vue-valid-v-slot
	 */
	useVueValidVSlot?: UseVueValidVSlotConfiguration;
	/**
	 * Require the condition that ends a loop to be written in the while statement.
	 * See https://biomejs.dev/linter/rules/use-while-loop-condition
	 */
	useWhileLoopCondition?: UseWhileLoopConditionConfiguration;
}
/**
 * Configures all rules in one lint group.
 */
export interface Performance {
	/**
	 * Disallow the use of spread (...) syntax on accumulators.
	 * See https://biomejs.dev/linter/rules/no-accumulating-spread
	 */
	noAccumulatingSpread?: NoAccumulatingSpreadConfiguration;
	/**
	 * Disallow await inside loops.
	 * See https://biomejs.dev/linter/rules/no-await-in-loops
	 */
	noAwaitInLoops?: NoAwaitInLoopsConfiguration;
	/**
	 * Disallow the use of barrel file.
	 * See https://biomejs.dev/linter/rules/no-barrel-file
	 */
	noBarrelFile?: NoBarrelFileConfiguration;
	/**
	 * Disallow the use of the delete operator.
	 * See https://biomejs.dev/linter/rules/no-delete
	 */
	noDelete?: NoDeleteConfiguration;
	/**
	 * Disallow accessing namespace imports dynamically.
	 * See https://biomejs.dev/linter/rules/no-dynamic-namespace-import-access
	 */
	noDynamicNamespaceImportAccess?: NoDynamicNamespaceImportAccessConfiguration;
	/**
	 * Prevent usage of \<img> element in a Next.js project.
	 * See https://biomejs.dev/linter/rules/no-img-element
	 */
	noImgElement?: NoImgElementConfiguration;
	/**
	 * Disallow .bind(), arrow functions, or function expressions in JSX props.
	 * See https://biomejs.dev/linter/rules/no-jsx-props-bind
	 */
	noJsxPropsBind?: NoJsxPropsBindConfiguration;
	/**
	 * Disallow the use of namespace imports.
	 * See https://biomejs.dev/linter/rules/no-namespace-import
	 */
	noNamespaceImport?: NoNamespaceImportConfiguration;
	/**
	 * Avoid re-export all.
	 * See https://biomejs.dev/linter/rules/no-re-export-all
	 */
	noReExportAll?: NoReExportAllConfiguration;
	/**
	 * Disallow external scripts that block HTML parsing.
	 * See https://biomejs.dev/linter/rules/no-sync-scripts
	 */
	noSyncScripts?: NoSyncScriptsConfiguration;
	/**
	 * Prevent duplicate polyfills from Polyfill.io.
	 * See https://biomejs.dev/linter/rules/no-unwanted-polyfillio
	 */
	noUnwantedPolyfillio?: NoUnwantedPolyfillioConfiguration;
	/**
	 * Selects the baseline set of lint rules for a non-nursery group. `recommended`
	 * enables the group's recommended rules, `all` enables all rules in the group, and
	 * `none` starts with no rules enabled in the group. Explicit rule settings override
	 * this group preset, which overrides `linter.rules.preset` for the group.
	 */
	preset?: PresetConfig;
	/**
	 * Enables or disables the recommended rules in a non-nursery group. The group's
	 * `preset` setting takes precedence when both options are set.
	 */
	recommended?: boolean;
	/**
	 * Prefer .textContent over .innerText for DOM node text.
	 * See https://biomejs.dev/linter/rules/use-dom-node-text-content
	 */
	useDomNodeTextContent?: UseDomNodeTextContentConfiguration;
	/**
	 * Ensure the preconnect attribute is used when using Google Fonts.
	 * See https://biomejs.dev/linter/rules/use-google-font-preconnect
	 */
	useGoogleFontPreconnect?: UseGoogleFontPreconnectConfiguration;
	/**
	 * Enforce using Solid's \<For /> component for mapping an array to JSX elements.
	 * See https://biomejs.dev/linter/rules/use-solid-for-component
	 */
	useSolidForComponent?: UseSolidForComponentConfiguration;
	/**
	 * Require regex literals to be declared at the top level.
	 * See https://biomejs.dev/linter/rules/use-top-level-regex
	 */
	useTopLevelRegex?: UseTopLevelRegexConfiguration;
	/**
	 * Enforce opting in to Vue Vapor mode in \<script setup> blocks.
	 * See https://biomejs.dev/linter/rules/use-vue-vapor
	 */
	useVueVapor?: UseVueVaporConfiguration;
}
/**
 * Configures all rules in one lint group.
 */
export interface Security {
	/**
	 * Disallow target="_blank" attribute without rel="noopener".
	 * See https://biomejs.dev/linter/rules/no-blank-target
	 */
	noBlankTarget?: NoBlankTargetConfiguration;
	/**
	 * Disallow React's dangerouslySetInnerHTML property.
	 * See https://biomejs.dev/linter/rules/no-dangerously-set-inner-html
	 */
	noDangerouslySetInnerHtml?: NoDangerouslySetInnerHtmlConfiguration;
	/**
	 * Report when a DOM element or a component uses both children and dangerouslySetInnerHTML prop.
	 * See https://biomejs.dev/linter/rules/no-dangerously-set-inner-html-with-children
	 */
	noDangerouslySetInnerHtmlWithChildren?: NoDangerouslySetInnerHtmlWithChildrenConfiguration;
	/**
	 * Disallow the use of global eval().
	 * See https://biomejs.dev/linter/rules/no-global-eval
	 */
	noGlobalEval?: NoGlobalEvalConfiguration;
	/**
	 * Disallow javascript: URLs in HTML.
	 * See https://biomejs.dev/linter/rules/no-script-url
	 */
	noScriptUrl?: NoScriptUrlConfiguration;
	/**
	 * Disallow usage of sensitive data such as API keys and tokens.
	 * See https://biomejs.dev/linter/rules/no-secrets
	 */
	noSecrets?: NoSecretsConfiguration;
	/**
	 * Selects the baseline set of lint rules for a non-nursery group. `recommended`
	 * enables the group's recommended rules, `all` enables all rules in the group, and
	 * `none` starts with no rules enabled in the group. Explicit rule settings override
	 * this group preset, which overrides `linter.rules.preset` for the group.
	 */
	preset?: PresetConfig;
	/**
	 * Enables or disables the recommended rules in a non-nursery group. The group's
	 * `preset` setting takes precedence when both options are set.
	 */
	recommended?: boolean;
	/**
	 * Require the sandbox attribute on \<iframe> elements.
	 * See https://biomejs.dev/linter/rules/use-iframe-sandbox
	 */
	useIframeSandbox?: UseIframeSandboxConfiguration;
}
/**
 * Configures all rules in one lint group.
 */
export interface Style {
	/**
	 * Disallow use of CommonJs module system in favor of ESM style imports.
	 * See https://biomejs.dev/linter/rules/no-common-js
	 */
	noCommonJs?: NoCommonJsConfiguration;
	/**
	 * Disallow continue statements.
	 * See https://biomejs.dev/linter/rules/no-continue
	 */
	noContinue?: NoContinueConfiguration;
	/**
	 * Disallow default exports.
	 * See https://biomejs.dev/linter/rules/no-default-export
	 */
	noDefaultExport?: NoDefaultExportConfiguration;
	/**
	 * Disallow lower-specificity selectors after higher-specificity selectors.
	 * See https://biomejs.dev/linter/rules/no-descending-specificity
	 */
	noDescendingSpecificity?: NoDescendingSpecificityConfiguration;
	/**
	 * Disallow using a callback in asynchronous tests and hooks.
	 * See https://biomejs.dev/linter/rules/no-done-callback
	 */
	noDoneCallback?: NoDoneCallbackConfiguration;
	/**
	 * Disallow TypeScript enum.
	 * See https://biomejs.dev/linter/rules/no-enum
	 */
	noEnum?: NoEnumConfiguration;
	/**
	 * Enforce a maximum number of classes per file.
	 * See https://biomejs.dev/linter/rules/no-excessive-classes-per-file
	 */
	noExcessiveClassesPerFile?: NoExcessiveClassesPerFileConfiguration;
	/**
	 * Restrict the number of lines in a file.
	 * See https://biomejs.dev/linter/rules/no-excessive-lines-per-file
	 */
	noExcessiveLinesPerFile?: NoExcessiveLinesPerFileConfiguration;
	/**
	 * Disallow exporting an imported variable.
	 * See https://biomejs.dev/linter/rules/no-exported-imports
	 */
	noExportedImports?: NoExportedImportsConfiguration;
	/**
	 * Prevent usage of \<head> element in a Next.js project.
	 * See https://biomejs.dev/linter/rules/no-head-element
	 */
	noHeadElement?: NoHeadElementConfiguration;
	/**
	 * Disallow hex colors.
	 * See https://biomejs.dev/linter/rules/no-hex-colors
	 */
	noHexColors?: NoHexColorsConfiguration;
	/**
	 * Disallow implicit true values on JSX boolean attributes.
	 * See https://biomejs.dev/linter/rules/no-implicit-boolean
	 */
	noImplicitBoolean?: NoImplicitBooleanConfiguration;
	/**
	 * Disallows the usage of the unary operators ++ and --.
	 * See https://biomejs.dev/linter/rules/no-increment-decrement
	 */
	noIncrementDecrement?: NoIncrementDecrementConfiguration;
	/**
	 * Disallow type annotations for variables, parameters, and class properties initialized with a literal expression.
	 * See https://biomejs.dev/linter/rules/no-inferrable-types
	 */
	noInferrableTypes?: NoInferrableTypesConfiguration;
	/**
	 * Disallow the use of inline styles.
	 * See https://biomejs.dev/linter/rules/no-inline-styles
	 */
	noInlineStyles?: NoInlineStylesConfiguration;
	/**
	 * Disallow string literals inside JSX elements.
	 * See https://biomejs.dev/linter/rules/no-jsx-literals
	 */
	noJsxLiterals?: NoJsxLiteralsConfiguration;
	/**
	 * Reports usage of "magic numbers" — numbers used directly instead of being assigned to named constants.
	 * See https://biomejs.dev/linter/rules/no-magic-numbers
	 */
	noMagicNumbers?: NoMagicNumbersConfiguration;
	/**
	 * Disallow use of chained assignment expressions.
	 * See https://biomejs.dev/linter/rules/no-multi-assign
	 */
	noMultiAssign?: NoMultiAssignConfiguration;
	/**
	 * Disallow creating multiline strings by escaping newlines.
	 * See https://biomejs.dev/linter/rules/no-multiline-string
	 */
	noMultilineString?: NoMultilineStringConfiguration;
	/**
	 * Disallow the use of TypeScript's namespaces.
	 * See https://biomejs.dev/linter/rules/no-namespace
	 */
	noNamespace?: NoNamespaceConfiguration;
	/**
	 * Disallow negation in the condition of an if statement if it has an else clause.
	 * See https://biomejs.dev/linter/rules/no-negation-else
	 */
	noNegationElse?: NoNegationElseConfiguration;
	/**
	 * Disallow nested ternary expressions.
	 * See https://biomejs.dev/linter/rules/no-nested-ternary
	 */
	noNestedTernary?: NoNestedTernaryConfiguration;
	/**
	 * Disallow non-null assertions using the ! postfix operator.
	 * See https://biomejs.dev/linter/rules/no-non-null-assertion
	 */
	noNonNullAssertion?: NoNonNullAssertionConfiguration;
	/**
	 * Disallow reassigning function parameters.
	 * See https://biomejs.dev/linter/rules/no-parameter-assign
	 */
	noParameterAssign?: NoParameterAssignConfiguration;
	/**
	 * Disallow the use of parameter properties in class constructors.
	 * See https://biomejs.dev/linter/rules/no-parameter-properties
	 */
	noParameterProperties?: NoParameterPropertiesConfiguration;
	/**
	 * Disallow usage of element handles (page.$() and page.$$()).
	 * See https://biomejs.dev/linter/rules/no-playwright-element-handle
	 */
	noPlaywrightElementHandle?: NoPlaywrightElementHandleConfiguration;
	/**
	 * Disallow usage of page.$eval() and page.$$eval().
	 * See https://biomejs.dev/linter/rules/no-playwright-eval
	 */
	noPlaywrightEval?: NoPlaywrightEvalConfiguration;
	/**
	 * Disallow using page.waitForSelector().
	 * See https://biomejs.dev/linter/rules/no-playwright-wait-for-selector
	 */
	noPlaywrightWaitForSelector?: NoPlaywrightWaitForSelectorConfiguration;
	/**
	 * Disallow the use of process.env.
	 * See https://biomejs.dev/linter/rules/no-process-env
	 */
	noProcessEnv?: NoProcessEnvConfiguration;
	/**
	 * Disallow color literals in React Native styles.
	 * See https://biomejs.dev/linter/rules/no-react-native-literal-colors
	 */
	noReactNativeLiteralColors?: NoReactNativeLiteralColorsConfiguration;
	/**
	 * This rule allows you to specify global variable names that you don’t want to use in your application.
	 * See https://biomejs.dev/linter/rules/no-restricted-globals
	 */
	noRestrictedGlobals?: NoRestrictedGlobalsConfiguration;
	/**
	 * Disallow specified modules when loaded by import or require.
	 * See https://biomejs.dev/linter/rules/no-restricted-imports
	 */
	noRestrictedImports?: NoRestrictedImportsConfiguration;
	/**
	 * Disallow user defined types.
	 * See https://biomejs.dev/linter/rules/no-restricted-types
	 */
	noRestrictedTypes?: NoRestrictedTypesConfiguration;
	/**
	 * Disallow configured GraphQL root operation types.
	 * See https://biomejs.dev/linter/rules/no-root-type
	 */
	noRootType?: NoRootTypeConfiguration;
	/**
	 * Disallow constants whose string value is the same as their uppercase name.
	 * See https://biomejs.dev/linter/rules/no-shouty-constants
	 */
	noShoutyConstants?: NoShoutyConstantsConfiguration;
	/**
	 * Enforce the use of String.slice() over String.substr() and String.substring().
	 * See https://biomejs.dev/linter/rules/no-substr
	 */
	noSubstr?: NoSubstrConfiguration;
	/**
	 * Disallow ternary operators.
	 * See https://biomejs.dev/linter/rules/no-ternary
	 */
	noTernary?: NoTernaryConfiguration;
	/**
	 * Require the JSON top-level value to be an array or object.
	 * See https://biomejs.dev/linter/rules/no-top-level-literals
	 */
	noTopLevelLiterals?: NoTopLevelLiteralsConfiguration;
	/**
	 * Disallow template literals if interpolation and special-character handling are not needed.
	 * See https://biomejs.dev/linter/rules/no-unused-template-literal
	 */
	noUnusedTemplateLiteral?: NoUnusedTemplateLiteralConfiguration;
	/**
	 * Disallow else block when the if block breaks early.
	 * See https://biomejs.dev/linter/rules/no-useless-else
	 */
	noUselessElse?: NoUselessElseConfiguration;
	/**
	 * Disallow the @value rule in CSS Modules.
	 * See https://biomejs.dev/linter/rules/no-value-at-rule
	 */
	noValueAtRule?: NoValueAtRuleConfiguration;
	/**
	 * Disallow the use of Vue Options API.
	 * See https://biomejs.dev/linter/rules/no-vue-options-api
	 */
	noVueOptionsApi?: NoVueOptionsApiConfiguration;
	/**
	 * Disallow the use of yoda expressions.
	 * See https://biomejs.dev/linter/rules/no-yoda-expression
	 */
	noYodaExpression?: NoYodaExpressionConfiguration;
	/**
	 * Selects the baseline set of lint rules for a non-nursery group. `recommended`
	 * enables the group's recommended rules, `all` enables all rules in the group, and
	 * `none` starts with no rules enabled in the group. Explicit rule settings override
	 * this group preset, which overrides `linter.rules.preset` for the group.
	 */
	preset?: PresetConfig;
	/**
	 * Enables or disables the recommended rules in a non-nursery group. The group's
	 * `preset` setting takes precedence when both options are set.
	 */
	recommended?: boolean;
	/**
	 * Disallow Array constructors.
	 * See https://biomejs.dev/linter/rules/use-array-literals
	 */
	useArrayLiterals?: UseArrayLiteralsConfiguration;
	/**
	 * Enforce the use of as const over literal type and type annotation.
	 * See https://biomejs.dev/linter/rules/use-as-const-assertion
	 */
	useAsConstAssertion?: UseAsConstAssertionConfiguration;
	/**
	 * Use at() instead of integer index access.
	 * See https://biomejs.dev/linter/rules/use-at-index
	 */
	useAtIndex?: UseAtIndexConfiguration;
	/**
	 * Requires following curly brace conventions.
	 * See https://biomejs.dev/linter/rules/use-block-statements
	 */
	useBlockStatements?: UseBlockStatementsConfiguration;
	/**
	 * Enforce using else if instead of nested if in else clauses.
	 * See https://biomejs.dev/linter/rules/use-collapsed-else-if
	 */
	useCollapsedElseIf?: UseCollapsedElseIfConfiguration;
	/**
	 * Enforce using single if instead of nested if clauses.
	 * See https://biomejs.dev/linter/rules/use-collapsed-if
	 */
	useCollapsedIf?: UseCollapsedIfConfiguration;
	/**
	 * Enforce declaring components only within modules that export React Components exclusively.
	 * See https://biomejs.dev/linter/rules/use-component-export-only-modules
	 */
	useComponentExportOnlyModules?: UseComponentExportOnlyModulesConfiguration;
	/**
	 * Require consistently using either T\[] or Array\<T>.
	 * See https://biomejs.dev/linter/rules/use-consistent-array-type
	 */
	useConsistentArrayType?: UseConsistentArrayTypeConfiguration;
	/**
	 * Enforce consistent arrow function bodies.
	 * See https://biomejs.dev/linter/rules/use-consistent-arrow-return
	 */
	useConsistentArrowReturn?: UseConsistentArrowReturnConfiguration;
	/**
	 * Enforce the use of new for all builtins, except String, Number and Boolean.
	 * See https://biomejs.dev/linter/rules/use-consistent-builtin-instantiation
	 */
	useConsistentBuiltinInstantiation?: UseConsistentBuiltinInstantiationConfiguration;
	/**
	 * This rule enforces consistent use of curly braces inside JSX attributes and JSX children.
	 * See https://biomejs.dev/linter/rules/use-consistent-curly-braces
	 */
	useConsistentCurlyBraces?: UseConsistentCurlyBracesConfiguration;
	/**
	 * Disallow enums from having both number and string members.
	 * See https://biomejs.dev/linter/rules/use-consistent-enum-value-type
	 */
	useConsistentEnumValueType?: UseConsistentEnumValueTypeConfiguration;
	/**
	 * Require one description style throughout a GraphQL schema.
	 * See https://biomejs.dev/linter/rules/use-consistent-graphql-descriptions
	 */
	useConsistentGraphqlDescriptions?: UseConsistentGraphqlDescriptionsConfiguration;
	/**
	 * Require consistent accessibility modifiers on class properties and methods.
	 * See https://biomejs.dev/linter/rules/use-consistent-member-accessibility
	 */
	useConsistentMemberAccessibility?: UseConsistentMemberAccessibilityConfiguration;
	/**
	 * Enforce one syntax for functions declared in interfaces and type aliases.
	 * See https://biomejs.dev/linter/rules/use-consistent-method-signatures
	 */
	useConsistentMethodSignatures?: UseConsistentMethodSignaturesConfiguration;
	/**
	 * Require the consistent declaration of object literals.
	 * See https://biomejs.dev/linter/rules/use-consistent-object-definitions
	 */
	useConsistentObjectDefinitions?: UseConsistentObjectDefinitionsConfiguration;
	/**
	 * Enforce consistent use of it or test for test functions.
	 * See https://biomejs.dev/linter/rules/use-consistent-test-it
	 */
	useConsistentTestIt?: UseConsistentTestItConfiguration;
	/**
	 * Enforce type definitions to consistently use either interface or type.
	 * See https://biomejs.dev/linter/rules/use-consistent-type-definitions
	 */
	useConsistentTypeDefinitions?: UseConsistentTypeDefinitionsConfiguration;
	/**
	 * Require const declarations for variables that are only assigned once.
	 * See https://biomejs.dev/linter/rules/use-const
	 */
	useConst?: UseConstConfiguration;
	/**
	 * Enforce default function parameters and optional function parameters to be last.
	 * See https://biomejs.dev/linter/rules/use-default-parameter-last
	 */
	useDefaultParameterLast?: UseDefaultParameterLastConfiguration;
	/**
	 * Require the default clause in switch statements.
	 * See https://biomejs.dev/linter/rules/use-default-switch-clause
	 */
	useDefaultSwitchClause?: UseDefaultSwitchClauseConfiguration;
	/**
	 * Require a reason when using the @deprecated directive.
	 * See https://biomejs.dev/linter/rules/use-deprecated-reason
	 */
	useDeprecatedReason?: UseDeprecatedReasonConfiguration;
	/**
	 * Require destructuring from arrays and/or objects.
	 * See https://biomejs.dev/linter/rules/use-destructuring
	 */
	useDestructuring?: UseDestructuringConfiguration;
	/**
	 * Prefer querySelector() and querySelectorAll() over older DOM query APIs.
	 * See https://biomejs.dev/linter/rules/use-dom-query-selector
	 */
	useDomQuerySelector?: UseDomQuerySelectorConfiguration;
	/**
	 * Require that each enum member value be explicitly initialized.
	 * See https://biomejs.dev/linter/rules/use-enum-initializers
	 */
	useEnumInitializers?: UseEnumInitializersConfiguration;
	/**
	 * Enforce that new Error() is thrown with the original error as cause.
	 * See https://biomejs.dev/linter/rules/use-error-cause
	 */
	useErrorCause?: UseErrorCauseConfiguration;
	/**
	 * Enforce explicitly comparing the length, size, byteLength or byteOffset property of a value.
	 * See https://biomejs.dev/linter/rules/use-explicit-length-check
	 */
	useExplicitLengthCheck?: UseExplicitLengthCheckConfiguration;
	/**
	 * Disallow the use of Math.pow in favor of the ** operator.
	 * See https://biomejs.dev/linter/rules/use-exponentiation-operator
	 */
	useExponentiationOperator?: UseExponentiationOperatorConfiguration;
	/**
	 * Promotes the use of export type for types.
	 * See https://biomejs.dev/linter/rules/use-export-type
	 */
	useExportType?: UseExportTypeConfiguration;
	/**
	 * Require that all exports are declared after all non-export statements.
	 * See https://biomejs.dev/linter/rules/use-exports-last
	 */
	useExportsLast?: UseExportsLastConfiguration;
	/**
	 * Enforce naming conventions for JavaScript and TypeScript filenames.
	 * See https://biomejs.dev/linter/rules/use-filenaming-convention
	 */
	useFilenamingConvention?: UseFilenamingConventionConfiguration;
	/**
	 * Prefer using for...of loops over standard for loops where possible.
	 * See https://biomejs.dev/linter/rules/use-for-of
	 */
	useForOf?: UseForOfConfiguration;
	/**
	 * This rule enforces the use of \<>...\</> over \<Fragment>...\</Fragment>.
	 * See https://biomejs.dev/linter/rules/use-fragment-syntax
	 */
	useFragmentSyntax?: UseFragmentSyntaxConfiguration;
	/**
	 * Enforce the use of globalThis over window, self, and global.
	 * See https://biomejs.dev/linter/rules/use-global-this
	 */
	useGlobalThis?: UseGlobalThisConfiguration;
	/**
	 * Require uppercase names for GraphQL enum values.
	 * See https://biomejs.dev/linter/rules/use-graphql-naming-convention
	 */
	useGraphqlNamingConvention?: UseGraphqlNamingConventionConfiguration;
	/**
	 * Enforce that getters and setters for the same property are adjacent in class and object definitions.
	 * See https://biomejs.dev/linter/rules/use-grouped-accessor-pairs
	 */
	useGroupedAccessorPairs?: UseGroupedAccessorPairsConfiguration;
	/**
	 * Promotes the use of import type for types.
	 * See https://biomejs.dev/linter/rules/use-import-type
	 */
	useImportType?: UseImportTypeConfiguration;
	/**
	 * Enforce that all imports appear at the top of the module.
	 * See https://biomejs.dev/linter/rules/use-imports-first
	 */
	useImportsFirst?: UseImportsFirstConfiguration;
	/**
	 * Require mutation arguments to be named input.
	 * See https://biomejs.dev/linter/rules/use-input-name
	 */
	useInputName?: UseInputNameConfiguration;
	/**
	 * Require all enum members to be literal values.
	 * See https://biomejs.dev/linter/rules/use-literal-enum-members
	 */
	useLiteralEnumMembers?: UseLiteralEnumMembersConfiguration;
	/**
	 * Require one executable GraphQL definition per file.
	 * See https://biomejs.dev/linter/rules/use-lone-executable-definition
	 */
	useLoneExecutableDefinition?: UseLoneExecutableDefinitionConfiguration;
	/**
	 * Enforce using named capture groups in regular expression.
	 * See https://biomejs.dev/linter/rules/use-named-capture-group
	 */
	useNamedCaptureGroup?: UseNamedCaptureGroupConfiguration;
	/**
	 * Enforce naming conventions for everything across a codebase.
	 * See https://biomejs.dev/linter/rules/use-naming-convention
	 */
	useNamingConvention?: UseNamingConventionConfiguration;
	/**
	 * Prefer node:assert/strict over node:assert.
	 * See https://biomejs.dev/linter/rules/use-node-assert-strict
	 */
	useNodeAssertStrict?: UseNodeAssertStrictConfiguration;
	/**
	 * Enforces using the node: protocol for Node.js builtin modules.
	 * See https://biomejs.dev/linter/rules/use-nodejs-import-protocol
	 */
	useNodejsImportProtocol?: UseNodejsImportProtocolConfiguration;
	/**
	 * Use the Number properties instead of global ones.
	 * See https://biomejs.dev/linter/rules/use-number-namespace
	 */
	useNumberNamespace?: UseNumberNamespaceConfiguration;
	/**
	 * Enforce the use of numeric separators in numeric literals.
	 * See https://biomejs.dev/linter/rules/use-numeric-separators
	 */
	useNumericSeparators?: UseNumericSeparatorsConfiguration;
	/**
	 * Prefer object spread over Object.assign() when constructing new objects.
	 * See https://biomejs.dev/linter/rules/use-object-spread
	 */
	useObjectSpread?: UseObjectSpreadConfiguration;
	/**
	 * Enforce that components are defined as functions and never as classes.
	 * See https://biomejs.dev/linter/rules/use-react-function-components
	 */
	useReactFunctionComponents?: UseReactFunctionComponentsConfiguration;
	/**
	 * Enforce marking instance properties as readonly if they are never modified outside the constructor, and static properties as readonly if they are never reassigned.
	 * See https://biomejs.dev/linter/rules/use-readonly-class-properties
	 */
	useReadonlyClassProperties?: UseReadonlyClassPropertiesConfiguration;
	/**
	 * Enforce using a type parameter on Array#reduce instead of casting the initial value.
	 * See https://biomejs.dev/linter/rules/use-reduce-type-parameter
	 */
	useReduceTypeParameter?: UseReduceTypeParameterConfiguration;
	/**
	 * Prevent extra closing tags for components without children.
	 * See https://biomejs.dev/linter/rules/use-self-closing-elements
	 */
	useSelfClosingElements?: UseSelfClosingElementsConfiguration;
	/**
	 * Require assignment operator shorthand where possible.
	 * See https://biomejs.dev/linter/rules/use-shorthand-assign
	 */
	useShorthandAssign?: UseShorthandAssignConfiguration;
	/**
	 * Enforce using function types instead of object type with call signatures.
	 * See https://biomejs.dev/linter/rules/use-shorthand-function-type
	 */
	useShorthandFunctionType?: UseShorthandFunctionTypeConfiguration;
	/**
	 * Disallow multiple variable declarations in the same variable statement.
	 * See https://biomejs.dev/linter/rules/use-single-var-declarator
	 */
	useSingleVarDeclarator?: UseSingleVarDeclaratorConfiguration;
	/**
	 * Enforce the use of the spread operator over .apply().
	 * See https://biomejs.dev/linter/rules/use-spread-over-apply
	 */
	useSpreadOverApply?: UseSpreadOverApplyConfiguration;
	/**
	 * Require a description parameter for the Symbol().
	 * See https://biomejs.dev/linter/rules/use-symbol-description
	 */
	useSymbolDescription?: UseSymbolDescriptionConfiguration;
	/**
	 * Prefer template literals over string concatenation.
	 * See https://biomejs.dev/linter/rules/use-template
	 */
	useTemplate?: UseTemplateConfiguration;
	/**
	 * Enforce that test lifecycle hooks are declared in the order they execute.
	 * See https://biomejs.dev/linter/rules/use-test-hooks-in-order
	 */
	useTestHooksInOrder?: UseTestHooksInOrderConfiguration;
	/**
	 * Enforce that lifecycle hooks appear before any test cases in the same block.
	 * See https://biomejs.dev/linter/rules/use-test-hooks-on-top
	 */
	useTestHooksOnTop?: UseTestHooksOnTopConfiguration;
	/**
	 * Enforce that class methods utilize this.
	 * See https://biomejs.dev/linter/rules/use-this-in-class-methods
	 */
	useThisInClassMethods?: UseThisInClassMethodsConfiguration;
	/**
	 * Require new when throwing an error.
	 * See https://biomejs.dev/linter/rules/use-throw-new-error
	 */
	useThrowNewError?: UseThrowNewErrorConfiguration;
	/**
	 * Disallow throwing non-Error values.
	 * See https://biomejs.dev/linter/rules/use-throw-only-error
	 */
	useThrowOnlyError?: UseThrowOnlyErrorConfiguration;
	/**
	 * Enforce the use of String.trimStart() and String.trimEnd() over String.trimLeft() and String.trimRight().
	 * See https://biomejs.dev/linter/rules/use-trim-start-end
	 */
	useTrimStartEnd?: UseTrimStartEndConfiguration;
	/**
	 * Enforce the use of the u or v flag for regular expressions.
	 * See https://biomejs.dev/linter/rules/use-unicode-regex
	 */
	useUnicodeRegex?: UseUnicodeRegexConfiguration;
	/**
	 * Disallow overload signatures that can be unified into a single signature.
	 * See https://biomejs.dev/linter/rules/use-unified-type-signatures
	 */
	useUnifiedTypeSignatures?: UseUnifiedTypeSignaturesConfiguration;
	/**
	 * Require var declarations to appear at the top of their containing scope.
	 * See https://biomejs.dev/linter/rules/use-vars-on-top
	 */
	useVarsOnTop?: UseVarsOnTopConfiguration;
	/**
	 * Enforce a consistent declaration style for Vue's defineProps macro.
	 * See https://biomejs.dev/linter/rules/use-vue-consistent-define-props-declaration
	 */
	useVueConsistentDefinePropsDeclaration?: UseVueConsistentDefinePropsDeclarationConfiguration;
	/**
	 * Enforce a consistent style for v-bind in Vue templates.
	 * See https://biomejs.dev/linter/rules/use-vue-consistent-v-bind-style
	 */
	useVueConsistentVBindStyle?: UseVueConsistentVBindStyleConfiguration;
	/**
	 * Enforce a consistent style for v-on in Vue templates.
	 * See https://biomejs.dev/linter/rules/use-vue-consistent-v-on-style
	 */
	useVueConsistentVOnStyle?: UseVueConsistentVOnStyleConfiguration;
	/**
	 * Enforce specific order of Vue compiler macros.
	 * See https://biomejs.dev/linter/rules/use-vue-define-macros-order
	 */
	useVueDefineMacrosOrder?: UseVueDefineMacrosOrderConfiguration;
	/**
	 * Disallow uppercase letters in Vue template attribute names.
	 * See https://biomejs.dev/linter/rules/use-vue-hyphenated-attributes
	 */
	useVueHyphenatedAttributes?: UseVueHyphenatedAttributesConfiguration;
	/**
	 * Enforce multi-word component names in Vue components.
	 * See https://biomejs.dev/linter/rules/use-vue-multi-word-component-names
	 */
	useVueMultiWordComponentNames?: UseVueMultiWordComponentNamesConfiguration;
	/**
	 * Enforces Promise syntax when using Vue nextTick.
	 * See https://biomejs.dev/linter/rules/use-vue-next-tick-promise
	 */
	useVueNextTickPromise?: UseVueNextTickPromiseConfiguration;
}
/**
 * Configures all rules in one lint group.
 */
export interface Suspicious {
	/**
	 * Disallow the use of alert, confirm, and prompt.
	 * See https://biomejs.dev/linter/rules/no-alert
	 */
	noAlert?: NoAlertConfiguration;
	/**
	 * Use standard constants instead of approximated literals.
	 * See https://biomejs.dev/linter/rules/no-approximative-numeric-constant
	 */
	noApproximativeNumericConstant?: NoApproximativeNumericConstantConfiguration;
	/**
	 * Discourage the usage of Array index in keys.
	 * See https://biomejs.dev/linter/rules/no-array-index-key
	 */
	noArrayIndexKey?: NoArrayIndexKeyConfiguration;
	/**
	 * Disallow assignments in expressions.
	 * See https://biomejs.dev/linter/rules/no-assign-in-expressions
	 */
	noAssignInExpressions?: NoAssignInExpressionsConfiguration;
	/**
	 * Disallows using an async function as a Promise executor.
	 * See https://biomejs.dev/linter/rules/no-async-promise-executor
	 */
	noAsyncPromiseExecutor?: NoAsyncPromiseExecutorConfiguration;
	/**
	 * Disallow ineffective ordering in files.includes patterns.
	 * See https://biomejs.dev/linter/rules/no-biome-first-exception
	 */
	noBiomeFirstException?: NoBiomeFirstExceptionConfiguration;
	/**
	 * Disallow bitwise operators.
	 * See https://biomejs.dev/linter/rules/no-bitwise-operators
	 */
	noBitwiseOperators?: NoBitwiseOperatorsConfiguration;
	/**
	 * Disallow reassigning exceptions in catch clauses.
	 * See https://biomejs.dev/linter/rules/no-catch-assign
	 */
	noCatchAssign?: NoCatchAssignConfiguration;
	/**
	 * Disallow reassigning class members.
	 * See https://biomejs.dev/linter/rules/no-class-assign
	 */
	noClassAssign?: NoClassAssignConfiguration;
	/**
	 * Prevent comments from being inserted as text nodes.
	 * See https://biomejs.dev/linter/rules/no-comment-text
	 */
	noCommentText?: NoCommentTextConfiguration;
	/**
	 * Disallow comparing against -0.
	 * See https://biomejs.dev/linter/rules/no-compare-neg-zero
	 */
	noCompareNegZero?: NoCompareNegZeroConfiguration;
	/**
	 * Disallow conditional expect() calls inside tests.
	 * See https://biomejs.dev/linter/rules/no-conditional-expect
	 */
	noConditionalExpect?: NoConditionalExpectConfiguration;
	/**
	 * Disallow labeled statements that are not loops.
	 * See https://biomejs.dev/linter/rules/no-confusing-labels
	 */
	noConfusingLabels?: NoConfusingLabelsConfiguration;
	/**
	 * Disallow void type outside of generic or return types.
	 * See https://biomejs.dev/linter/rules/no-confusing-void-type
	 */
	noConfusingVoidType?: NoConfusingVoidTypeConfiguration;
	/**
	 * Disallow the use of console.
	 * See https://biomejs.dev/linter/rules/no-console
	 */
	noConsole?: NoConsoleConfiguration;
	/**
	 * Disallow TypeScript const enum.
	 * See https://biomejs.dev/linter/rules/no-const-enum
	 */
	noConstEnum?: NoConstEnumConfiguration;
	/**
	 * Disallow expressions where the operation doesn't affect the value.
	 * See https://biomejs.dev/linter/rules/no-constant-binary-expressions
	 */
	noConstantBinaryExpressions?: NoConstantBinaryExpressionsConfiguration;
	/**
	 * Prevents from having control characters and some escape sequences that match control characters in regular expression literals.
	 * See https://biomejs.dev/linter/rules/no-control-characters-in-regex
	 */
	noControlCharactersInRegex?: NoControlCharactersInRegexConfiguration;
	/**
	 * Disallow the use of debugger.
	 * See https://biomejs.dev/linter/rules/no-debugger
	 */
	noDebugger?: NoDebuggerConfiguration;
	/**
	 * Restrict imports of deprecated exports.
	 * See https://biomejs.dev/linter/rules/no-deprecated-imports
	 */
	noDeprecatedImports?: NoDeprecatedImportsConfiguration;
	/**
	 * Disallow deprecated media types.
	 * See https://biomejs.dev/linter/rules/no-deprecated-media-type
	 */
	noDeprecatedMediaType?: NoDeprecatedMediaTypeConfiguration;
	/**
	 * Disallow direct assignments to document.cookie.
	 * See https://biomejs.dev/linter/rules/no-document-cookie
	 */
	noDocumentCookie?: NoDocumentCookieConfiguration;
	/**
	 * Prevents importing next/document outside of pages/_document.jsx in Next.js projects.
	 * See https://biomejs.dev/linter/rules/no-document-import-in-page
	 */
	noDocumentImportInPage?: NoDocumentImportInPageConfiguration;
	/**
	 * Require the use of === and !==.
	 * See https://biomejs.dev/linter/rules/no-double-equals
	 */
	noDoubleEquals?: NoDoubleEqualsConfiguration;
	/**
	 * Require .where() to be called when using .delete() with Drizzle ORM.
	 * See https://biomejs.dev/linter/rules/no-drizzle-delete-without-where
	 */
	noDrizzleDeleteWithoutWhere?: NoDrizzleDeleteWithoutWhereConfiguration;
	/**
	 * Require .where() to be called when using .update() with Drizzle ORM.
	 * See https://biomejs.dev/linter/rules/no-drizzle-update-without-where
	 */
	noDrizzleUpdateWithoutWhere?: NoDrizzleUpdateWithoutWhereConfiguration;
	/**
	 * Disallow duplicate @import rules.
	 * See https://biomejs.dev/linter/rules/no-duplicate-at-import-rules
	 */
	noDuplicateAtImportRules?: NoDuplicateAtImportRulesConfiguration;
	/**
	 * Disallow duplicate case labels.
	 * See https://biomejs.dev/linter/rules/no-duplicate-case
	 */
	noDuplicateCase?: NoDuplicateCaseConfiguration;
	/**
	 * Disallow duplicate class members.
	 * See https://biomejs.dev/linter/rules/no-duplicate-class-members
	 */
	noDuplicateClassMembers?: NoDuplicateClassMembersConfiguration;
	/**
	 * Disallow duplicate custom properties within declaration blocks.
	 * See https://biomejs.dev/linter/rules/no-duplicate-custom-properties
	 */
	noDuplicateCustomProperties?: NoDuplicateCustomPropertiesConfiguration;
	/**
	 * Disallow duplicate dependencies in package.json.
	 * See https://biomejs.dev/linter/rules/no-duplicate-dependencies
	 */
	noDuplicateDependencies?: NoDuplicateDependenciesConfiguration;
	/**
	 * Disallow duplicate conditions in if-else-if chains.
	 * See https://biomejs.dev/linter/rules/no-duplicate-else-if
	 */
	noDuplicateElseIf?: NoDuplicateElseIfConfiguration;
	/**
	 * Disallow duplicate enum member values.
	 * See https://biomejs.dev/linter/rules/no-duplicate-enum-values
	 */
	noDuplicateEnumValues?: NoDuplicateEnumValuesConfiguration;
	/**
	 * Disallow duplicate names inside GraphQL operations.
	 * See https://biomejs.dev/linter/rules/no-duplicate-fields
	 */
	noDuplicateFields?: NoDuplicateFieldsConfiguration;
	/**
	 * Disallow duplicate names in font-family lists.
	 * See https://biomejs.dev/linter/rules/no-duplicate-font-names
	 */
	noDuplicateFontNames?: NoDuplicateFontNamesConfiguration;
	/**
	 * Require unique operation names within a GraphQL document.
	 * See https://biomejs.dev/linter/rules/no-duplicate-graphql-operation-name
	 */
	noDuplicateGraphqlOperationName?: NoDuplicateGraphqlOperationNameConfiguration;
	/**
	 * Disallow duplicate JSX properties.
	 * See https://biomejs.dev/linter/rules/no-duplicate-jsx-props
	 */
	noDuplicateJsxProps?: NoDuplicateJsxPropsConfiguration;
	/**
	 * Disallow duplicate keys in JSON objects.
	 * See https://biomejs.dev/linter/rules/no-duplicate-object-keys
	 */
	noDuplicateObjectKeys?: NoDuplicateObjectKeysConfiguration;
	/**
	 * Disallow duplicate function parameter name.
	 * See https://biomejs.dev/linter/rules/no-duplicate-parameters
	 */
	noDuplicateParameters?: NoDuplicateParametersConfiguration;
	/**
	 * Disallow duplicate properties within declaration blocks.
	 * See https://biomejs.dev/linter/rules/no-duplicate-properties
	 */
	noDuplicateProperties?: NoDuplicatePropertiesConfiguration;
	/**
	 * Disallow duplicate selectors.
	 * See https://biomejs.dev/linter/rules/no-duplicate-selectors
	 */
	noDuplicateSelectors?: NoDuplicateSelectorsConfiguration;
	/**
	 * Disallow duplicate selectors within keyframe blocks.
	 * See https://biomejs.dev/linter/rules/no-duplicate-selectors-keyframe-block
	 */
	noDuplicateSelectorsKeyframeBlock?: NoDuplicateSelectorsKeyframeBlockConfiguration;
	/**
	 * A describe block should not contain duplicate hooks.
	 * See https://biomejs.dev/linter/rules/no-duplicate-test-hooks
	 */
	noDuplicateTestHooks?: NoDuplicateTestHooksConfiguration;
	/**
	 * Disallow JSX prop spreading the same identifier multiple times.
	 * See https://biomejs.dev/linter/rules/no-duplicated-spread-props
	 */
	noDuplicatedSpreadProps?: NoDuplicatedSpreadPropsConfiguration;
	/**
	 * Disallow empty CSS blocks.
	 * See https://biomejs.dev/linter/rules/no-empty-block
	 */
	noEmptyBlock?: NoEmptyBlockConfiguration;
	/**
	 * Disallow empty block statements and static blocks.
	 * See https://biomejs.dev/linter/rules/no-empty-block-statements
	 */
	noEmptyBlockStatements?: NoEmptyBlockStatementsConfiguration;
	/**
	 * Disallow the declaration of empty interfaces.
	 * See https://biomejs.dev/linter/rules/no-empty-interface
	 */
	noEmptyInterface?: NoEmptyInterfaceConfiguration;
	/**
	 * Disallow empty keys in JSON objects.
	 * See https://biomejs.dev/linter/rules/no-empty-object-keys
	 */
	noEmptyObjectKeys?: NoEmptyObjectKeysConfiguration;
	/**
	 * Disallow empty sources.
	 * See https://biomejs.dev/linter/rules/no-empty-source
	 */
	noEmptySource?: NoEmptySourceConfiguration;
	/**
	 * Require the use of === or !== for comparison with null.
	 * See https://biomejs.dev/linter/rules/no-equals-to-null
	 */
	noEqualsToNull?: NoEqualsToNullConfiguration;
	/**
	 * Disallow variables from evolving into any type through reassignments.
	 * See https://biomejs.dev/linter/rules/no-evolving-types
	 */
	noEvolvingTypes?: NoEvolvingTypesConfiguration;
	/**
	 * Disallow the any type usage.
	 * See https://biomejs.dev/linter/rules/no-explicit-any
	 */
	noExplicitAny?: NoExplicitAnyConfiguration;
	/**
	 * Disallow using export or module.exports in files containing tests.
	 * See https://biomejs.dev/linter/rules/no-exports-in-test
	 */
	noExportsInTest?: NoExportsInTestConfiguration;
	/**
	 * Prevents the wrong usage of the non-null assertion operator (!) in TypeScript files.
	 * See https://biomejs.dev/linter/rules/no-extra-non-null-assertion
	 */
	noExtraNonNullAssertion?: NoExtraNonNullAssertionConfiguration;
	/**
	 * Disallow fallthrough of switch clauses.
	 * See https://biomejs.dev/linter/rules/no-fallthrough-switch-clause
	 */
	noFallthroughSwitchClause?: NoFallthroughSwitchClauseConfiguration;
	/**
	 * Disallow focused tests.
	 * See https://biomejs.dev/linter/rules/no-focused-tests
	 */
	noFocusedTests?: NoFocusedTestsConfiguration;
	/**
	 * Disallow iterating using a for-in loop.
	 * See https://biomejs.dev/linter/rules/no-for-in
	 */
	noForIn?: NoForInConfiguration;
	/**
	 * Disallow reassigning function declarations.
	 * See https://biomejs.dev/linter/rules/no-function-assign
	 */
	noFunctionAssign?: NoFunctionAssignConfiguration;
	/**
	 * Disallow assignments to native objects and read-only global variables.
	 * See https://biomejs.dev/linter/rules/no-global-assign
	 */
	noGlobalAssign?: NoGlobalAssignConfiguration;
	/**
	 * Use Number.isFinite instead of global isFinite.
	 * See https://biomejs.dev/linter/rules/no-global-is-finite
	 */
	noGlobalIsFinite?: NoGlobalIsFiniteConfiguration;
	/**
	 * Use Number.isNaN instead of global isNaN.
	 * See https://biomejs.dev/linter/rules/no-global-is-nan
	 */
	noGlobalIsNan?: NoGlobalIsNanConfiguration;
	/**
	 * Prevent using the next/head module in pages/_document.js on Next.js projects.
	 * See https://biomejs.dev/linter/rules/no-head-import-in-document
	 */
	noHeadImportInDocument?: NoHeadImportInDocumentConfiguration;
	/**
	 * Disallow identical titles in test suites and test cases.
	 * See https://biomejs.dev/linter/rules/no-identical-test-title
	 */
	noIdenticalTestTitle?: NoIdenticalTestTitleConfiguration;
	/**
	 * Disallow use of implicit any type on variable declarations.
	 * See https://biomejs.dev/linter/rules/no-implicit-any-let
	 */
	noImplicitAnyLet?: NoImplicitAnyLetConfiguration;
	/**
	 * Disallow assigning a new value to an imported variable.
	 * See https://biomejs.dev/linter/rules/no-import-assign
	 */
	noImportAssign?: NoImportAssignConfiguration;
	/**
	 * Prevent import cycles.
	 * See https://biomejs.dev/linter/rules/no-import-cycles
	 */
	noImportCycles?: NoImportCyclesConfiguration;
	/**
	 * Disallow !important in @keyframes declarations.
	 * See https://biomejs.dev/linter/rules/no-important-in-keyframe
	 */
	noImportantInKeyframe?: NoImportantInKeyframeConfiguration;
	/**
	 * Disallow whitespace characters that CSS does not treat as normal spaces.
	 * See https://biomejs.dev/linter/rules/no-irregular-whitespace
	 */
	noIrregularWhitespace?: NoIrregularWhitespaceConfiguration;
	/**
	 * Flags text nodes with a trailing $ before a JSX expression.
	 * See https://biomejs.dev/linter/rules/no-jsx-leaked-dollar
	 */
	noJsxLeakedDollar?: NoJsxLeakedDollarConfiguration;
	/**
	 * Disallow labels that share a name with a variable.
	 * See https://biomejs.dev/linter/rules/no-label-var
	 */
	noLabelVar?: NoLabelVarConfiguration;
	/**
	 * Prevent problematic leaked values from being rendered.
	 * See https://biomejs.dev/linter/rules/no-leaked-render
	 */
	noLeakedRender?: NoLeakedRenderConfiguration;
	/**
	 * Disallow functions created inside loops when they use variables that can change.
	 * See https://biomejs.dev/linter/rules/no-loop-func
	 */
	noLoopFunc?: NoLoopFuncConfiguration;
	/**
	 * Disallow characters made with multiple code points in character class syntax.
	 * See https://biomejs.dev/linter/rules/no-misleading-character-class
	 */
	noMisleadingCharacterClass?: NoMisleadingCharacterClassConfiguration;
	/**
	 * Enforce proper usage of new and constructor.
	 * See https://biomejs.dev/linter/rules/no-misleading-instantiator
	 */
	noMisleadingInstantiator?: NoMisleadingInstantiatorConfiguration;
	/**
	 * Checks that the assertion function, for example expect, is placed inside an it() function call.
	 * See https://biomejs.dev/linter/rules/no-misplaced-assertion
	 */
	noMisplacedAssertion?: NoMisplacedAssertionConfiguration;
	/**
	 * Disallow shorthand assign when variable appears on both sides.
	 * See https://biomejs.dev/linter/rules/no-misrefactored-shorthand-assign
	 */
	noMisrefactoredShorthandAssign?: NoMisrefactoredShorthandAssignConfiguration;
	/**
	 * Disallow nested .then() or .catch() promise calls.
	 * See https://biomejs.dev/linter/rules/no-nested-promises
	 */
	noNestedPromises?: NoNestedPromisesConfiguration;
	/**
	 * Disallow non-null assertions after optional chaining expressions.
	 * See https://biomejs.dev/linter/rules/no-non-null-asserted-optional-chain
	 */
	noNonNullAssertedOptionalChain?: NoNonNullAssertedOptionalChainConfiguration;
	/**
	 * Disallow octal escape sequences in string literals.
	 * See https://biomejs.dev/linter/rules/no-octal-escape
	 */
	noOctalEscape?: NoOctalEscapeConfiguration;
	/**
	 * Disallow function parameters that are only used in recursive calls.
	 * See https://biomejs.dev/linter/rules/no-parameters-only-used-in-recursion
	 */
	noParametersOnlyUsedInRecursion?: NoParametersOnlyUsedInRecursionConfiguration;
	/**
	 * Disallow usage of the { force: true } option.
	 * See https://biomejs.dev/linter/rules/no-playwright-force-option
	 */
	noPlaywrightForceOption?: NoPlaywrightForceOptionConfiguration;
	/**
	 * Disallow usage of the networkidle option.
	 * See https://biomejs.dev/linter/rules/no-playwright-networkidle
	 */
	noPlaywrightNetworkidle?: NoPlaywrightNetworkidleConfiguration;
	/**
	 * Disallow using page.pause().
	 * See https://biomejs.dev/linter/rules/no-playwright-page-pause
	 */
	noPlaywrightPagePause?: NoPlaywrightPagePauseConfiguration;
	/**
	 * Disallow using page.waitForNavigation().
	 * See https://biomejs.dev/linter/rules/no-playwright-wait-for-navigation
	 */
	noPlaywrightWaitForNavigation?: NoPlaywrightWaitForNavigationConfiguration;
	/**
	 * Disallow using page.waitForTimeout().
	 * See https://biomejs.dev/linter/rules/no-playwright-wait-for-timeout
	 */
	noPlaywrightWaitForTimeout?: NoPlaywrightWaitForTimeoutConfiguration;
	/**
	 * Disallow the use of the deprecated __proto__ object property.
	 * See https://biomejs.dev/linter/rules/no-proto
	 */
	noProto?: NoProtoConfiguration;
	/**
	 * Disallow direct use of Object.prototype builtins.
	 * See https://biomejs.dev/linter/rules/no-prototype-builtins
	 */
	noPrototypeBuiltins?: NoPrototypeBuiltinsConfiguration;
	/**
	 * Disallow quickfix.biome in supported editor settings.
	 * See https://biomejs.dev/linter/rules/no-quickfix-biome
	 */
	noQuickfixBiome?: NoQuickfixBiomeConfiguration;
	/**
	 * Replaces usages of forwardRef with passing ref as a prop.
	 * See https://biomejs.dev/linter/rules/no-react-forward-ref
	 */
	noReactForwardRef?: NoReactForwardRefConfiguration;
	/**
	 * Disallow deep imports from the react-native package.
	 * See https://biomejs.dev/linter/rules/no-react-native-deep-imports
	 */
	noReactNativeDeepImports?: NoReactNativeDeepImportsConfiguration;
	/**
	 * Prevents React-specific JSX properties from being used.
	 * See https://biomejs.dev/linter/rules/no-react-specific-props
	 */
	noReactSpecificProps?: NoReactSpecificPropsConfiguration;
	/**
	 * Disallow string refs in React components.
	 * See https://biomejs.dev/linter/rules/no-react-string-refs
	 */
	noReactStringRefs?: NoReactStringRefsConfiguration;
	/**
	 * Disallow variable, function, class, and type redeclarations in the same scope.
	 * See https://biomejs.dev/linter/rules/no-redeclare
	 */
	noRedeclare?: NoRedeclareConfiguration;
	/**
	 * Prevents from having redundant "use strict".
	 * See https://biomejs.dev/linter/rules/no-redundant-use-strict
	 */
	noRedundantUseStrict?: NoRedundantUseStrictConfiguration;
	/**
	 * Disallow assignments in return statements.
	 * See https://biomejs.dev/linter/rules/no-return-assign
	 */
	noReturnAssign?: NoReturnAssignConfiguration;
	/**
	 * Disallow comparisons where both sides are exactly the same.
	 * See https://biomejs.dev/linter/rules/no-self-compare
	 */
	noSelfCompare?: NoSelfCompareConfiguration;
	/**
	 * Disallow variable declarations from shadowing variables declared in the outer scope.
	 * See https://biomejs.dev/linter/rules/no-shadow
	 */
	noShadow?: NoShadowConfiguration;
	/**
	 * Disallow identifiers from shadowing restricted names.
	 * See https://biomejs.dev/linter/rules/no-shadow-restricted-names
	 */
	noShadowRestrictedNames?: NoShadowRestrictedNamesConfiguration;
	/**
	 * Disallow shorthand properties that override earlier, more specific properties.
	 * See https://biomejs.dev/linter/rules/no-shorthand-property-overrides
	 */
	noShorthandPropertyOverrides?: NoShorthandPropertyOverridesConfiguration;
	/**
	 * Disallow disabled tests.
	 * See https://biomejs.dev/linter/rules/no-skipped-tests
	 */
	noSkippedTests?: NoSkippedTestsConfiguration;
	/**
	 * Prevents the use of sparse arrays (arrays with holes).
	 * See https://biomejs.dev/linter/rules/no-sparse-array
	 */
	noSparseArray?: NoSparseArrayConfiguration;
	/**
	 * It detects possible "wrong" semicolons inside JSX elements.
	 * See https://biomejs.dev/linter/rules/no-suspicious-semicolon-in-jsx
	 */
	noSuspiciousSemicolonInJsx?: NoSuspiciousSemicolonInJsxConfiguration;
	/**
	 * Disallow template literal placeholder syntax in regular strings.
	 * See https://biomejs.dev/linter/rules/no-template-curly-in-string
	 */
	noTemplateCurlyInString?: NoTemplateCurlyInStringConfiguration;
	/**
	 * Disallow then property.
	 * See https://biomejs.dev/linter/rules/no-then-property
	 */
	noThenProperty?: NoThenPropertyConfiguration;
	/**
	 * Prevents the use of the TypeScript directive @ts-ignore.
	 * See https://biomejs.dev/linter/rules/no-ts-ignore
	 */
	noTsIgnore?: NoTsIgnoreConfiguration;
	/**
	 * Disallow let or var variables that are read but never assigned.
	 * See https://biomejs.dev/linter/rules/no-unassigned-variables
	 */
	noUnassignedVariables?: NoUnassignedVariablesConfiguration;
	/**
	 * Disallow the use of undeclared environment variables.
	 * See https://biomejs.dev/linter/rules/no-undeclared-env-vars
	 */
	noUndeclaredEnvVars?: NoUndeclaredEnvVarsConfiguration;
	/**
	 * Disallow unrecognized CSS at-rules.
	 * See https://biomejs.dev/linter/rules/no-unknown-at-rules
	 */
	noUnknownAtRules?: NoUnknownAtRulesConfiguration;
	/**
	 * Disallow unknown DOM properties.
	 * See https://biomejs.dev/linter/rules/no-unknown-attribute
	 */
	noUnknownAttribute?: NoUnknownAttributeConfiguration;
	/**
	 * Disallow conditions that always evaluate to the same value.
	 * See https://biomejs.dev/linter/rules/no-unnecessary-conditions
	 */
	noUnnecessaryConditions?: NoUnnecessaryConditionsConfiguration;
	/**
	 * Disallow unsafe declaration merging between interfaces and classes.
	 * See https://biomejs.dev/linter/rules/no-unsafe-declaration-merging
	 */
	noUnsafeDeclarationMerging?: NoUnsafeDeclarationMergingConfiguration;
	/**
	 * Disallow using unsafe negation.
	 * See https://biomejs.dev/linter/rules/no-unsafe-negation
	 */
	noUnsafeNegation?: NoUnsafeNegationConfiguration;
	/**
	 * Disallow dependencies with untrusted licenses.
	 * See https://biomejs.dev/linter/rules/no-untrusted-licenses
	 */
	noUntrustedLicenses?: NoUntrustedLicensesConfiguration;
	/**
	 * Disallow expression statements that are neither a function call nor an assignment.
	 * See https://biomejs.dev/linter/rules/no-unused-expressions
	 */
	noUnusedExpressions?: NoUnusedExpressionsConfiguration;
	/**
	 * Disallow unnecessary escapes in string literals.
	 * See https://biomejs.dev/linter/rules/no-useless-escape-in-string
	 */
	noUselessEscapeInString?: NoUselessEscapeInStringConfiguration;
	/**
	 * Disallow useless backreferences in regular expression literals that always match an empty string.
	 * See https://biomejs.dev/linter/rules/no-useless-regex-backrefs
	 */
	noUselessRegexBackrefs?: NoUselessRegexBackrefsConfiguration;
	/**
	 * Disallow the use of var.
	 * See https://biomejs.dev/linter/rules/no-var
	 */
	noVar?: NoVarConfiguration;
	/**
	 * Disallows using arrow functions when defining a watcher.
	 * See https://biomejs.dev/linter/rules/no-vue-arrow-func-in-watch
	 */
	noVueArrowFuncInWatch?: NoVueArrowFuncInWatchConfiguration;
	/**
	 * Disallow with statements in non-strict contexts.
	 * See https://biomejs.dev/linter/rules/no-with
	 */
	noWith?: NoWithConfiguration;
	/**
	 * Selects the baseline set of lint rules for a non-nursery group. `recommended`
	 * enables the group's recommended rules, `all` enables all rules in the group, and
	 * `none` starts with no rules enabled in the group. Explicit rule settings override
	 * this group preset, which overrides `linter.rules.preset` for the group.
	 */
	preset?: PresetConfig;
	/**
	 * Enables or disables the recommended rules in a non-nursery group. The group's
	 * `preset` setting takes precedence when both options are set.
	 */
	recommended?: boolean;
	/**
	 * Disallow the use of overload signatures that are not next to each other.
	 * See https://biomejs.dev/linter/rules/use-adjacent-overload-signatures
	 */
	useAdjacentOverloadSignatures?: UseAdjacentOverloadSignaturesConfiguration;
	/**
	 * Require Array#sort and Array#toSorted calls to always provide a compareFunction.
	 * See https://biomejs.dev/linter/rules/use-array-sort-compare
	 */
	useArraySortCompare?: UseArraySortCompareConfiguration;
	/**
	 * Ensure async functions utilize await.
	 * See https://biomejs.dev/linter/rules/use-await
	 */
	useAwait?: UseAwaitConfiguration;
	/**
	 * Disallow CSS properties, values, at-rules, functions, and selectors that are not part of the configured Baseline.
	 * See https://biomejs.dev/linter/rules/use-baseline
	 */
	useBaseline?: UseBaselineConfiguration;
	/**
	 * Prefer folder exclusions that prevent Biome from scanning the folder.
	 * See https://biomejs.dev/linter/rules/use-biome-ignore-folder
	 */
	useBiomeIgnoreFolder?: UseBiomeIgnoreFolderConfiguration;
	/**
	 * Enforce default clauses in switch statements to be last.
	 * See https://biomejs.dev/linter/rules/use-default-switch-clause-last
	 */
	useDefaultSwitchClauseLast?: UseDefaultSwitchClauseLastConfiguration;
	/**
	 * Require a valid deletion date on the @deprecated directive.
	 * See https://biomejs.dev/linter/rules/use-deprecated-date
	 */
	useDeprecatedDate?: UseDeprecatedDateConfiguration;
	/**
	 * Enforce passing a message value when creating a built-in error.
	 * See https://biomejs.dev/linter/rules/use-error-message
	 */
	useErrorMessage?: UseErrorMessageConfiguration;
	/**
	 * Ensure that test functions contain at least one expect() or similar assertion.
	 * See https://biomejs.dev/linter/rules/use-expect
	 */
	useExpect?: UseExpectConfiguration;
	/**
	 * Enforce get methods to always return a value.
	 * See https://biomejs.dev/linter/rules/use-getter-return
	 */
	useGetterReturn?: UseGetterReturnConfiguration;
	/**
	 * Enforces the use of a recommended display strategy with Google Fonts.
	 * See https://biomejs.dev/linter/rules/use-google-font-display
	 */
	useGoogleFontDisplay?: UseGoogleFontDisplayConfiguration;
	/**
	 * Require for-in loops to include an if statement.
	 * See https://biomejs.dev/linter/rules/use-guard-for-in
	 */
	useGuardForIn?: UseGuardForInConfiguration;
	/**
	 * Use Array.isArray() instead of instanceof Array.
	 * See https://biomejs.dev/linter/rules/use-is-array
	 */
	useIsArray?: UseIsArrayConfiguration;
	/**
	 * Enforce consistent return values in iterable callbacks.
	 * See https://biomejs.dev/linter/rules/use-iterable-callback-return
	 */
	useIterableCallbackReturn?: UseIterableCallbackReturnConfiguration;
	/**
	 * Require using the namespace keyword over the module keyword to declare TypeScript namespaces.
	 * See https://biomejs.dev/linter/rules/use-namespace-keyword
	 */
	useNamespaceKeyword?: UseNamespaceKeywordConfiguration;
	/**
	 * Enforce using the digits argument with Number#toFixed().
	 * See https://biomejs.dev/linter/rules/use-number-to-fixed-digits-argument
	 */
	useNumberToFixedDigitsArgument?: UseNumberToFixedDigitsArgumentConfiguration;
	/**
	 * Require configured scripts in package.json.
	 * See https://biomejs.dev/linter/rules/use-required-scripts
	 */
	useRequiredScripts?: UseRequiredScriptsConfiguration;
	/**
	 * Keep component styles scoped in Vue and Astro files.
	 * See https://biomejs.dev/linter/rules/use-scoped-styles
	 */
	useScopedStyles?: UseScopedStylesConfiguration;
	/**
	 * Use static Response methods instead of new Response() constructor when possible.
	 * See https://biomejs.dev/linter/rules/use-static-response-methods
	 */
	useStaticResponseMethods?: UseStaticResponseMethodsConfiguration;
	/**
	 * Enforce the use of the directive "use strict" in script files.
	 * See https://biomejs.dev/linter/rules/use-strict-mode
	 */
	useStrictMode?: UseStrictModeConfiguration;
}
/**
 * Matches case-sensitive paths with `/` separators. Supports `*` within a path segment,
 * segment-only `**`, brace alternatives such as `{js,ts}`, backslash escaping, and leading `!` or
 * `!!` negation. Does not support `?`, character classes, nested brace alternatives, partial
 * globstars, or consecutive globstars.
 */
export type Glob = string;
export type PluginResolvePath = "project" | "config";
export type RuleAssistPlainConfiguration = "off" | "on";
export interface RuleAssistWithNoDuplicateClassesOptions {
	level: RuleAssistPlainConfiguration;
	options: NoDuplicateClassesOptions;
}
export interface RuleAssistWithOrganizeImportsOptions {
	level: RuleAssistPlainConfiguration;
	options: OrganizeImportsOptions;
}
export interface RuleAssistWithUseGraphqlSortedArgumentsOptions {
	level: RuleAssistPlainConfiguration;
	options: UseGraphqlSortedArgumentsOptions;
}
export interface RuleAssistWithUseGraphqlSortedDefinitionsOptions {
	level: RuleAssistPlainConfiguration;
	options: UseGraphqlSortedDefinitionsOptions;
}
export interface RuleAssistWithUseGraphqlSortedVariablesOptions {
	level: RuleAssistPlainConfiguration;
	options: UseGraphqlSortedVariablesOptions;
}
export interface RuleAssistWithUseSortedAttributesOptions {
	level: RuleAssistPlainConfiguration;
	options: UseSortedAttributesOptions;
}
export interface RuleAssistWithUseSortedEnumMembersOptions {
	level: RuleAssistPlainConfiguration;
	options: UseSortedEnumMembersOptions;
}
export interface RuleAssistWithUseSortedInterfaceMembersOptions {
	level: RuleAssistPlainConfiguration;
	options: UseSortedInterfaceMembersOptions;
}
export interface RuleAssistWithUseSortedKeysOptions {
	level: RuleAssistPlainConfiguration;
	options: UseSortedKeysOptions;
}
export interface RuleAssistWithUseSortedPackageJsonOptions {
	level: RuleAssistPlainConfiguration;
	options: UseSortedPackageJsonOptions;
}
export interface RuleAssistWithUseSortedPropertiesOptions {
	level: RuleAssistPlainConfiguration;
	options: UseSortedPropertiesOptions;
}
export interface RuleAssistWithUseSortedSelectionSetOptions {
	level: RuleAssistPlainConfiguration;
	options: UseSortedSelectionSetOptions;
}
export interface RuleAssistWithUseSortedTypeFieldsOptions {
	level: RuleAssistPlainConfiguration;
	options: UseSortedTypeFieldsOptions;
}
export type NoAccessKeyConfiguration =
	RulePlainConfiguration | RuleWithNoAccessKeyOptions;
export type NoAmbiguousAnchorTextConfiguration =
	RulePlainConfiguration | RuleWithNoAmbiguousAnchorTextOptions;
export type NoAriaHiddenOnFocusableConfiguration =
	RulePlainConfiguration | RuleWithNoAriaHiddenOnFocusableOptions;
export type NoAriaUnsupportedElementsConfiguration =
	RulePlainConfiguration | RuleWithNoAriaUnsupportedElementsOptions;
export type NoAutofocusConfiguration =
	RulePlainConfiguration | RuleWithNoAutofocusOptions;
export type NoDistractingElementsConfiguration =
	RulePlainConfiguration | RuleWithNoDistractingElementsOptions;
export type NoHeaderScopeConfiguration =
	RulePlainConfiguration | RuleWithNoHeaderScopeOptions;
export type NoInteractiveElementToNoninteractiveRoleConfiguration =
	| RulePlainConfiguration
	| RuleWithNoInteractiveElementToNoninteractiveRoleOptions;
export type NoLabelWithoutControlConfiguration =
	RulePlainConfiguration | RuleWithNoLabelWithoutControlOptions;
export type NoNoninteractiveElementInteractionsConfiguration =
	RulePlainConfiguration | RuleWithNoNoninteractiveElementInteractionsOptions;
export type NoNoninteractiveElementToInteractiveRoleConfiguration =
	| RulePlainConfiguration
	| RuleWithNoNoninteractiveElementToInteractiveRoleOptions;
export type NoNoninteractiveTabindexConfiguration =
	RulePlainConfiguration | RuleWithNoNoninteractiveTabindexOptions;
export type NoPositiveTabindexConfiguration =
	RulePlainConfiguration | RuleWithNoPositiveTabindexOptions;
export type NoRedundantAltConfiguration =
	RulePlainConfiguration | RuleWithNoRedundantAltOptions;
export type NoRedundantRolesConfiguration =
	RulePlainConfiguration | RuleWithNoRedundantRolesOptions;
export type NoStaticElementInteractionsConfiguration =
	RulePlainConfiguration | RuleWithNoStaticElementInteractionsOptions;
export type NoSvgWithoutTitleConfiguration =
	RulePlainConfiguration | RuleWithNoSvgWithoutTitleOptions;
export type UseAltTextConfiguration =
	RulePlainConfiguration | RuleWithUseAltTextOptions;
export type UseAnchorContentConfiguration =
	RulePlainConfiguration | RuleWithUseAnchorContentOptions;
export type UseAriaActivedescendantWithTabindexConfiguration =
	RulePlainConfiguration | RuleWithUseAriaActivedescendantWithTabindexOptions;
export type UseAriaPropsForRoleConfiguration =
	RulePlainConfiguration | RuleWithUseAriaPropsForRoleOptions;
export type UseAriaPropsSupportedByRoleConfiguration =
	RulePlainConfiguration | RuleWithUseAriaPropsSupportedByRoleOptions;
export type UseButtonTypeConfiguration =
	RulePlainConfiguration | RuleWithUseButtonTypeOptions;
export type UseFocusableInteractiveConfiguration =
	RulePlainConfiguration | RuleWithUseFocusableInteractiveOptions;
export type UseGenericFontNamesConfiguration =
	RulePlainConfiguration | RuleWithUseGenericFontNamesOptions;
export type UseHeadingContentConfiguration =
	RulePlainConfiguration | RuleWithUseHeadingContentOptions;
export type UseHtmlLangConfiguration =
	RulePlainConfiguration | RuleWithUseHtmlLangOptions;
export type UseIframeTitleConfiguration =
	RulePlainConfiguration | RuleWithUseIframeTitleOptions;
export type UseKeyWithClickEventsConfiguration =
	RulePlainConfiguration | RuleWithUseKeyWithClickEventsOptions;
export type UseKeyWithMouseEventsConfiguration =
	RulePlainConfiguration | RuleWithUseKeyWithMouseEventsOptions;
export type UseMediaCaptionConfiguration =
	RulePlainConfiguration | RuleWithUseMediaCaptionOptions;
export type UseSemanticElementsConfiguration =
	RulePlainConfiguration | RuleWithUseSemanticElementsOptions;
export type UseValidAnchorConfiguration =
	RulePlainConfiguration | RuleWithUseValidAnchorOptions;
export type UseValidAriaPropsConfiguration =
	RulePlainConfiguration | RuleWithUseValidAriaPropsOptions;
export type UseValidAriaRoleConfiguration =
	RulePlainConfiguration | RuleWithUseValidAriaRoleOptions;
export type UseValidAriaValuesConfiguration =
	RulePlainConfiguration | RuleWithUseValidAriaValuesOptions;
export type UseValidAutocompleteConfiguration =
	RulePlainConfiguration | RuleWithUseValidAutocompleteOptions;
export type UseValidLangConfiguration =
	RulePlainConfiguration | RuleWithUseValidLangOptions;
export type NoAdjacentSpacesInRegexConfiguration =
	RulePlainConfiguration | RuleWithNoAdjacentSpacesInRegexOptions;
export type NoArgumentsConfiguration =
	RulePlainConfiguration | RuleWithNoArgumentsOptions;
export type NoBannedTypesConfiguration =
	RulePlainConfiguration | RuleWithNoBannedTypesOptions;
export type NoCommaOperatorConfiguration =
	RulePlainConfiguration | RuleWithNoCommaOperatorOptions;
export type NoDivRegexConfiguration =
	RulePlainConfiguration | RuleWithNoDivRegexOptions;
export type NoEmptyTypeParametersConfiguration =
	RulePlainConfiguration | RuleWithNoEmptyTypeParametersOptions;
export type NoExcessiveCognitiveComplexityConfiguration =
	RulePlainConfiguration | RuleWithNoExcessiveCognitiveComplexityOptions;
export type NoExcessiveLinesPerFunctionConfiguration =
	RulePlainConfiguration | RuleWithNoExcessiveLinesPerFunctionOptions;
export type NoExcessiveNestedCallbacksConfiguration =
	RulePlainConfiguration | RuleWithNoExcessiveNestedCallbacksOptions;
export type NoExcessiveNestedTestSuitesConfiguration =
	RulePlainConfiguration | RuleWithNoExcessiveNestedTestSuitesOptions;
export type NoExcessiveSelectorClassesConfiguration =
	RulePlainConfiguration | RuleWithNoExcessiveSelectorClassesOptions;
export type NoExtraBooleanCastConfiguration =
	RulePlainConfiguration | RuleWithNoExtraBooleanCastOptions;
export type NoFlatMapIdentityConfiguration =
	RulePlainConfiguration | RuleWithNoFlatMapIdentityOptions;
export type NoForEachConfiguration =
	RulePlainConfiguration | RuleWithNoForEachOptions;
export type NoImplicitCoercionsConfiguration =
	RulePlainConfiguration | RuleWithNoImplicitCoercionsOptions;
export type NoImportantStylesConfiguration =
	RulePlainConfiguration | RuleWithNoImportantStylesOptions;
export type NoPlaywrightUselessAwaitConfiguration =
	RulePlainConfiguration | RuleWithNoPlaywrightUselessAwaitOptions;
export type NoRedundantDefaultExportConfiguration =
	RulePlainConfiguration | RuleWithNoRedundantDefaultExportOptions;
export type NoStaticOnlyClassConfiguration =
	RulePlainConfiguration | RuleWithNoStaticOnlyClassOptions;
export type NoThisInStaticConfiguration =
	RulePlainConfiguration | RuleWithNoThisInStaticOptions;
export type NoUnnecessaryTemplateExpressionConfiguration =
	RulePlainConfiguration | RuleWithNoUnnecessaryTemplateExpressionOptions;
export type NoUselessCatchConfiguration =
	RulePlainConfiguration | RuleWithNoUselessCatchOptions;
export type NoUselessCatchBindingConfiguration =
	RulePlainConfiguration | RuleWithNoUselessCatchBindingOptions;
export type NoUselessConstructorConfiguration =
	RulePlainConfiguration | RuleWithNoUselessConstructorOptions;
export type NoUselessContinueConfiguration =
	RulePlainConfiguration | RuleWithNoUselessContinueOptions;
export type NoUselessEmptyExportConfiguration =
	RulePlainConfiguration | RuleWithNoUselessEmptyExportOptions;
export type NoUselessEscapeInRegexConfiguration =
	RulePlainConfiguration | RuleWithNoUselessEscapeInRegexOptions;
export type NoUselessFragmentsConfiguration =
	RulePlainConfiguration | RuleWithNoUselessFragmentsOptions;
export type NoUselessLabelConfiguration =
	RulePlainConfiguration | RuleWithNoUselessLabelOptions;
export type NoUselessLoneBlockStatementsConfiguration =
	RulePlainConfiguration | RuleWithNoUselessLoneBlockStatementsOptions;
export type NoUselessRenameConfiguration =
	RulePlainConfiguration | RuleWithNoUselessRenameOptions;
export type NoUselessReturnConfiguration =
	RulePlainConfiguration | RuleWithNoUselessReturnOptions;
export type NoUselessStringConcatConfiguration =
	RulePlainConfiguration | RuleWithNoUselessStringConcatOptions;
export type NoUselessStringRawConfiguration =
	RulePlainConfiguration | RuleWithNoUselessStringRawOptions;
export type NoUselessSwitchCaseConfiguration =
	RulePlainConfiguration | RuleWithNoUselessSwitchCaseOptions;
export type NoUselessTernaryConfiguration =
	RulePlainConfiguration | RuleWithNoUselessTernaryOptions;
export type NoUselessThisAliasConfiguration =
	RulePlainConfiguration | RuleWithNoUselessThisAliasOptions;
export type NoUselessTypeConstraintConfiguration =
	RulePlainConfiguration | RuleWithNoUselessTypeConstraintOptions;
export type NoUselessUndefinedConfiguration =
	RulePlainConfiguration | RuleWithNoUselessUndefinedOptions;
export type NoUselessUndefinedInitializationConfiguration =
	RulePlainConfiguration | RuleWithNoUselessUndefinedInitializationOptions;
export type NoVoidConfiguration =
	RulePlainConfiguration | RuleWithNoVoidOptions;
export type UseArrayFindConfiguration =
	RulePlainConfiguration | RuleWithUseArrayFindOptions;
export type UseArraySomeConfiguration =
	RulePlainConfiguration | RuleWithUseArraySomeOptions;
export type UseArrowFunctionConfiguration =
	RulePlainConfiguration | RuleWithUseArrowFunctionOptions;
export type UseDateNowConfiguration =
	RulePlainConfiguration | RuleWithUseDateNowOptions;
export type UseFlatMapConfiguration =
	RulePlainConfiguration | RuleWithUseFlatMapOptions;
export type UseIndexOfConfiguration =
	RulePlainConfiguration | RuleWithUseIndexOfOptions;
export type UseLiteralKeysConfiguration =
	RulePlainConfiguration | RuleWithUseLiteralKeysOptions;
export type UseMathMinMaxConfiguration =
	RulePlainConfiguration | RuleWithUseMathMinMaxOptions;
export type UseMaxParamsConfiguration =
	RulePlainConfiguration | RuleWithUseMaxParamsOptions;
export type UseNumericLiteralsConfiguration =
	RulePlainConfiguration | RuleWithUseNumericLiteralsOptions;
export type UseOptionalChainConfiguration =
	RulePlainConfiguration | RuleWithUseOptionalChainOptions;
export type UseRegexLiteralsConfiguration =
	RulePlainConfiguration | RuleWithUseRegexLiteralsOptions;
export type UseRegexpTestConfiguration =
	RulePlainConfiguration | RuleWithUseRegexpTestOptions;
export type UseSimpleNumberKeysConfiguration =
	RulePlainConfiguration | RuleWithUseSimpleNumberKeysOptions;
export type UseSimplifiedLogicExpressionConfiguration =
	RulePlainConfiguration | RuleWithUseSimplifiedLogicExpressionOptions;
export type UseWhileConfiguration =
	RulePlainConfiguration | RuleWithUseWhileOptions;
export type NoBeforeInteractiveScriptOutsideDocumentConfiguration =
	| RulePlainConfiguration
	| RuleWithNoBeforeInteractiveScriptOutsideDocumentOptions;
export type NoChildrenPropConfiguration =
	RulePlainConfiguration | RuleWithNoChildrenPropOptions;
export type NoComponentHookFactoriesConfiguration =
	RulePlainConfiguration | RuleWithNoComponentHookFactoriesOptions;
export type NoConstAssignConfiguration =
	RulePlainConfiguration | RuleWithNoConstAssignOptions;
export type NoConstantConditionConfiguration =
	RulePlainConfiguration | RuleWithNoConstantConditionOptions;
export type NoConstantMathMinMaxClampConfiguration =
	RulePlainConfiguration | RuleWithNoConstantMathMinMaxClampOptions;
export type NoConstructorReturnConfiguration =
	RulePlainConfiguration | RuleWithNoConstructorReturnOptions;
export type NoDuplicateArgumentNamesConfiguration =
	RulePlainConfiguration | RuleWithNoDuplicateArgumentNamesOptions;
export type NoDuplicateAttributesConfiguration =
	RulePlainConfiguration | RuleWithNoDuplicateAttributesOptions;
export type NoDuplicateEnumValueNamesConfiguration =
	RulePlainConfiguration | RuleWithNoDuplicateEnumValueNamesOptions;
export type NoDuplicateFieldDefinitionNamesConfiguration =
	RulePlainConfiguration | RuleWithNoDuplicateFieldDefinitionNamesOptions;
export type NoDuplicateInputFieldNamesConfiguration =
	RulePlainConfiguration | RuleWithNoDuplicateInputFieldNamesOptions;
export type NoDuplicateVariableNamesConfiguration =
	RulePlainConfiguration | RuleWithNoDuplicateVariableNamesOptions;
export type NoEmptyCharacterClassInRegexConfiguration =
	RulePlainConfiguration | RuleWithNoEmptyCharacterClassInRegexOptions;
export type NoEmptyPatternConfiguration =
	RulePlainConfiguration | RuleWithNoEmptyPatternOptions;
export type NoGlobalDirnameFilenameConfiguration =
	RulePlainConfiguration | RuleWithNoGlobalDirnameFilenameOptions;
export type NoGlobalObjectCallsConfiguration =
	RulePlainConfiguration | RuleWithNoGlobalObjectCallsOptions;
export type NoInnerDeclarationsConfiguration =
	RulePlainConfiguration | RuleWithNoInnerDeclarationsOptions;
export type NoInvalidBuiltinInstantiationConfiguration =
	RulePlainConfiguration | RuleWithNoInvalidBuiltinInstantiationOptions;
export type NoInvalidConstructorSuperConfiguration =
	RulePlainConfiguration | RuleWithNoInvalidConstructorSuperOptions;
export type NoInvalidDirectionInLinearGradientConfiguration =
	RulePlainConfiguration | RuleWithNoInvalidDirectionInLinearGradientOptions;
export type NoInvalidGridAreasConfiguration =
	RulePlainConfiguration | RuleWithNoInvalidGridAreasOptions;
export type NoInvalidPositionAtImportRuleConfiguration =
	RulePlainConfiguration | RuleWithNoInvalidPositionAtImportRuleOptions;
export type NoInvalidUseBeforeDeclarationConfiguration =
	RulePlainConfiguration | RuleWithNoInvalidUseBeforeDeclarationOptions;
export type NoJsxNamespaceConfiguration =
	RulePlainConfiguration | RuleWithNoJsxNamespaceOptions;
export type NoMissingVarFunctionConfiguration =
	RulePlainConfiguration | RuleWithNoMissingVarFunctionOptions;
export type NoNestedComponentDefinitionsConfiguration =
	RulePlainConfiguration | RuleWithNoNestedComponentDefinitionsOptions;
export type NoNextAsyncClientComponentConfiguration =
	RulePlainConfiguration | RuleWithNoNextAsyncClientComponentOptions;
export type NoNodejsModulesConfiguration =
	RulePlainConfiguration | RuleWithNoNodejsModulesOptions;
export type NoNonoctalDecimalEscapeConfiguration =
	RulePlainConfiguration | RuleWithNoNonoctalDecimalEscapeOptions;
export type NoPlaywrightMissingAwaitConfiguration =
	RulePlainConfiguration | RuleWithNoPlaywrightMissingAwaitOptions;
export type NoPrecisionLossConfiguration =
	RulePlainConfiguration | RuleWithNoPrecisionLossOptions;
export type NoPrivateImportsConfiguration =
	RulePlainConfiguration | RuleWithNoPrivateImportsOptions;
export type NoProcessGlobalConfiguration =
	RulePlainConfiguration | RuleWithNoProcessGlobalOptions;
export type NoQwikUseVisibleTaskConfiguration =
	RulePlainConfiguration | RuleWithNoQwikUseVisibleTaskOptions;
export type NoReactNativeRawTextConfiguration =
	RulePlainConfiguration | RuleWithNoReactNativeRawTextOptions;
export type NoReactPropAssignmentsConfiguration =
	RulePlainConfiguration | RuleWithNoReactPropAssignmentsOptions;
export type NoRenderReturnValueConfiguration =
	RulePlainConfiguration | RuleWithNoRenderReturnValueOptions;
export type NoRestrictedElementsConfiguration =
	RulePlainConfiguration | RuleWithNoRestrictedElementsOptions;
export type NoSelfAssignConfiguration =
	RulePlainConfiguration | RuleWithNoSelfAssignOptions;
export type NoSetterReturnConfiguration =
	RulePlainConfiguration | RuleWithNoSetterReturnOptions;
export type NoSolidDestructuredPropsConfiguration =
	RulePlainConfiguration | RuleWithNoSolidDestructuredPropsOptions;
export type NoStringCaseMismatchConfiguration =
	RulePlainConfiguration | RuleWithNoStringCaseMismatchOptions;
export type NoSwitchDeclarationsConfiguration =
	RulePlainConfiguration | RuleWithNoSwitchDeclarationsOptions;
export type NoUndeclaredDependenciesConfiguration =
	RulePlainConfiguration | RuleWithNoUndeclaredDependenciesOptions;
export type NoUndeclaredVariablesConfiguration =
	RulePlainConfiguration | RuleWithNoUndeclaredVariablesOptions;
export type NoUnknownFunctionConfiguration =
	RulePlainConfiguration | RuleWithNoUnknownFunctionOptions;
export type NoUnknownMediaFeatureNameConfiguration =
	RulePlainConfiguration | RuleWithNoUnknownMediaFeatureNameOptions;
export type NoUnknownPropertyConfiguration =
	RulePlainConfiguration | RuleWithNoUnknownPropertyOptions;
export type NoUnknownPseudoClassConfiguration =
	RulePlainConfiguration | RuleWithNoUnknownPseudoClassOptions;
export type NoUnknownPseudoElementConfiguration =
	RulePlainConfiguration | RuleWithNoUnknownPseudoElementOptions;
export type NoUnknownTypeSelectorConfiguration =
	RulePlainConfiguration | RuleWithNoUnknownTypeSelectorOptions;
export type NoUnknownUnitConfiguration =
	RulePlainConfiguration | RuleWithNoUnknownUnitOptions;
export type NoUnmatchableAnbSelectorConfiguration =
	RulePlainConfiguration | RuleWithNoUnmatchableAnbSelectorOptions;
export type NoUnreachableConfiguration =
	RulePlainConfiguration | RuleWithNoUnreachableOptions;
export type NoUnreachableSuperConfiguration =
	RulePlainConfiguration | RuleWithNoUnreachableSuperOptions;
export type NoUnresolvedImportsConfiguration =
	RulePlainConfiguration | RuleWithNoUnresolvedImportsOptions;
export type NoUnsafeFinallyConfiguration =
	RulePlainConfiguration | RuleWithNoUnsafeFinallyOptions;
export type NoUnsafeOptionalChainingConfiguration =
	RulePlainConfiguration | RuleWithNoUnsafeOptionalChainingOptions;
export type NoUnusedFunctionParametersConfiguration =
	RulePlainConfiguration | RuleWithNoUnusedFunctionParametersOptions;
export type NoUnusedImportsConfiguration =
	RulePlainConfiguration | RuleWithNoUnusedImportsOptions;
export type NoUnusedInstantiationConfiguration =
	RulePlainConfiguration | RuleWithNoUnusedInstantiationOptions;
export type NoUnusedLabelsConfiguration =
	RulePlainConfiguration | RuleWithNoUnusedLabelsOptions;
export type NoUnusedPrivateClassMembersConfiguration =
	RulePlainConfiguration | RuleWithNoUnusedPrivateClassMembersOptions;
export type NoUnusedVariablesConfiguration =
	RulePlainConfiguration | RuleWithNoUnusedVariablesOptions;
export type NoVoidElementsWithChildrenConfiguration =
	RulePlainConfiguration | RuleWithNoVoidElementsWithChildrenOptions;
export type NoVoidTypeReturnConfiguration =
	RulePlainConfiguration | RuleWithNoVoidTypeReturnOptions;
export type NoVueDataObjectDeclarationConfiguration =
	RulePlainConfiguration | RuleWithNoVueDataObjectDeclarationOptions;
export type NoVueDuplicateKeysConfiguration =
	RulePlainConfiguration | RuleWithNoVueDuplicateKeysOptions;
export type NoVueImportCompilerMacrosConfiguration =
	RulePlainConfiguration | RuleWithNoVueImportCompilerMacrosOptions;
export type NoVueRefAsOperandConfiguration =
	RulePlainConfiguration | RuleWithNoVueRefAsOperandOptions;
export type NoVueReservedKeysConfiguration =
	RulePlainConfiguration | RuleWithNoVueReservedKeysOptions;
export type NoVueReservedPropsConfiguration =
	RulePlainConfiguration | RuleWithNoVueReservedPropsOptions;
export type NoVueSetupPropsReactivityLossConfiguration =
	RulePlainConfiguration | RuleWithNoVueSetupPropsReactivityLossOptions;
export type NoVueVIfWithVForConfiguration =
	RulePlainConfiguration | RuleWithNoVueVIfWithVForOptions;
export type NoVueVOnNumberValuesConfiguration =
	RulePlainConfiguration | RuleWithNoVueVOnNumberValuesOptions;
export type UseExhaustiveDependenciesConfiguration =
	RulePlainConfiguration | RuleWithUseExhaustiveDependenciesOptions;
export type UseGraphqlNamedOperationsConfiguration =
	RulePlainConfiguration | RuleWithUseGraphqlNamedOperationsOptions;
export type UseHookAtTopLevelConfiguration =
	RulePlainConfiguration | RuleWithUseHookAtTopLevelOptions;
export type UseImageSizeConfiguration =
	RulePlainConfiguration | RuleWithUseImageSizeOptions;
export type UseImportExtensionsConfiguration =
	RulePlainConfiguration | RuleWithUseImportExtensionsOptions;
export type UseInlineScriptIdConfiguration =
	RulePlainConfiguration | RuleWithUseInlineScriptIdOptions;
export type UseIsNanConfiguration =
	RulePlainConfiguration | RuleWithUseIsNanOptions;
export type UseJsonImportAttributesConfiguration =
	RulePlainConfiguration | RuleWithUseJsonImportAttributesOptions;
export type UseJsxKeyInIterableConfiguration =
	RulePlainConfiguration | RuleWithUseJsxKeyInIterableOptions;
export type UseLoneAnonymousOperationConfiguration =
	RulePlainConfiguration | RuleWithUseLoneAnonymousOperationOptions;
export type UseParseIntRadixConfiguration =
	RulePlainConfiguration | RuleWithUseParseIntRadixOptions;
export type UsePlaywrightValidDescribeCallbackConfiguration =
	RulePlainConfiguration | RuleWithUsePlaywrightValidDescribeCallbackOptions;
export type UseQwikClasslistConfiguration =
	RulePlainConfiguration | RuleWithUseQwikClasslistOptions;
export type UseQwikLoaderLocationConfiguration =
	RulePlainConfiguration | RuleWithUseQwikLoaderLocationOptions;
export type UseQwikMethodUsageConfiguration =
	RulePlainConfiguration | RuleWithUseQwikMethodUsageOptions;
export type UseQwikValidLexicalScopeConfiguration =
	RulePlainConfiguration | RuleWithUseQwikValidLexicalScopeOptions;
export type UseReactAsyncServerFunctionConfiguration =
	RulePlainConfiguration | RuleWithUseReactAsyncServerFunctionOptions;
export type UseReactNativePlatformComponentsConfiguration =
	RulePlainConfiguration | RuleWithUseReactNativePlatformComponentsOptions;
export type UseSingleJsDocAsteriskConfiguration =
	RulePlainConfiguration | RuleWithUseSingleJsDocAsteriskOptions;
export type UseUniqueElementIdsConfiguration =
	RulePlainConfiguration | RuleWithUseUniqueElementIdsOptions;
export type UseValidForDirectionConfiguration =
	RulePlainConfiguration | RuleWithUseValidForDirectionOptions;
export type UseValidTypeofConfiguration =
	RulePlainConfiguration | RuleWithUseValidTypeofOptions;
export type UseVueVForKeyConfiguration =
	RulePlainConfiguration | RuleWithUseVueVForKeyOptions;
export type UseVueValidTemplateRootConfiguration =
	RulePlainConfiguration | RuleWithUseVueValidTemplateRootOptions;
export type UseVueValidVBindConfiguration =
	RulePlainConfiguration | RuleWithUseVueValidVBindOptions;
export type UseVueValidVCloakConfiguration =
	RulePlainConfiguration | RuleWithUseVueValidVCloakOptions;
export type UseVueValidVElseConfiguration =
	RulePlainConfiguration | RuleWithUseVueValidVElseOptions;
export type UseVueValidVElseIfConfiguration =
	RulePlainConfiguration | RuleWithUseVueValidVElseIfOptions;
export type UseVueValidVForConfiguration =
	RulePlainConfiguration | RuleWithUseVueValidVForOptions;
export type UseVueValidVHtmlConfiguration =
	RulePlainConfiguration | RuleWithUseVueValidVHtmlOptions;
export type UseVueValidVIfConfiguration =
	RulePlainConfiguration | RuleWithUseVueValidVIfOptions;
export type UseVueValidVOnConfiguration =
	RulePlainConfiguration | RuleWithUseVueValidVOnOptions;
export type UseVueValidVOnceConfiguration =
	RulePlainConfiguration | RuleWithUseVueValidVOnceOptions;
export type UseVueValidVPreConfiguration =
	RulePlainConfiguration | RuleWithUseVueValidVPreOptions;
export type UseVueValidVTextConfiguration =
	RulePlainConfiguration | RuleWithUseVueValidVTextOptions;
export type UseYieldConfiguration =
	RulePlainConfiguration | RuleWithUseYieldOptions;
export type NoAccidentalBitwiseOperatorsConfiguration =
	RulePlainConfiguration | RuleWithNoAccidentalBitwiseOperatorsOptions;
export type NoAmdConfiguration = RulePlainConfiguration | RuleWithNoAmdOptions;
export type NoArgumentsCallerOrCalleeConfiguration =
	RulePlainConfiguration | RuleWithNoArgumentsCallerOrCalleeOptions;
export type NoArrayDeleteConfiguration =
	RulePlainConfiguration | RuleWithNoArrayDeleteOptions;
export type NoArrayMethodsOnArgumentsConfiguration =
	RulePlainConfiguration | RuleWithNoArrayMethodsOnArgumentsOptions;
export type NoArrayReduceConfiguration =
	RulePlainConfiguration | RuleWithNoArrayReduceOptions;
export type NoArrayReverseConfiguration =
	RulePlainConfiguration | RuleWithNoArrayReverseOptions;
export type NoArraySortForMinMaxConfiguration =
	RulePlainConfiguration | RuleWithNoArraySortForMinMaxOptions;
export type NoAstroComponentDefaultExportConfiguration =
	RulePlainConfiguration | RuleWithNoAstroComponentDefaultExportOptions;
export type NoAstroConflictingSetDirectivesConfiguration =
	RulePlainConfiguration | RuleWithNoAstroConflictingSetDirectivesOptions;
export type NoAstroSetHtmlDirectiveConfiguration =
	RulePlainConfiguration | RuleWithNoAstroSetHtmlDirectiveOptions;
export type NoAsyncPromiseFinallyConfiguration =
	RulePlainConfiguration | RuleWithNoAsyncPromiseFinallyOptions;
export type NoAwaitInPromiseMethodsConfiguration =
	RulePlainConfiguration | RuleWithNoAwaitInPromiseMethodsOptions;
export type NoBaseToStringConfiguration =
	RulePlainConfiguration | RuleWithNoBaseToStringOptions;
export type NoBooleanSortComparatorConfiguration =
	RulePlainConfiguration | RuleWithNoBooleanSortComparatorOptions;
export type NoBreakInNestedLoopConfiguration =
	RulePlainConfiguration | RuleWithNoBreakInNestedLoopOptions;
export type NoBufferConstructorConfiguration =
	RulePlainConfiguration | RuleWithNoBufferConstructorOptions;
export type NoBunModulesConfiguration =
	RulePlainConfiguration | RuleWithNoBunModulesOptions;
export type NoCanvasToImageConfiguration =
	RulePlainConfiguration | RuleWithNoCanvasToImageOptions;
export type NoChainedComparisonConfiguration =
	RulePlainConfiguration | RuleWithNoChainedComparisonOptions;
export type NoCollectionBracketAccessConfiguration =
	RulePlainConfiguration | RuleWithNoCollectionBracketAccessOptions;
export type NoConfusingArraySpliceConfiguration =
	RulePlainConfiguration | RuleWithNoConfusingArraySpliceOptions;
export type NoConsoleSpacesConfiguration =
	RulePlainConfiguration | RuleWithNoConsoleSpacesOptions;
export type NoConstantComparisonsConfiguration =
	RulePlainConfiguration | RuleWithNoConstantComparisonsOptions;
export type NoConvexCollectInQueryConfiguration =
	RulePlainConfiguration | RuleWithNoConvexCollectInQueryOptions;
export type NoConvexDuplicateIndexesConfiguration =
	RulePlainConfiguration | RuleWithNoConvexDuplicateIndexesOptions;
export type NoConvexOldRegisteredFunctionSyntaxConfiguration =
	RulePlainConfiguration | RuleWithNoConvexOldRegisteredFunctionSyntaxOptions;
export type NoConvexProcessEnvConfiguration =
	RulePlainConfiguration | RuleWithNoConvexProcessEnvOptions;
export type NoConvexQueryFilterConfiguration =
	RulePlainConfiguration | RuleWithNoConvexQueryFilterOptions;
export type NoConvexTimeOrRandomInQueriesConfiguration =
	RulePlainConfiguration | RuleWithNoConvexTimeOrRandomInQueriesOptions;
export type NoConvexTopOfHourCronsConfiguration =
	RulePlainConfiguration | RuleWithNoConvexTopOfHourCronsOptions;
export type NoConvexWrongRuntimeImportsConfiguration =
	RulePlainConfiguration | RuleWithNoConvexWrongRuntimeImportsOptions;
export type NoDanglingUnderscoreConfiguration =
	RulePlainConfiguration | RuleWithNoDanglingUnderscoreOptions;
export type NoDeclarationsBeforeEarlyExitConfiguration =
	RulePlainConfiguration | RuleWithNoDeclarationsBeforeEarlyExitOptions;
export type NoDisabledAttributeConfiguration =
	RulePlainConfiguration | RuleWithNoDisabledAttributeOptions;
export type NoDoubleComparisonConfiguration =
	RulePlainConfiguration | RuleWithNoDoubleComparisonOptions;
export type NoDrizzleDbObjectInsideTransactionConfiguration =
	RulePlainConfiguration | RuleWithNoDrizzleDbObjectInsideTransactionOptions;
export type NoDuplicateExportsConfiguration =
	RulePlainConfiguration | RuleWithNoDuplicateExportsOptions;
export type NoDuplicateIfBranchesConfiguration =
	RulePlainConfiguration | RuleWithNoDuplicateIfBranchesOptions;
export type NoDuplicateLogicalOperandsConfiguration =
	RulePlainConfiguration | RuleWithNoDuplicateLogicalOperandsOptions;
export type NoDuplicateMapKeysConfiguration =
	RulePlainConfiguration | RuleWithNoDuplicateMapKeysOptions;
export type NoDuplicateTypeConstituentsConfiguration =
	RulePlainConfiguration | RuleWithNoDuplicateTypeConstituentsOptions;
export type NoDynamicDeleteConfiguration =
	RulePlainConfiguration | RuleWithNoDynamicDeleteOptions;
export type NoDynamicRequireConfiguration =
	RulePlainConfiguration | RuleWithNoDynamicRequireOptions;
export type NoEagerArrayMethodsInLoopsConfiguration =
	RulePlainConfiguration | RuleWithNoEagerArrayMethodsInLoopsOptions;
export type NoErasingOperationConfiguration =
	RulePlainConfiguration | RuleWithNoErasingOperationOptions;
export type NoExcessiveNestedBlocksConfiguration =
	RulePlainConfiguration | RuleWithNoExcessiveNestedBlocksOptions;
export type NoExcessiveNestedCallsConfiguration =
	RulePlainConfiguration | RuleWithNoExcessiveNestedCallsOptions;
export type NoExcessiveSelectorComplexityConfiguration =
	RulePlainConfiguration | RuleWithNoExcessiveSelectorComplexityOptions;
export type NoExcessiveStatementsPerFunctionConfiguration =
	RulePlainConfiguration | RuleWithNoExcessiveStatementsPerFunctionOptions;
export type NoExpectToHaveBeenCalledOnceConfiguration =
	RulePlainConfiguration | RuleWithNoExpectToHaveBeenCalledOnceOptions;
export type NoExtendNativeConfiguration =
	RulePlainConfiguration | RuleWithNoExtendNativeOptions;
export type NoFloatingPromisesConfiguration =
	RulePlainConfiguration | RuleWithNoFloatingPromisesOptions;
export type NoGithubActionsWorkflowWildcardPermissionsConfiguration =
	| RulePlainConfiguration
	| RuleWithNoGithubActionsWorkflowWildcardPermissionsOptions;
export type NoImmediateMutationConfiguration =
	RulePlainConfiguration | RuleWithNoImmediateMutationOptions;
export type NoImpliedEvalConfiguration =
	RulePlainConfiguration | RuleWithNoImpliedEvalOptions;
export type NoInstanceofBuiltinsConfiguration =
	RulePlainConfiguration | RuleWithNoInstanceofBuiltinsOptions;
export type NoInvalidFetchOptionsConfiguration =
	RulePlainConfiguration | RuleWithNoInvalidFetchOptionsOptions;
export type NoInvalidFileInputAcceptConfiguration =
	RulePlainConfiguration | RuleWithNoInvalidFileInputAcceptOptions;
export type NoInvalidPropertyInitValueConfiguration =
	RulePlainConfiguration | RuleWithNoInvalidPropertyInitValueOptions;
export type NoInvalidRemoveEventListenerConfiguration =
	RulePlainConfiguration | RuleWithNoInvalidRemoveEventListenerOptions;
export type NoInvalidThisConfiguration =
	RulePlainConfiguration | RuleWithNoInvalidThisOptions;
export type NoJasmineGlobalsConfiguration =
	RulePlainConfiguration | RuleWithNoJasmineGlobalsOptions;
export type NoJsRestrictedPropertiesConfiguration =
	RulePlainConfiguration | RuleWithNoJsRestrictedPropertiesOptions;
export type NoJsonUnsafeValuesConfiguration =
	RulePlainConfiguration | RuleWithNoJsonUnsafeValuesOptions;
export type NoLateCurrentTargetAccessConfiguration =
	RulePlainConfiguration | RuleWithNoLateCurrentTargetAccessOptions;
export type NoLateEventControlConfiguration =
	RulePlainConfiguration | RuleWithNoLateEventControlOptions;
export type NoMagicArrayFlatDepthConfiguration =
	RulePlainConfiguration | RuleWithNoMagicArrayFlatDepthOptions;
export type NoMapSpreadConfiguration =
	RulePlainConfiguration | RuleWithNoMapSpreadOptions;
export type NoMeaninglessVoidOperatorConfiguration =
	RulePlainConfiguration | RuleWithNoMeaninglessVoidOperatorOptions;
export type NoMisleadingLineBreaksConfiguration =
	RulePlainConfiguration | RuleWithNoMisleadingLineBreaksOptions;
export type NoMisleadingReturnTypeConfiguration =
	RulePlainConfiguration | RuleWithNoMisleadingReturnTypeOptions;
export type NoMismatchedAccessorTypesConfiguration =
	RulePlainConfiguration | RuleWithNoMismatchedAccessorTypesOptions;
export type NoMismatchedArraySpreadFallbackConfiguration =
	RulePlainConfiguration | RuleWithNoMismatchedArraySpreadFallbackOptions;
export type NoMismatchedMapKeyConfiguration =
	RulePlainConfiguration | RuleWithNoMismatchedMapKeyOptions;
export type NoMisplacedListElementsConfiguration =
	RulePlainConfiguration | RuleWithNoMisplacedListElementsOptions;
export type NoMissingScssInterpolationConfiguration =
	RulePlainConfiguration | RuleWithNoMissingScssInterpolationOptions;
export type NoMissingThrowConfiguration =
	RulePlainConfiguration | RuleWithNoMissingThrowOptions;
export type NoMisusedPromisesConfiguration =
	RulePlainConfiguration | RuleWithNoMisusedPromisesOptions;
export type NoMisusedSpreadConfiguration =
	RulePlainConfiguration | RuleWithNoMisusedSpreadOptions;
export type NoMixedReturnsConfiguration =
	RulePlainConfiguration | RuleWithNoMixedReturnsOptions;
export type NoMutableExportsConfiguration =
	RulePlainConfiguration | RuleWithNoMutableExportsOptions;
export type NoNegatedArrayPredicateConfiguration =
	RulePlainConfiguration | RuleWithNoNegatedArrayPredicateOptions;
export type NoNegatedComparisonConfiguration =
	RulePlainConfiguration | RuleWithNoNegatedComparisonOptions;
export type NoNegationInEqualityCheckConfiguration =
	RulePlainConfiguration | RuleWithNoNegationInEqualityCheckOptions;
export type NoNestedSwitchConfiguration =
	RulePlainConfiguration | RuleWithNoNestedSwitchOptions;
export type NoNestedTemplateLiteralsConfiguration =
	RulePlainConfiguration | RuleWithNoNestedTemplateLiteralsOptions;
export type NoNewArrayConfiguration =
	RulePlainConfiguration | RuleWithNoNewArrayOptions;
export type NoNewRequireConfiguration =
	RulePlainConfiguration | RuleWithNoNewRequireOptions;
export type NoNonScalableViewportConfiguration =
	RulePlainConfiguration | RuleWithNoNonScalableViewportOptions;
export type NoNullConfiguration =
	RulePlainConfiguration | RuleWithNoNullOptions;
export type NoNumberArgumentOutOfRangeConfiguration =
	RulePlainConfiguration | RuleWithNoNumberArgumentOutOfRangeOptions;
export type NoObjectConstructorConfiguration =
	RulePlainConfiguration | RuleWithNoObjectConstructorOptions;
export type NoObjectLiteralComparisonConfiguration =
	RulePlainConfiguration | RuleWithNoObjectLiteralComparisonOptions;
export type NoObsoleteAttributesConfiguration =
	RulePlainConfiguration | RuleWithNoObsoleteAttributesOptions;
export type NoObsoleteTagsConfiguration =
	RulePlainConfiguration | RuleWithNoObsoleteTagsOptions;
export type NoOctalConfiguration =
	RulePlainConfiguration | RuleWithNoOctalOptions;
export type NoOuterScopeInIsolatedFunctionsConfiguration =
	RulePlainConfiguration | RuleWithNoOuterScopeInIsolatedFunctionsOptions;
export type NoPathConcatConfiguration =
	RulePlainConfiguration | RuleWithNoPathConcatOptions;
export type NoPlaywrightNthMethodsConfiguration =
	RulePlainConfiguration | RuleWithNoPlaywrightNthMethodsOptions;
export type NoPlaywrightUnsafeReferencesConfiguration =
	RulePlainConfiguration | RuleWithNoPlaywrightUnsafeReferencesOptions;
export type NoProcessExitConfiguration =
	RulePlainConfiguration | RuleWithNoProcessExitOptions;
export type NoPromiseExecutorReturnConfiguration =
	RulePlainConfiguration | RuleWithNoPromiseExecutorReturnOptions;
export type NoPseudoElementInFunctionalPseudoClassConfiguration =
	| RulePlainConfiguration
	| RuleWithNoPseudoElementInFunctionalPseudoClassOptions;
export type NoReactDirectStateMutationConfiguration =
	RulePlainConfiguration | RuleWithNoReactDirectStateMutationOptions;
export type NoReactObjectTypeAsDefaultPropConfiguration =
	RulePlainConfiguration | RuleWithNoReactObjectTypeAsDefaultPropOptions;
export type NoRedundantTypeConstituentsConfiguration =
	RulePlainConfiguration | RuleWithNoRedundantTypeConstituentsOptions;
export type NoRestrictedDependenciesConfiguration =
	RulePlainConfiguration | RuleWithNoRestrictedDependenciesOptions;
export type NoReturnArrayPushConfiguration =
	RulePlainConfiguration | RuleWithNoReturnArrayPushOptions;
export type NoReturnInFinallyConfiguration =
	RulePlainConfiguration | RuleWithNoReturnInFinallyOptions;
export type NoReturnInTestConfiguration =
	RulePlainConfiguration | RuleWithNoReturnInTestOptions;
export type NoScssDeprecatedColorFunctionsConfiguration =
	RulePlainConfiguration | RuleWithNoScssDeprecatedColorFunctionsOptions;
export type NoScssNullComparisonConfiguration =
	RulePlainConfiguration | RuleWithNoScssNullComparisonOptions;
export type NoSelfImportConfiguration =
	RulePlainConfiguration | RuleWithNoSelfImportOptions;
export type NoSelfNestedLayerConfiguration =
	RulePlainConfiguration | RuleWithNoSelfNestedLayerOptions;
export type NoSharedBranchCodeConfiguration =
	RulePlainConfiguration | RuleWithNoSharedBranchCodeOptions;
export type NoShortTimeValuesConfiguration =
	RulePlainConfiguration | RuleWithNoShortTimeValuesOptions;
export type NoSinglePromiseInPromiseMethodsConfiguration =
	RulePlainConfiguration | RuleWithNoSinglePromiseInPromiseMethodsOptions;
export type NoSolidEarlyReturnConfiguration =
	RulePlainConfiguration | RuleWithNoSolidEarlyReturnOptions;
export type NoSubtractionComparisonConfiguration =
	RulePlainConfiguration | RuleWithNoSubtractionComparisonOptions;
export type NoSvelteAddEventListenerConfiguration =
	RulePlainConfiguration | RuleWithNoSvelteAddEventListenerOptions;
export type NoSvelteAsyncStoreConfiguration =
	RulePlainConfiguration | RuleWithNoSvelteAsyncStoreOptions;
export type NoSvelteAtDebugTagsConfiguration =
	RulePlainConfiguration | RuleWithNoSvelteAtDebugTagsOptions;
export type NoSvelteAtHtmlTagsConfiguration =
	RulePlainConfiguration | RuleWithNoSvelteAtHtmlTagsOptions;
export type NoSvelteBindValueOnCheckableInputsConfiguration =
	RulePlainConfiguration | RuleWithNoSvelteBindValueOnCheckableInputsOptions;
export type NoSvelteClassDirectiveConfiguration =
	RulePlainConfiguration | RuleWithNoSvelteClassDirectiveOptions;
export type NoSvelteExportLetConfiguration =
	RulePlainConfiguration | RuleWithNoSvelteExportLetOptions;
export type NoSvelteIgnoredUnsubscribeConfiguration =
	RulePlainConfiguration | RuleWithNoSvelteIgnoredUnsubscribeOptions;
export type NoSvelteInspectConfiguration =
	RulePlainConfiguration | RuleWithNoSvelteInspectOptions;
export type NoSvelteInternalConfiguration =
	RulePlainConfiguration | RuleWithNoSvelteInternalOptions;
export type NoSvelteLegacyConstConfiguration =
	RulePlainConfiguration | RuleWithNoSvelteLegacyConstOptions;
export type NoSvelteObjectInTextMustachesConfiguration =
	RulePlainConfiguration | RuleWithNoSvelteObjectInTextMustachesOptions;
export type NoSvelteUnnecessaryStateWrapConfiguration =
	RulePlainConfiguration | RuleWithNoSvelteUnnecessaryStateWrapOptions;
export type NoSvelteUselessDerivedByConfiguration =
	RulePlainConfiguration | RuleWithNoSvelteUselessDerivedByOptions;
export type NoSyncMethodsConfiguration =
	RulePlainConfiguration | RuleWithNoSyncMethodsOptions;
export type NoTailwindArbitraryValueConfiguration =
	RulePlainConfiguration | RuleWithNoTailwindArbitraryValueOptions;
export type NoTailwindConflictingClassesConfiguration =
	RulePlainConfiguration | RuleWithNoTailwindConflictingClassesOptions;
export type NoTailwindLegacyImportantConfiguration =
	RulePlainConfiguration | RuleWithNoTailwindLegacyImportantOptions;
export type NoTailwindLegacyUtilitiesConfiguration =
	RulePlainConfiguration | RuleWithNoTailwindLegacyUtilitiesOptions;
export type NoTailwindRawColorsConfiguration =
	RulePlainConfiguration | RuleWithNoTailwindRawColorsOptions;
export type NoTailwindRestrictedClassesConfiguration =
	RulePlainConfiguration | RuleWithNoTailwindRestrictedClassesOptions;
export type NoTailwindRestyledComponentsConfiguration =
	RulePlainConfiguration | RuleWithNoTailwindRestyledComponentsOptions;
export type NoTanstackQueryRestDestructuringConfiguration =
	RulePlainConfiguration | RuleWithNoTanstackQueryRestDestructuringOptions;
export type NoTanstackQueryUnstableDepsConfiguration =
	RulePlainConfiguration | RuleWithNoTanstackQueryUnstableDepsOptions;
export type NoTanstackQueryVoidQueryFnConfiguration =
	RulePlainConfiguration | RuleWithNoTanstackQueryVoidQueryFnOptions;
export type NoTestGlobalsConfiguration =
	RulePlainConfiguration | RuleWithNoTestGlobalsOptions;
export type NoTestHooksConfiguration =
	RulePlainConfiguration | RuleWithNoTestHooksOptions;
export type NoThisOutsideOfClassConfiguration =
	RulePlainConfiguration | RuleWithNoThisOutsideOfClassOptions;
export type NoTripleSlashReferenceConfiguration =
	RulePlainConfiguration | RuleWithNoTripleSlashReferenceOptions;
export type NoUndeclaredClassesConfiguration =
	RulePlainConfiguration | RuleWithNoUndeclaredClassesOptions;
export type NoUndeclaredCustomPropertiesConfiguration =
	RulePlainConfiguration | RuleWithNoUndeclaredCustomPropertiesOptions;
export type NoUninvokedArrayCallbackConfiguration =
	RulePlainConfiguration | RuleWithNoUninvokedArrayCallbackOptions;
export type NoUnknownAtRuleDescriptorConfiguration =
	RulePlainConfiguration | RuleWithNoUnknownAtRuleDescriptorOptions;
export type NoUnknownMediaFeatureValueConfiguration =
	RulePlainConfiguration | RuleWithNoUnknownMediaFeatureValueOptions;
export type NoUnmodifiedLoopConditionConfiguration =
	RulePlainConfiguration | RuleWithNoUnmodifiedLoopConditionOptions;
export type NoUnnecessaryStringTrimConfiguration =
	RulePlainConfiguration | RuleWithNoUnnecessaryStringTrimOptions;
export type NoUnreadableForOfExpressionConfiguration =
	RulePlainConfiguration | RuleWithNoUnreadableForOfExpressionOptions;
export type NoUnreadableIifeConfiguration =
	RulePlainConfiguration | RuleWithNoUnreadableIifeOptions;
export type NoUnresolvedDefaultImportConfiguration =
	RulePlainConfiguration | RuleWithNoUnresolvedDefaultImportOptions;
export type NoUnsafeIframeSandboxConfiguration =
	RulePlainConfiguration | RuleWithNoUnsafeIframeSandboxOptions;
export type NoUnsafeMemberAccessConfiguration =
	RulePlainConfiguration | RuleWithNoUnsafeMemberAccessOptions;
export type NoUnsafePlusOperandsConfiguration =
	RulePlainConfiguration | RuleWithNoUnsafePlusOperandsOptions;
export type NoUnsafeReturnConfiguration =
	RulePlainConfiguration | RuleWithNoUnsafeReturnOptions;
export type NoUnsafeSqliteInterpolationConfiguration =
	RulePlainConfiguration | RuleWithNoUnsafeSqliteInterpolationOptions;
export type NoUnsafeTypeAssertionConfiguration =
	RulePlainConfiguration | RuleWithNoUnsafeTypeAssertionOptions;
export type NoUnsafeUnaryMinusConfiguration =
	RulePlainConfiguration | RuleWithNoUnsafeUnaryMinusOptions;
export type NoUnusedClassesConfiguration =
	RulePlainConfiguration | RuleWithNoUnusedClassesOptions;
export type NoUselessAssignmentConfiguration =
	RulePlainConfiguration | RuleWithNoUselessAssignmentOptions;
export type NoUselessAwaitConfiguration =
	RulePlainConfiguration | RuleWithNoUselessAwaitOptions;
export type NoUselessBindConfiguration =
	RulePlainConfiguration | RuleWithNoUselessBindOptions;
export type NoUselessCallConfiguration =
	RulePlainConfiguration | RuleWithNoUselessCallOptions;
export type NoUselessDateGetTimeConfiguration =
	RulePlainConfiguration | RuleWithNoUselessDateGetTimeOptions;
export type NoUselessDefaultAssignmentConfiguration =
	RulePlainConfiguration | RuleWithNoUselessDefaultAssignmentOptions;
export type NoUselessFallbackInSpreadConfiguration =
	RulePlainConfiguration | RuleWithNoUselessFallbackInSpreadOptions;
export type NoUselessLengthCheckConfiguration =
	RulePlainConfiguration | RuleWithNoUselessLengthCheckOptions;
export type NoUselessNestedTernaryConfiguration =
	RulePlainConfiguration | RuleWithNoUselessNestedTernaryOptions;
export type NoUselessParameterPropertyAssignmentConfiguration =
	RulePlainConfiguration | RuleWithNoUselessParameterPropertyAssignmentOptions;
export type NoUselessQualifierConfiguration =
	RulePlainConfiguration | RuleWithNoUselessQualifierOptions;
export type NoUselessReExportAllConfiguration =
	RulePlainConfiguration | RuleWithNoUselessReExportAllOptions;
export type NoUselessRecursionConfiguration =
	RulePlainConfiguration | RuleWithNoUselessRecursionOptions;
export type NoUselessSetConstructionConfiguration =
	RulePlainConfiguration | RuleWithNoUselessSetConstructionOptions;
export type NoUselessSpliceConfiguration =
	RulePlainConfiguration | RuleWithNoUselessSpliceOptions;
export type NoUselessSpreadConfiguration =
	RulePlainConfiguration | RuleWithNoUselessSpreadOptions;
export type NoUselessTypeAssertionConfiguration =
	RulePlainConfiguration | RuleWithNoUselessTypeAssertionOptions;
export type NoUselessTypeConversionConfiguration =
	RulePlainConfiguration | RuleWithNoUselessTypeConversionOptions;
export type NoVueAsyncComputedConfiguration =
	RulePlainConfiguration | RuleWithNoVueAsyncComputedOptions;
export type NoVueBooleanDefaultConfiguration =
	RulePlainConfiguration | RuleWithNoVueBooleanDefaultOptions;
export type NoVueChildContentConfiguration =
	RulePlainConfiguration | RuleWithNoVueChildContentOptions;
export type NoVueComputedPropertiesInDataConfiguration =
	RulePlainConfiguration | RuleWithNoVueComputedPropertiesInDataOptions;
export type NoVueComputedPropertyCallConfiguration =
	RulePlainConfiguration | RuleWithNoVueComputedPropertyCallOptions;
export type NoVueContentOutsideBlockConfiguration =
	RulePlainConfiguration | RuleWithNoVueContentOutsideBlockOptions;
export type NoVueDefineModelDefaultConfiguration =
	RulePlainConfiguration | RuleWithNoVueDefineModelDefaultOptions;
export type NoVueDeprecatedConfigKeyCodesConfiguration =
	RulePlainConfiguration | RuleWithNoVueDeprecatedConfigKeyCodesOptions;
export type NoVueDeprecatedDeleteSetConfiguration =
	RulePlainConfiguration | RuleWithNoVueDeprecatedDeleteSetOptions;
export type NoVueDeprecatedDestroyedLifecycleConfiguration =
	RulePlainConfiguration | RuleWithNoVueDeprecatedDestroyedLifecycleOptions;
export type NoVueDeprecatedEventsApiConfiguration =
	RulePlainConfiguration | RuleWithNoVueDeprecatedEventsApiOptions;
export type NoVueDeprecatedFilterConfiguration =
	RulePlainConfiguration | RuleWithNoVueDeprecatedFilterOptions;
export type NoVueDeprecatedFunctionalTemplateConfiguration =
	RulePlainConfiguration | RuleWithNoVueDeprecatedFunctionalTemplateOptions;
export type NoVueDeprecatedHtmlElementIsConfiguration =
	RulePlainConfiguration | RuleWithNoVueDeprecatedHtmlElementIsOptions;
export type NoVueDeprecatedInlineTemplateConfiguration =
	RulePlainConfiguration | RuleWithNoVueDeprecatedInlineTemplateOptions;
export type NoVueDeprecatedListenersConfiguration =
	RulePlainConfiguration | RuleWithNoVueDeprecatedListenersOptions;
export type NoVueDeprecatedModelDefinitionConfiguration =
	RulePlainConfiguration | RuleWithNoVueDeprecatedModelDefinitionOptions;
export type NoVueDeprecatedPropsDefaultThisConfiguration =
	RulePlainConfiguration | RuleWithNoVueDeprecatedPropsDefaultThisOptions;
export type NoVueDeprecatedRouterLinkTagPropConfiguration =
	RulePlainConfiguration | RuleWithNoVueDeprecatedRouterLinkTagPropOptions;
export type NoVueDeprecatedScopeAttributeConfiguration =
	RulePlainConfiguration | RuleWithNoVueDeprecatedScopeAttributeOptions;
export type NoVueDeprecatedScopedSlotsConfiguration =
	RulePlainConfiguration | RuleWithNoVueDeprecatedScopedSlotsOptions;
export type NoVueDeprecatedSlotAttributeConfiguration =
	RulePlainConfiguration | RuleWithNoVueDeprecatedSlotAttributeOptions;
export type NoVueDeprecatedSlotScopeConfiguration =
	RulePlainConfiguration | RuleWithNoVueDeprecatedSlotScopeOptions;
export type NoVueDeprecatedVBindSyncConfiguration =
	RulePlainConfiguration | RuleWithNoVueDeprecatedVBindSyncOptions;
export type NoVueDeprecatedVIsConfiguration =
	RulePlainConfiguration | RuleWithNoVueDeprecatedVIsOptions;
export type NoVueDeprecatedVOnNativeModifierConfiguration =
	RulePlainConfiguration | RuleWithNoVueDeprecatedVOnNativeModifierOptions;
export type NoVueDuplicateVElseIfConfiguration =
	RulePlainConfiguration | RuleWithNoVueDuplicateVElseIfOptions;
export type NoVueExcessivePropsConfiguration =
	RulePlainConfiguration | RuleWithNoVueExcessivePropsOptions;
export type NoVueExportInScriptSetupConfiguration =
	RulePlainConfiguration | RuleWithNoVueExportInScriptSetupOptions;
export type NoVueExposeAfterAwaitConfiguration =
	RulePlainConfiguration | RuleWithNoVueExposeAfterAwaitOptions;
export type NoVueLifecycleAfterAwaitConfiguration =
	RulePlainConfiguration | RuleWithNoVueLifecycleAfterAwaitOptions;
export type NoVueLoneTemplateConfiguration =
	RulePlainConfiguration | RuleWithNoVueLoneTemplateOptions;
export type NoVueMixinConfiguration =
	RulePlainConfiguration | RuleWithNoVueMixinOptions;
export type NoVueMultipleObjectsInClassConfiguration =
	RulePlainConfiguration | RuleWithNoVueMultipleObjectsInClassOptions;
export type NoVueMultipleSlotArgsConfiguration =
	RulePlainConfiguration | RuleWithNoVueMultipleSlotArgsOptions;
export type NoVueMutatingPropsConfiguration =
	RulePlainConfiguration | RuleWithNoVueMutatingPropsOptions;
export type NoVueNegationElseConfiguration =
	RulePlainConfiguration | RuleWithNoVueNegationElseOptions;
export type NoVueRefObjectReactivityLossConfiguration =
	RulePlainConfiguration | RuleWithNoVueRefObjectReactivityLossOptions;
export type NoVueRequiredPropWithDefaultConfiguration =
	RulePlainConfiguration | RuleWithNoVueRequiredPropWithDefaultOptions;
export type NoVueRestrictedCallAfterAwaitConfiguration =
	RulePlainConfiguration | RuleWithNoVueRestrictedCallAfterAwaitOptions;
export type NoVueRestrictedComponentOptionsConfiguration =
	RulePlainConfiguration | RuleWithNoVueRestrictedComponentOptionsOptions;
export type NoVueRestrictedVOnConfiguration =
	RulePlainConfiguration | RuleWithNoVueRestrictedVOnOptions;
export type NoVueRootVIfConfiguration =
	RulePlainConfiguration | RuleWithNoVueRootVIfOptions;
export type NoVueShadowNativeEventsConfiguration =
	RulePlainConfiguration | RuleWithNoVueShadowNativeEventsOptions;
export type NoVueSideEffectsInComputedConfiguration =
	RulePlainConfiguration | RuleWithNoVueSideEffectsInComputedOptions;
export type NoVueTemplateKeyConfiguration =
	RulePlainConfiguration | RuleWithNoVueTemplateKeyOptions;
export type NoVueTemplateShadowConfiguration =
	RulePlainConfiguration | RuleWithNoVueTemplateShadowOptions;
export type NoVueTextareaMustacheConfiguration =
	RulePlainConfiguration | RuleWithNoVueTextareaMustacheOptions;
export type NoVueThisInBeforeRouteEnterConfiguration =
	RulePlainConfiguration | RuleWithNoVueThisInBeforeRouteEnterOptions;
export type NoVueThisInTemplateConfiguration =
	RulePlainConfiguration | RuleWithNoVueThisInTemplateOptions;
export type NoVueUndeclaredDirectivesConfiguration =
	RulePlainConfiguration | RuleWithNoVueUndeclaredDirectivesOptions;
export type NoVueUndeclaredEmitsConfiguration =
	RulePlainConfiguration | RuleWithNoVueUndeclaredEmitsOptions;
export type NoVueUndeclaredPropertiesConfiguration =
	RulePlainConfiguration | RuleWithNoVueUndeclaredPropertiesOptions;
export type NoVueUndeclaredSlotsConfiguration =
	RulePlainConfiguration | RuleWithNoVueUndeclaredSlotsOptions;
export type NoVueUnusedEmitDeclarationsConfiguration =
	RulePlainConfiguration | RuleWithNoVueUnusedEmitDeclarationsOptions;
export type NoVueUnusedRefsConfiguration =
	RulePlainConfiguration | RuleWithNoVueUnusedRefsOptions;
export type NoVueUselessTemplateAttributesConfiguration =
	RulePlainConfiguration | RuleWithNoVueUselessTemplateAttributesOptions;
export type NoVueUselessVBindConfiguration =
	RulePlainConfiguration | RuleWithNoVueUselessVBindOptions;
export type NoVueVForTemplateKeyOnChildConfiguration =
	RulePlainConfiguration | RuleWithNoVueVForTemplateKeyOnChildOptions;
export type NoVueVHtmlConfiguration =
	RulePlainConfiguration | RuleWithNoVueVHtmlOptions;
export type NoVueVTextConfiguration =
	RulePlainConfiguration | RuleWithNoVueVTextOptions;
export type NoVueVTextVHtmlOnComponentConfiguration =
	RulePlainConfiguration | RuleWithNoVueVTextVHtmlOnComponentOptions;
export type NoVueWatchAfterAwaitConfiguration =
	RulePlainConfiguration | RuleWithNoVueWatchAfterAwaitOptions;
export type NoXorAsExponentiationConfiguration =
	RulePlainConfiguration | RuleWithNoXorAsExponentiationOptions;
export type NoYamlBooleanKeysConfiguration =
	RulePlainConfiguration | RuleWithNoYamlBooleanKeysOptions;
export type NoYamlEmptyMapKeysConfiguration =
	RulePlainConfiguration | RuleWithNoYamlEmptyMapKeysOptions;
export type NoYamlEmptyMapValuesConfiguration =
	RulePlainConfiguration | RuleWithNoYamlEmptyMapValuesOptions;
export type NoYamlEmptySequenceEntriesConfiguration =
	RulePlainConfiguration | RuleWithNoYamlEmptySequenceEntriesOptions;
export type NoZeroFractionsConfiguration =
	RulePlainConfiguration | RuleWithNoZeroFractionsOptions;
export type NoZeroLengthUnitConfiguration =
	RulePlainConfiguration | RuleWithNoZeroLengthUnitOptions;
export type UseAccessorPairsConfiguration =
	RulePlainConfiguration | RuleWithUseAccessorPairsOptions;
export type UseAstroClientOnlyDirectiveValueConfiguration =
	RulePlainConfiguration | RuleWithUseAstroClientOnlyDirectiveValueOptions;
export type UseAsyncPromiseFunctionConfiguration =
	RulePlainConfiguration | RuleWithUseAsyncPromiseFunctionOptions;
export type UseAtomicUpdatesConfiguration =
	RulePlainConfiguration | RuleWithUseAtomicUpdatesOptions;
export type UseAwaitInsteadOfThenConfiguration =
	RulePlainConfiguration | RuleWithUseAwaitInsteadOfThenOptions;
export type UseAwaitThenableConfiguration =
	RulePlainConfiguration | RuleWithUseAwaitThenableOptions;
export type UseBetterDomTraversingConfiguration =
	RulePlainConfiguration | RuleWithUseBetterDomTraversingOptions;
export type UseBigintLiteralsConfiguration =
	RulePlainConfiguration | RuleWithUseBigintLiteralsOptions;
export type UseBiomeKindSetsConfiguration =
	RulePlainConfiguration | RuleWithUseBiomeKindSetsOptions;
export type UseBiomeTopLevelTypesConfiguration =
	RulePlainConfiguration | RuleWithUseBiomeTopLevelTypesOptions;
export type UseBlockStatementOverIifeConfiguration =
	RulePlainConfiguration | RuleWithUseBlockStatementOverIifeOptions;
export type UseCalledWithConfiguration =
	RulePlainConfiguration | RuleWithUseCalledWithOptions;
export type UseCapitalizedConstructorsConfiguration =
	RulePlainConfiguration | RuleWithUseCapitalizedConstructorsOptions;
export type UseCatchErrorNameConfiguration =
	RulePlainConfiguration | RuleWithUseCatchErrorNameOptions;
export type UseConsistentBlockLangConfiguration =
	RulePlainConfiguration | RuleWithUseConsistentBlockLangOptions;
export type UseConsistentBooleanNameConfiguration =
	RulePlainConfiguration | RuleWithUseConsistentBooleanNameOptions;
export type UseConsistentBooleanPropsConfiguration =
	RulePlainConfiguration | RuleWithUseConsistentBooleanPropsOptions;
export type UseConsistentDefaultExportStyleConfiguration =
	RulePlainConfiguration | RuleWithUseConsistentDefaultExportStyleOptions;
export type UseConsistentExistenceIndexCheckConfiguration =
	RulePlainConfiguration | RuleWithUseConsistentExistenceIndexCheckOptions;
export type UseConsistentFontWeightNotationConfiguration =
	RulePlainConfiguration | RuleWithUseConsistentFontWeightNotationOptions;
export type UseConsistentFunctionStyleConfiguration =
	RulePlainConfiguration | RuleWithUseConsistentFunctionStyleOptions;
export type UseConsistentGenericConstructorsConfiguration =
	RulePlainConfiguration | RuleWithUseConsistentGenericConstructorsOptions;
export type UseConsistentHeadingLevelConfiguration =
	RulePlainConfiguration | RuleWithUseConsistentHeadingLevelOptions;
export type UseConsistentIndexedObjectStyleConfiguration =
	RulePlainConfiguration | RuleWithUseConsistentIndexedObjectStyleOptions;
export type UseConsistentJsonFileReadConfiguration =
	RulePlainConfiguration | RuleWithUseConsistentJsonFileReadOptions;
export type UseConsistentLightnessNotationConfiguration =
	RulePlainConfiguration | RuleWithUseConsistentLightnessNotationOptions;
export type UseConsistentObjectKeysConfiguration =
	RulePlainConfiguration | RuleWithUseConsistentObjectKeysOptions;
export type UseConsistentTupleLabelsConfiguration =
	RulePlainConfiguration | RuleWithUseConsistentTupleLabelsOptions;
export type UseConsistentUnicodeBomConfiguration =
	RulePlainConfiguration | RuleWithUseConsistentUnicodeBomOptions;
export type UseControlLabelConfiguration =
	RulePlainConfiguration | RuleWithUseControlLabelOptions;
export type UseConvexAccessControlConfiguration =
	RulePlainConfiguration | RuleWithUseConvexAccessControlOptions;
export type UseConvexArgsValidatorConfiguration =
	RulePlainConfiguration | RuleWithUseConvexArgsValidatorOptions;
export type UseConvexExplicitTableIdsConfiguration =
	RulePlainConfiguration | RuleWithUseConvexExplicitTableIdsOptions;
export type UseCustomErrorDefinitionConfiguration =
	RulePlainConfiguration | RuleWithUseCustomErrorDefinitionOptions;
export type UseDescribeFunctionTitleConfiguration =
	RulePlainConfiguration | RuleWithUseDescribeFunctionTitleOptions;
export type UseDisposablesConfiguration =
	RulePlainConfiguration | RuleWithUseDisposablesOptions;
export type UseEarlyContinueConfiguration =
	RulePlainConfiguration | RuleWithUseEarlyContinueOptions;
export type UseElseIfConfiguration =
	RulePlainConfiguration | RuleWithUseElseIfOptions;
export type UseExhaustiveSwitchCasesConfiguration =
	RulePlainConfiguration | RuleWithUseExhaustiveSwitchCasesOptions;
export type UseExpectEqualityMatcherConfiguration =
	RulePlainConfiguration | RuleWithUseExpectEqualityMatcherOptions;
export type UseExpectToContainConfiguration =
	RulePlainConfiguration | RuleWithUseExpectToContainOptions;
export type UseExpectToHaveBeenCalledConfiguration =
	RulePlainConfiguration | RuleWithUseExpectToHaveBeenCalledOptions;
export type UseExpectToHaveBeenCalledTimesConfiguration =
	RulePlainConfiguration | RuleWithUseExpectToHaveBeenCalledTimesOptions;
export type UseExpectToHaveLengthConfiguration =
	RulePlainConfiguration | RuleWithUseExpectToHaveLengthOptions;
export type UseExpectToStrictEqualConfiguration =
	RulePlainConfiguration | RuleWithUseExpectToStrictEqualOptions;
export type UseExplicitReturnTypeConfiguration =
	RulePlainConfiguration | RuleWithUseExplicitReturnTypeOptions;
export type UseExplicitTypeConfiguration =
	RulePlainConfiguration | RuleWithUseExplicitTypeOptions;
export type UseFencedCodeLanguageConfiguration =
	RulePlainConfiguration | RuleWithUseFencedCodeLanguageOptions;
export type UseFlatMathMinMaxConfiguration =
	RulePlainConfiguration | RuleWithUseFlatMathMinMaxOptions;
export type UseFormMethodConfiguration =
	RulePlainConfiguration | RuleWithUseFormMethodOptions;
export type UseGithubActionsWorkflowJobNameConfiguration =
	RulePlainConfiguration | RuleWithUseGithubActionsWorkflowJobNameOptions;
export type UseGithubActionsWorkflowNameConfiguration =
	RulePlainConfiguration | RuleWithUseGithubActionsWorkflowNameOptions;
export type UseGithubActionsWorkflowStepNameConfiguration =
	RulePlainConfiguration | RuleWithUseGithubActionsWorkflowStepNameOptions;
export type UseGlobalRegexInMatchAllConfiguration =
	RulePlainConfiguration | RuleWithUseGlobalRegexInMatchAllOptions;
export type UseGlobalRegexInReplaceAllConfiguration =
	RulePlainConfiguration | RuleWithUseGlobalRegexInReplaceAllOptions;
export type UseIncludesConfiguration =
	RulePlainConfiguration | RuleWithUseIncludesOptions;
export type UseIteratorZipConfiguration =
	RulePlainConfiguration | RuleWithUseIteratorZipOptions;
export type UseLayeredStylesConfiguration =
	RulePlainConfiguration | RuleWithUseLayeredStylesOptions;
export type UseLogicalPropertiesConfiguration =
	RulePlainConfiguration | RuleWithUseLogicalPropertiesOptions;
export type UseLowercaseTestTitleConfiguration =
	RulePlainConfiguration | RuleWithUseLowercaseTestTitleOptions;
export type UseMatchingFunctionNameConfiguration =
	RulePlainConfiguration | RuleWithUseMatchingFunctionNameOptions;
export type UseMathAbsConfiguration =
	RulePlainConfiguration | RuleWithUseMathAbsOptions;
export type UseMathTruncConfiguration =
	RulePlainConfiguration | RuleWithUseMathTruncOptions;
export type UseModernMathApisConfiguration =
	RulePlainConfiguration | RuleWithUseModernMathApisOptions;
export type UseNamedFunctionConfiguration =
	RulePlainConfiguration | RuleWithUseNamedFunctionOptions;
export type UseNamedLayerConfiguration =
	RulePlainConfiguration | RuleWithUseNamedLayerOptions;
export type UseNegativeIndexConfiguration =
	RulePlainConfiguration | RuleWithUseNegativeIndexOptions;
export type UseNextScriptForGoogleAnalyticsConfiguration =
	RulePlainConfiguration | RuleWithUseNextScriptForGoogleAnalyticsOptions;
export type UseNullishCoalescingConfiguration =
	RulePlainConfiguration | RuleWithUseNullishCoalescingOptions;
export type UseObjectFromEntriesConfiguration =
	RulePlainConfiguration | RuleWithUseObjectFromEntriesOptions;
export type UsePackageJsonCpuConfiguration =
	RulePlainConfiguration | RuleWithUsePackageJsonCpuOptions;
export type UsePackageJsonEnginesConfiguration =
	RulePlainConfiguration | RuleWithUsePackageJsonEnginesOptions;
export type UsePackageJsonValidCpuConfiguration =
	RulePlainConfiguration | RuleWithUsePackageJsonValidCpuOptions;
export type UsePackageJsonValidEnginesConfiguration =
	RulePlainConfiguration | RuleWithUsePackageJsonValidEnginesOptions;
export type UsePackageJsonValidLicenseConfiguration =
	RulePlainConfiguration | RuleWithUsePackageJsonValidLicenseOptions;
export type UsePackageJsonValidOsConfiguration =
	RulePlainConfiguration | RuleWithUsePackageJsonValidOsOptions;
export type UsePlaywrightWebFirstAssertionsConfiguration =
	RulePlainConfiguration | RuleWithUsePlaywrightWebFirstAssertionsOptions;
export type UsePromiseParamNamesConfiguration =
	RulePlainConfiguration | RuleWithUsePromiseParamNamesOptions;
export type UsePromiseRejectErrorsConfiguration =
	RulePlainConfiguration | RuleWithUsePromiseRejectErrorsOptions;
export type UseReactCompilerConfiguration =
	RulePlainConfiguration | RuleWithUseReactCompilerOptions;
export type UseReactFunctionComponentDefinitionConfiguration =
	RulePlainConfiguration | RuleWithUseReactFunctionComponentDefinitionOptions;
export type UseReactNamingConventionConfiguration =
	RulePlainConfiguration | RuleWithUseReactNamingConventionOptions;
export type UseReactNativeValidPlatformColorsConfiguration =
	RulePlainConfiguration | RuleWithUseReactNativeValidPlatformColorsOptions;
export type UseRegexIgnoreCaseConfiguration =
	RulePlainConfiguration | RuleWithUseRegexIgnoreCaseOptions;
export type UseRegexpExecConfiguration =
	RulePlainConfiguration | RuleWithUseRegexpExecOptions;
export type UseSetHasConfiguration =
	RulePlainConfiguration | RuleWithUseSetHasOptions;
export type UseSetMethodsConfiguration =
	RulePlainConfiguration | RuleWithUseSetMethodsOptions;
export type UseSetSizeConfiguration =
	RulePlainConfiguration | RuleWithUseSetSizeOptions;
export type UseSimplifiedBooleanReturnConfiguration =
	RulePlainConfiguration | RuleWithUseSimplifiedBooleanReturnOptions;
export type UseSingleTopLevelHeadingConfiguration =
	RulePlainConfiguration | RuleWithUseSingleTopLevelHeadingOptions;
export type UseSpyOnConfiguration =
	RulePlainConfiguration | RuleWithUseSpyOnOptions;
export type UseStrictBooleanExpressionsConfiguration =
	RulePlainConfiguration | RuleWithUseStrictBooleanExpressionsOptions;
export type UseStringStartsEndsWithConfiguration =
	RulePlainConfiguration | RuleWithUseStringStartsEndsWithOptions;
export type UseSvelteEventDispatcherTypesConfiguration =
	RulePlainConfiguration | RuleWithUseSvelteEventDispatcherTypesOptions;
export type UseSvelteKitResolveConfiguration =
	RulePlainConfiguration | RuleWithUseSvelteKitResolveOptions;
export type UseSvelteKitRuneImportsConfiguration =
	RulePlainConfiguration | RuleWithUseSvelteKitRuneImportsOptions;
export type UseSvelteReactiveClassesConfiguration =
	RulePlainConfiguration | RuleWithUseSvelteReactiveClassesOptions;
export type UseSvelteRequireEachKeyConfiguration =
	RulePlainConfiguration | RuleWithUseSvelteRequireEachKeyOptions;
export type UseSvelteShorthandDirectiveConfiguration =
	RulePlainConfiguration | RuleWithUseSvelteShorthandDirectiveOptions;
export type UseSvelteStoreInitialValueConfiguration =
	RulePlainConfiguration | RuleWithUseSvelteStoreInitialValueOptions;
export type UseSvgViewBoxConfiguration =
	RulePlainConfiguration | RuleWithUseSvgViewBoxOptions;
export type UseTailwindShorthandClassesConfiguration =
	RulePlainConfiguration | RuleWithUseTailwindShorthandClassesOptions;
export type UseTailwindSortedClassesConfiguration =
	RulePlainConfiguration | RuleWithUseTailwindSortedClassesOptions;
export type UseTailwindStaticClassStringsConfiguration =
	RulePlainConfiguration | RuleWithUseTailwindStaticClassStringsOptions;
export type UseTailwindVariablesShorthandConfiguration =
	RulePlainConfiguration | RuleWithUseTailwindVariablesShorthandOptions;
export type UseTanstackQueryExhaustiveDependenciesConfiguration =
	| RulePlainConfiguration
	| RuleWithUseTanstackQueryExhaustiveDependenciesOptions;
export type UseTanstackQueryInfiniteQueryPropertyOrderConfiguration =
	| RulePlainConfiguration
	| RuleWithUseTanstackQueryInfiniteQueryPropertyOrderOptions;
export type UseTanstackQueryMutationPropertyOrderConfiguration =
	RulePlainConfiguration | RuleWithUseTanstackQueryMutationPropertyOrderOptions;
export type UseTanstackQueryQueryOptionsConfiguration =
	RulePlainConfiguration | RuleWithUseTanstackQueryQueryOptionsOptions;
export type UseTanstackQueryStableQueryClientConfiguration =
	RulePlainConfiguration | RuleWithUseTanstackQueryStableQueryClientOptions;
export type UseTopLevelDescribeConfiguration =
	RulePlainConfiguration | RuleWithUseTopLevelDescribeOptions;
export type UseTopLevelHeadingConfiguration =
	RulePlainConfiguration | RuleWithUseTopLevelHeadingOptions;
export type UseTopLevelRequireConfiguration =
	RulePlainConfiguration | RuleWithUseTopLevelRequireOptions;
export type UseUnaryMinusConfiguration =
	RulePlainConfiguration | RuleWithUseUnaryMinusOptions;
export type UseValidCharacterComparisonConfiguration =
	RulePlainConfiguration | RuleWithUseValidCharacterComparisonOptions;
export type UseValidNamespaceImportsConfiguration =
	RulePlainConfiguration | RuleWithUseValidNamespaceImportsOptions;
export type UseValidTestTitleConfiguration =
	RulePlainConfiguration | RuleWithUseValidTestTitleOptions;
export type UseVueBaseImportConfiguration =
	RulePlainConfiguration | RuleWithUseVueBaseImportOptions;
export type UseVueBlockOrderConfiguration =
	RulePlainConfiguration | RuleWithUseVueBlockOrderOptions;
export type UseVueBooleanPropTypeFirstConfiguration =
	RulePlainConfiguration | RuleWithUseVueBooleanPropTypeFirstOptions;
export type UseVueComponentIsConfiguration =
	RulePlainConfiguration | RuleWithUseVueComponentIsOptions;
export type UseVueComputedPropertyReturnConfiguration =
	RulePlainConfiguration | RuleWithUseVueComputedPropertyReturnOptions;
export type UseVueConsistentBooleanPropStyleConfiguration =
	RulePlainConfiguration | RuleWithUseVueConsistentBooleanPropStyleOptions;
export type UseVueConsistentDefineEmitsDeclarationConfiguration =
	| RulePlainConfiguration
	| RuleWithUseVueConsistentDefineEmitsDeclarationOptions;
export type UseVueConsistentEventHyphenationConfiguration =
	RulePlainConfiguration | RuleWithUseVueConsistentEventHyphenationOptions;
export type UseVueConsistentPropNameCasingConfiguration =
	RulePlainConfiguration | RuleWithUseVueConsistentPropNameCasingOptions;
export type UseVueConsistentVForDelimiterConfiguration =
	RulePlainConfiguration | RuleWithUseVueConsistentVForDelimiterOptions;
export type UseVueConsistentVOnHandlerStyleConfiguration =
	RulePlainConfiguration | RuleWithUseVueConsistentVOnHandlerStyleOptions;
export type UseVueConsistentVSlotStyleConfiguration =
	RulePlainConfiguration | RuleWithUseVueConsistentVSlotStyleOptions;
export type UseVueDefaultExportConfiguration =
	RulePlainConfiguration | RuleWithUseVueDefaultExportOptions;
export type UseVueDefaultPropConfiguration =
	RulePlainConfiguration | RuleWithUseVueDefaultPropOptions;
export type UseVueDefineOptionsConfiguration =
	RulePlainConfiguration | RuleWithUseVueDefineOptionsOptions;
export type UseVueDefinePropsDestructuringConfiguration =
	RulePlainConfiguration | RuleWithUseVueDefinePropsDestructuringOptions;
export type UseVueEmitValidatorConfiguration =
	RulePlainConfiguration | RuleWithUseVueEmitValidatorOptions;
export type UseVueEmitsValidatorReturnConfiguration =
	RulePlainConfiguration | RuleWithUseVueEmitsValidatorReturnOptions;
export type UseVueExposeConfiguration =
	RulePlainConfiguration | RuleWithUseVueExposeOptions;
export type UseVueMacroVariableNameConfiguration =
	RulePlainConfiguration | RuleWithUseVueMacroVariableNameOptions;
export type UseVueMatchingComponentFileNameConfiguration =
	RulePlainConfiguration | RuleWithUseVueMatchingComponentFileNameOptions;
export type UseVueOneComponentPerFileConfiguration =
	RulePlainConfiguration | RuleWithUseVueOneComponentPerFileOptions;
export type UseVuePropTypeConstructorConfiguration =
	RulePlainConfiguration | RuleWithUseVuePropTypeConstructorOptions;
export type UseVueRegisteredComponentNameCasingConfiguration =
	RulePlainConfiguration | RuleWithUseVueRegisteredComponentNameCasingOptions;
export type UseVueRenderReturnConfiguration =
	RulePlainConfiguration | RuleWithUseVueRenderReturnOptions;
export type UseVueSeparateStaticClassConfiguration =
	RulePlainConfiguration | RuleWithUseVueSeparateStaticClassOptions;
export type UseVueSingleEventPayloadConfiguration =
	RulePlainConfiguration | RuleWithUseVueSingleEventPayloadOptions;
export type UseVueSlotNameCasingConfiguration =
	RulePlainConfiguration | RuleWithUseVueSlotNameCasingOptions;
export type UseVueSlotsAsFunctionsConfiguration =
	RulePlainConfiguration | RuleWithUseVueSlotsAsFunctionsOptions;
export type UseVueTemplateRefConfiguration =
	RulePlainConfiguration | RuleWithUseVueTemplateRefOptions;
export type UseVueToggleInsideTransitionConfiguration =
	RulePlainConfiguration | RuleWithUseVueToggleInsideTransitionOptions;
export type UseVueTypedObjectPropsConfiguration =
	RulePlainConfiguration | RuleWithUseVueTypedObjectPropsOptions;
export type UseVueTypedPropsConfiguration =
	RulePlainConfiguration | RuleWithUseVueTypedPropsOptions;
export type UseVueTypedRefConfiguration =
	RulePlainConfiguration | RuleWithUseVueTypedRefOptions;
export type UseVueVModelConfiguration =
	RulePlainConfiguration | RuleWithUseVueVModelOptions;
export type UseVueVOnExactConfiguration =
	RulePlainConfiguration | RuleWithUseVueVOnExactOptions;
export type UseVueValidAttributeNameConfiguration =
	RulePlainConfiguration | RuleWithUseVueValidAttributeNameOptions;
export type UseVueValidDefaultPropConfiguration =
	RulePlainConfiguration | RuleWithUseVueValidDefaultPropOptions;
export type UseVueValidDefineEmitsConfiguration =
	RulePlainConfiguration | RuleWithUseVueValidDefineEmitsOptions;
export type UseVueValidDefineOptionsConfiguration =
	RulePlainConfiguration | RuleWithUseVueValidDefineOptionsOptions;
export type UseVueValidDefinePropsConfiguration =
	RulePlainConfiguration | RuleWithUseVueValidDefinePropsOptions;
export type UseVueValidNextTickConfiguration =
	RulePlainConfiguration | RuleWithUseVueValidNextTickOptions;
export type UseVueValidVIsConfiguration =
	RulePlainConfiguration | RuleWithUseVueValidVIsOptions;
export type UseVueValidVMemoConfiguration =
	RulePlainConfiguration | RuleWithUseVueValidVMemoOptions;
export type UseVueValidVModelConfiguration =
	RulePlainConfiguration | RuleWithUseVueValidVModelOptions;
export type UseVueValidVShowConfiguration =
	RulePlainConfiguration | RuleWithUseVueValidVShowOptions;
export type UseVueValidVSlotConfiguration =
	RulePlainConfiguration | RuleWithUseVueValidVSlotOptions;
export type UseWhileLoopConditionConfiguration =
	RulePlainConfiguration | RuleWithUseWhileLoopConditionOptions;
export type NoAccumulatingSpreadConfiguration =
	RulePlainConfiguration | RuleWithNoAccumulatingSpreadOptions;
export type NoAwaitInLoopsConfiguration =
	RulePlainConfiguration | RuleWithNoAwaitInLoopsOptions;
export type NoBarrelFileConfiguration =
	RulePlainConfiguration | RuleWithNoBarrelFileOptions;
export type NoDeleteConfiguration =
	RulePlainConfiguration | RuleWithNoDeleteOptions;
export type NoDynamicNamespaceImportAccessConfiguration =
	RulePlainConfiguration | RuleWithNoDynamicNamespaceImportAccessOptions;
export type NoImgElementConfiguration =
	RulePlainConfiguration | RuleWithNoImgElementOptions;
export type NoJsxPropsBindConfiguration =
	RulePlainConfiguration | RuleWithNoJsxPropsBindOptions;
export type NoNamespaceImportConfiguration =
	RulePlainConfiguration | RuleWithNoNamespaceImportOptions;
export type NoReExportAllConfiguration =
	RulePlainConfiguration | RuleWithNoReExportAllOptions;
export type NoSyncScriptsConfiguration =
	RulePlainConfiguration | RuleWithNoSyncScriptsOptions;
export type NoUnwantedPolyfillioConfiguration =
	RulePlainConfiguration | RuleWithNoUnwantedPolyfillioOptions;
export type UseDomNodeTextContentConfiguration =
	RulePlainConfiguration | RuleWithUseDomNodeTextContentOptions;
export type UseGoogleFontPreconnectConfiguration =
	RulePlainConfiguration | RuleWithUseGoogleFontPreconnectOptions;
export type UseSolidForComponentConfiguration =
	RulePlainConfiguration | RuleWithUseSolidForComponentOptions;
export type UseTopLevelRegexConfiguration =
	RulePlainConfiguration | RuleWithUseTopLevelRegexOptions;
export type UseVueVaporConfiguration =
	RulePlainConfiguration | RuleWithUseVueVaporOptions;
export type NoBlankTargetConfiguration =
	RulePlainConfiguration | RuleWithNoBlankTargetOptions;
export type NoDangerouslySetInnerHtmlConfiguration =
	RulePlainConfiguration | RuleWithNoDangerouslySetInnerHtmlOptions;
export type NoDangerouslySetInnerHtmlWithChildrenConfiguration =
	RulePlainConfiguration | RuleWithNoDangerouslySetInnerHtmlWithChildrenOptions;
export type NoGlobalEvalConfiguration =
	RulePlainConfiguration | RuleWithNoGlobalEvalOptions;
export type NoScriptUrlConfiguration =
	RulePlainConfiguration | RuleWithNoScriptUrlOptions;
export type NoSecretsConfiguration =
	RulePlainConfiguration | RuleWithNoSecretsOptions;
export type UseIframeSandboxConfiguration =
	RulePlainConfiguration | RuleWithUseIframeSandboxOptions;
export type NoCommonJsConfiguration =
	RulePlainConfiguration | RuleWithNoCommonJsOptions;
export type NoContinueConfiguration =
	RulePlainConfiguration | RuleWithNoContinueOptions;
export type NoDefaultExportConfiguration =
	RulePlainConfiguration | RuleWithNoDefaultExportOptions;
export type NoDescendingSpecificityConfiguration =
	RulePlainConfiguration | RuleWithNoDescendingSpecificityOptions;
export type NoDoneCallbackConfiguration =
	RulePlainConfiguration | RuleWithNoDoneCallbackOptions;
export type NoEnumConfiguration =
	RulePlainConfiguration | RuleWithNoEnumOptions;
export type NoExcessiveClassesPerFileConfiguration =
	RulePlainConfiguration | RuleWithNoExcessiveClassesPerFileOptions;
export type NoExcessiveLinesPerFileConfiguration =
	RulePlainConfiguration | RuleWithNoExcessiveLinesPerFileOptions;
export type NoExportedImportsConfiguration =
	RulePlainConfiguration | RuleWithNoExportedImportsOptions;
export type NoHeadElementConfiguration =
	RulePlainConfiguration | RuleWithNoHeadElementOptions;
export type NoHexColorsConfiguration =
	RulePlainConfiguration | RuleWithNoHexColorsOptions;
export type NoImplicitBooleanConfiguration =
	RulePlainConfiguration | RuleWithNoImplicitBooleanOptions;
export type NoIncrementDecrementConfiguration =
	RulePlainConfiguration | RuleWithNoIncrementDecrementOptions;
export type NoInferrableTypesConfiguration =
	RulePlainConfiguration | RuleWithNoInferrableTypesOptions;
export type NoInlineStylesConfiguration =
	RulePlainConfiguration | RuleWithNoInlineStylesOptions;
export type NoJsxLiteralsConfiguration =
	RulePlainConfiguration | RuleWithNoJsxLiteralsOptions;
export type NoMagicNumbersConfiguration =
	RulePlainConfiguration | RuleWithNoMagicNumbersOptions;
export type NoMultiAssignConfiguration =
	RulePlainConfiguration | RuleWithNoMultiAssignOptions;
export type NoMultilineStringConfiguration =
	RulePlainConfiguration | RuleWithNoMultilineStringOptions;
export type NoNamespaceConfiguration =
	RulePlainConfiguration | RuleWithNoNamespaceOptions;
export type NoNegationElseConfiguration =
	RulePlainConfiguration | RuleWithNoNegationElseOptions;
export type NoNestedTernaryConfiguration =
	RulePlainConfiguration | RuleWithNoNestedTernaryOptions;
export type NoNonNullAssertionConfiguration =
	RulePlainConfiguration | RuleWithNoNonNullAssertionOptions;
export type NoParameterAssignConfiguration =
	RulePlainConfiguration | RuleWithNoParameterAssignOptions;
export type NoParameterPropertiesConfiguration =
	RulePlainConfiguration | RuleWithNoParameterPropertiesOptions;
export type NoPlaywrightElementHandleConfiguration =
	RulePlainConfiguration | RuleWithNoPlaywrightElementHandleOptions;
export type NoPlaywrightEvalConfiguration =
	RulePlainConfiguration | RuleWithNoPlaywrightEvalOptions;
export type NoPlaywrightWaitForSelectorConfiguration =
	RulePlainConfiguration | RuleWithNoPlaywrightWaitForSelectorOptions;
export type NoProcessEnvConfiguration =
	RulePlainConfiguration | RuleWithNoProcessEnvOptions;
export type NoReactNativeLiteralColorsConfiguration =
	RulePlainConfiguration | RuleWithNoReactNativeLiteralColorsOptions;
export type NoRestrictedGlobalsConfiguration =
	RulePlainConfiguration | RuleWithNoRestrictedGlobalsOptions;
export type NoRestrictedImportsConfiguration =
	RulePlainConfiguration | RuleWithNoRestrictedImportsOptions;
export type NoRestrictedTypesConfiguration =
	RulePlainConfiguration | RuleWithNoRestrictedTypesOptions;
export type NoRootTypeConfiguration =
	RulePlainConfiguration | RuleWithNoRootTypeOptions;
export type NoShoutyConstantsConfiguration =
	RulePlainConfiguration | RuleWithNoShoutyConstantsOptions;
export type NoSubstrConfiguration =
	RulePlainConfiguration | RuleWithNoSubstrOptions;
export type NoTernaryConfiguration =
	RulePlainConfiguration | RuleWithNoTernaryOptions;
export type NoTopLevelLiteralsConfiguration =
	RulePlainConfiguration | RuleWithNoTopLevelLiteralsOptions;
export type NoUnusedTemplateLiteralConfiguration =
	RulePlainConfiguration | RuleWithNoUnusedTemplateLiteralOptions;
export type NoUselessElseConfiguration =
	RulePlainConfiguration | RuleWithNoUselessElseOptions;
export type NoValueAtRuleConfiguration =
	RulePlainConfiguration | RuleWithNoValueAtRuleOptions;
export type NoVueOptionsApiConfiguration =
	RulePlainConfiguration | RuleWithNoVueOptionsApiOptions;
export type NoYodaExpressionConfiguration =
	RulePlainConfiguration | RuleWithNoYodaExpressionOptions;
export type UseArrayLiteralsConfiguration =
	RulePlainConfiguration | RuleWithUseArrayLiteralsOptions;
export type UseAsConstAssertionConfiguration =
	RulePlainConfiguration | RuleWithUseAsConstAssertionOptions;
export type UseAtIndexConfiguration =
	RulePlainConfiguration | RuleWithUseAtIndexOptions;
export type UseBlockStatementsConfiguration =
	RulePlainConfiguration | RuleWithUseBlockStatementsOptions;
export type UseCollapsedElseIfConfiguration =
	RulePlainConfiguration | RuleWithUseCollapsedElseIfOptions;
export type UseCollapsedIfConfiguration =
	RulePlainConfiguration | RuleWithUseCollapsedIfOptions;
export type UseComponentExportOnlyModulesConfiguration =
	RulePlainConfiguration | RuleWithUseComponentExportOnlyModulesOptions;
export type UseConsistentArrayTypeConfiguration =
	RulePlainConfiguration | RuleWithUseConsistentArrayTypeOptions;
export type UseConsistentArrowReturnConfiguration =
	RulePlainConfiguration | RuleWithUseConsistentArrowReturnOptions;
export type UseConsistentBuiltinInstantiationConfiguration =
	RulePlainConfiguration | RuleWithUseConsistentBuiltinInstantiationOptions;
export type UseConsistentCurlyBracesConfiguration =
	RulePlainConfiguration | RuleWithUseConsistentCurlyBracesOptions;
export type UseConsistentEnumValueTypeConfiguration =
	RulePlainConfiguration | RuleWithUseConsistentEnumValueTypeOptions;
export type UseConsistentGraphqlDescriptionsConfiguration =
	RulePlainConfiguration | RuleWithUseConsistentGraphqlDescriptionsOptions;
export type UseConsistentMemberAccessibilityConfiguration =
	RulePlainConfiguration | RuleWithUseConsistentMemberAccessibilityOptions;
export type UseConsistentMethodSignaturesConfiguration =
	RulePlainConfiguration | RuleWithUseConsistentMethodSignaturesOptions;
export type UseConsistentObjectDefinitionsConfiguration =
	RulePlainConfiguration | RuleWithUseConsistentObjectDefinitionsOptions;
export type UseConsistentTestItConfiguration =
	RulePlainConfiguration | RuleWithUseConsistentTestItOptions;
export type UseConsistentTypeDefinitionsConfiguration =
	RulePlainConfiguration | RuleWithUseConsistentTypeDefinitionsOptions;
export type UseConstConfiguration =
	RulePlainConfiguration | RuleWithUseConstOptions;
export type UseDefaultParameterLastConfiguration =
	RulePlainConfiguration | RuleWithUseDefaultParameterLastOptions;
export type UseDefaultSwitchClauseConfiguration =
	RulePlainConfiguration | RuleWithUseDefaultSwitchClauseOptions;
export type UseDeprecatedReasonConfiguration =
	RulePlainConfiguration | RuleWithUseDeprecatedReasonOptions;
export type UseDestructuringConfiguration =
	RulePlainConfiguration | RuleWithUseDestructuringOptions;
export type UseDomQuerySelectorConfiguration =
	RulePlainConfiguration | RuleWithUseDomQuerySelectorOptions;
export type UseEnumInitializersConfiguration =
	RulePlainConfiguration | RuleWithUseEnumInitializersOptions;
export type UseErrorCauseConfiguration =
	RulePlainConfiguration | RuleWithUseErrorCauseOptions;
export type UseExplicitLengthCheckConfiguration =
	RulePlainConfiguration | RuleWithUseExplicitLengthCheckOptions;
export type UseExponentiationOperatorConfiguration =
	RulePlainConfiguration | RuleWithUseExponentiationOperatorOptions;
export type UseExportTypeConfiguration =
	RulePlainConfiguration | RuleWithUseExportTypeOptions;
export type UseExportsLastConfiguration =
	RulePlainConfiguration | RuleWithUseExportsLastOptions;
export type UseFilenamingConventionConfiguration =
	RulePlainConfiguration | RuleWithUseFilenamingConventionOptions;
export type UseForOfConfiguration =
	RulePlainConfiguration | RuleWithUseForOfOptions;
export type UseFragmentSyntaxConfiguration =
	RulePlainConfiguration | RuleWithUseFragmentSyntaxOptions;
export type UseGlobalThisConfiguration =
	RulePlainConfiguration | RuleWithUseGlobalThisOptions;
export type UseGraphqlNamingConventionConfiguration =
	RulePlainConfiguration | RuleWithUseGraphqlNamingConventionOptions;
export type UseGroupedAccessorPairsConfiguration =
	RulePlainConfiguration | RuleWithUseGroupedAccessorPairsOptions;
export type UseImportTypeConfiguration =
	RulePlainConfiguration | RuleWithUseImportTypeOptions;
export type UseImportsFirstConfiguration =
	RulePlainConfiguration | RuleWithUseImportsFirstOptions;
export type UseInputNameConfiguration =
	RulePlainConfiguration | RuleWithUseInputNameOptions;
export type UseLiteralEnumMembersConfiguration =
	RulePlainConfiguration | RuleWithUseLiteralEnumMembersOptions;
export type UseLoneExecutableDefinitionConfiguration =
	RulePlainConfiguration | RuleWithUseLoneExecutableDefinitionOptions;
export type UseNamedCaptureGroupConfiguration =
	RulePlainConfiguration | RuleWithUseNamedCaptureGroupOptions;
export type UseNamingConventionConfiguration =
	RulePlainConfiguration | RuleWithUseNamingConventionOptions;
export type UseNodeAssertStrictConfiguration =
	RulePlainConfiguration | RuleWithUseNodeAssertStrictOptions;
export type UseNodejsImportProtocolConfiguration =
	RulePlainConfiguration | RuleWithUseNodejsImportProtocolOptions;
export type UseNumberNamespaceConfiguration =
	RulePlainConfiguration | RuleWithUseNumberNamespaceOptions;
export type UseNumericSeparatorsConfiguration =
	RulePlainConfiguration | RuleWithUseNumericSeparatorsOptions;
export type UseObjectSpreadConfiguration =
	RulePlainConfiguration | RuleWithUseObjectSpreadOptions;
export type UseReactFunctionComponentsConfiguration =
	RulePlainConfiguration | RuleWithUseReactFunctionComponentsOptions;
export type UseReadonlyClassPropertiesConfiguration =
	RulePlainConfiguration | RuleWithUseReadonlyClassPropertiesOptions;
export type UseReduceTypeParameterConfiguration =
	RulePlainConfiguration | RuleWithUseReduceTypeParameterOptions;
export type UseSelfClosingElementsConfiguration =
	RulePlainConfiguration | RuleWithUseSelfClosingElementsOptions;
export type UseShorthandAssignConfiguration =
	RulePlainConfiguration | RuleWithUseShorthandAssignOptions;
export type UseShorthandFunctionTypeConfiguration =
	RulePlainConfiguration | RuleWithUseShorthandFunctionTypeOptions;
export type UseSingleVarDeclaratorConfiguration =
	RulePlainConfiguration | RuleWithUseSingleVarDeclaratorOptions;
export type UseSpreadOverApplyConfiguration =
	RulePlainConfiguration | RuleWithUseSpreadOverApplyOptions;
export type UseSymbolDescriptionConfiguration =
	RulePlainConfiguration | RuleWithUseSymbolDescriptionOptions;
export type UseTemplateConfiguration =
	RulePlainConfiguration | RuleWithUseTemplateOptions;
export type UseTestHooksInOrderConfiguration =
	RulePlainConfiguration | RuleWithUseTestHooksInOrderOptions;
export type UseTestHooksOnTopConfiguration =
	RulePlainConfiguration | RuleWithUseTestHooksOnTopOptions;
export type UseThisInClassMethodsConfiguration =
	RulePlainConfiguration | RuleWithUseThisInClassMethodsOptions;
export type UseThrowNewErrorConfiguration =
	RulePlainConfiguration | RuleWithUseThrowNewErrorOptions;
export type UseThrowOnlyErrorConfiguration =
	RulePlainConfiguration | RuleWithUseThrowOnlyErrorOptions;
export type UseTrimStartEndConfiguration =
	RulePlainConfiguration | RuleWithUseTrimStartEndOptions;
export type UseUnicodeRegexConfiguration =
	RulePlainConfiguration | RuleWithUseUnicodeRegexOptions;
export type UseUnifiedTypeSignaturesConfiguration =
	RulePlainConfiguration | RuleWithUseUnifiedTypeSignaturesOptions;
export type UseVarsOnTopConfiguration =
	RulePlainConfiguration | RuleWithUseVarsOnTopOptions;
export type UseVueConsistentDefinePropsDeclarationConfiguration =
	| RulePlainConfiguration
	| RuleWithUseVueConsistentDefinePropsDeclarationOptions;
export type UseVueConsistentVBindStyleConfiguration =
	RulePlainConfiguration | RuleWithUseVueConsistentVBindStyleOptions;
export type UseVueConsistentVOnStyleConfiguration =
	RulePlainConfiguration | RuleWithUseVueConsistentVOnStyleOptions;
export type UseVueDefineMacrosOrderConfiguration =
	RulePlainConfiguration | RuleWithUseVueDefineMacrosOrderOptions;
export type UseVueHyphenatedAttributesConfiguration =
	RulePlainConfiguration | RuleWithUseVueHyphenatedAttributesOptions;
export type UseVueMultiWordComponentNamesConfiguration =
	RulePlainConfiguration | RuleWithUseVueMultiWordComponentNamesOptions;
export type UseVueNextTickPromiseConfiguration =
	RulePlainConfiguration | RuleWithUseVueNextTickPromiseOptions;
export type NoAlertConfiguration =
	RulePlainConfiguration | RuleWithNoAlertOptions;
export type NoApproximativeNumericConstantConfiguration =
	RulePlainConfiguration | RuleWithNoApproximativeNumericConstantOptions;
export type NoArrayIndexKeyConfiguration =
	RulePlainConfiguration | RuleWithNoArrayIndexKeyOptions;
export type NoAssignInExpressionsConfiguration =
	RulePlainConfiguration | RuleWithNoAssignInExpressionsOptions;
export type NoAsyncPromiseExecutorConfiguration =
	RulePlainConfiguration | RuleWithNoAsyncPromiseExecutorOptions;
export type NoBiomeFirstExceptionConfiguration =
	RulePlainConfiguration | RuleWithNoBiomeFirstExceptionOptions;
export type NoBitwiseOperatorsConfiguration =
	RulePlainConfiguration | RuleWithNoBitwiseOperatorsOptions;
export type NoCatchAssignConfiguration =
	RulePlainConfiguration | RuleWithNoCatchAssignOptions;
export type NoClassAssignConfiguration =
	RulePlainConfiguration | RuleWithNoClassAssignOptions;
export type NoCommentTextConfiguration =
	RulePlainConfiguration | RuleWithNoCommentTextOptions;
export type NoCompareNegZeroConfiguration =
	RulePlainConfiguration | RuleWithNoCompareNegZeroOptions;
export type NoConditionalExpectConfiguration =
	RulePlainConfiguration | RuleWithNoConditionalExpectOptions;
export type NoConfusingLabelsConfiguration =
	RulePlainConfiguration | RuleWithNoConfusingLabelsOptions;
export type NoConfusingVoidTypeConfiguration =
	RulePlainConfiguration | RuleWithNoConfusingVoidTypeOptions;
export type NoConsoleConfiguration =
	RulePlainConfiguration | RuleWithNoConsoleOptions;
export type NoConstEnumConfiguration =
	RulePlainConfiguration | RuleWithNoConstEnumOptions;
export type NoConstantBinaryExpressionsConfiguration =
	RulePlainConfiguration | RuleWithNoConstantBinaryExpressionsOptions;
export type NoControlCharactersInRegexConfiguration =
	RulePlainConfiguration | RuleWithNoControlCharactersInRegexOptions;
export type NoDebuggerConfiguration =
	RulePlainConfiguration | RuleWithNoDebuggerOptions;
export type NoDeprecatedImportsConfiguration =
	RulePlainConfiguration | RuleWithNoDeprecatedImportsOptions;
export type NoDeprecatedMediaTypeConfiguration =
	RulePlainConfiguration | RuleWithNoDeprecatedMediaTypeOptions;
export type NoDocumentCookieConfiguration =
	RulePlainConfiguration | RuleWithNoDocumentCookieOptions;
export type NoDocumentImportInPageConfiguration =
	RulePlainConfiguration | RuleWithNoDocumentImportInPageOptions;
export type NoDoubleEqualsConfiguration =
	RulePlainConfiguration | RuleWithNoDoubleEqualsOptions;
export type NoDrizzleDeleteWithoutWhereConfiguration =
	RulePlainConfiguration | RuleWithNoDrizzleDeleteWithoutWhereOptions;
export type NoDrizzleUpdateWithoutWhereConfiguration =
	RulePlainConfiguration | RuleWithNoDrizzleUpdateWithoutWhereOptions;
export type NoDuplicateAtImportRulesConfiguration =
	RulePlainConfiguration | RuleWithNoDuplicateAtImportRulesOptions;
export type NoDuplicateCaseConfiguration =
	RulePlainConfiguration | RuleWithNoDuplicateCaseOptions;
export type NoDuplicateClassMembersConfiguration =
	RulePlainConfiguration | RuleWithNoDuplicateClassMembersOptions;
export type NoDuplicateCustomPropertiesConfiguration =
	RulePlainConfiguration | RuleWithNoDuplicateCustomPropertiesOptions;
export type NoDuplicateDependenciesConfiguration =
	RulePlainConfiguration | RuleWithNoDuplicateDependenciesOptions;
export type NoDuplicateElseIfConfiguration =
	RulePlainConfiguration | RuleWithNoDuplicateElseIfOptions;
export type NoDuplicateEnumValuesConfiguration =
	RulePlainConfiguration | RuleWithNoDuplicateEnumValuesOptions;
export type NoDuplicateFieldsConfiguration =
	RulePlainConfiguration | RuleWithNoDuplicateFieldsOptions;
export type NoDuplicateFontNamesConfiguration =
	RulePlainConfiguration | RuleWithNoDuplicateFontNamesOptions;
export type NoDuplicateGraphqlOperationNameConfiguration =
	RulePlainConfiguration | RuleWithNoDuplicateGraphqlOperationNameOptions;
export type NoDuplicateJsxPropsConfiguration =
	RulePlainConfiguration | RuleWithNoDuplicateJsxPropsOptions;
export type NoDuplicateObjectKeysConfiguration =
	RulePlainConfiguration | RuleWithNoDuplicateObjectKeysOptions;
export type NoDuplicateParametersConfiguration =
	RulePlainConfiguration | RuleWithNoDuplicateParametersOptions;
export type NoDuplicatePropertiesConfiguration =
	RulePlainConfiguration | RuleWithNoDuplicatePropertiesOptions;
export type NoDuplicateSelectorsConfiguration =
	RulePlainConfiguration | RuleWithNoDuplicateSelectorsOptions;
export type NoDuplicateSelectorsKeyframeBlockConfiguration =
	RulePlainConfiguration | RuleWithNoDuplicateSelectorsKeyframeBlockOptions;
export type NoDuplicateTestHooksConfiguration =
	RulePlainConfiguration | RuleWithNoDuplicateTestHooksOptions;
export type NoDuplicatedSpreadPropsConfiguration =
	RulePlainConfiguration | RuleWithNoDuplicatedSpreadPropsOptions;
export type NoEmptyBlockConfiguration =
	RulePlainConfiguration | RuleWithNoEmptyBlockOptions;
export type NoEmptyBlockStatementsConfiguration =
	RulePlainConfiguration | RuleWithNoEmptyBlockStatementsOptions;
export type NoEmptyInterfaceConfiguration =
	RulePlainConfiguration | RuleWithNoEmptyInterfaceOptions;
export type NoEmptyObjectKeysConfiguration =
	RulePlainConfiguration | RuleWithNoEmptyObjectKeysOptions;
export type NoEmptySourceConfiguration =
	RulePlainConfiguration | RuleWithNoEmptySourceOptions;
export type NoEqualsToNullConfiguration =
	RulePlainConfiguration | RuleWithNoEqualsToNullOptions;
export type NoEvolvingTypesConfiguration =
	RulePlainConfiguration | RuleWithNoEvolvingTypesOptions;
export type NoExplicitAnyConfiguration =
	RulePlainConfiguration | RuleWithNoExplicitAnyOptions;
export type NoExportsInTestConfiguration =
	RulePlainConfiguration | RuleWithNoExportsInTestOptions;
export type NoExtraNonNullAssertionConfiguration =
	RulePlainConfiguration | RuleWithNoExtraNonNullAssertionOptions;
export type NoFallthroughSwitchClauseConfiguration =
	RulePlainConfiguration | RuleWithNoFallthroughSwitchClauseOptions;
export type NoFocusedTestsConfiguration =
	RulePlainConfiguration | RuleWithNoFocusedTestsOptions;
export type NoForInConfiguration =
	RulePlainConfiguration | RuleWithNoForInOptions;
export type NoFunctionAssignConfiguration =
	RulePlainConfiguration | RuleWithNoFunctionAssignOptions;
export type NoGlobalAssignConfiguration =
	RulePlainConfiguration | RuleWithNoGlobalAssignOptions;
export type NoGlobalIsFiniteConfiguration =
	RulePlainConfiguration | RuleWithNoGlobalIsFiniteOptions;
export type NoGlobalIsNanConfiguration =
	RulePlainConfiguration | RuleWithNoGlobalIsNanOptions;
export type NoHeadImportInDocumentConfiguration =
	RulePlainConfiguration | RuleWithNoHeadImportInDocumentOptions;
export type NoIdenticalTestTitleConfiguration =
	RulePlainConfiguration | RuleWithNoIdenticalTestTitleOptions;
export type NoImplicitAnyLetConfiguration =
	RulePlainConfiguration | RuleWithNoImplicitAnyLetOptions;
export type NoImportAssignConfiguration =
	RulePlainConfiguration | RuleWithNoImportAssignOptions;
export type NoImportCyclesConfiguration =
	RulePlainConfiguration | RuleWithNoImportCyclesOptions;
export type NoImportantInKeyframeConfiguration =
	RulePlainConfiguration | RuleWithNoImportantInKeyframeOptions;
export type NoIrregularWhitespaceConfiguration =
	RulePlainConfiguration | RuleWithNoIrregularWhitespaceOptions;
export type NoJsxLeakedDollarConfiguration =
	RulePlainConfiguration | RuleWithNoJsxLeakedDollarOptions;
export type NoLabelVarConfiguration =
	RulePlainConfiguration | RuleWithNoLabelVarOptions;
export type NoLeakedRenderConfiguration =
	RulePlainConfiguration | RuleWithNoLeakedRenderOptions;
export type NoLoopFuncConfiguration =
	RulePlainConfiguration | RuleWithNoLoopFuncOptions;
export type NoMisleadingCharacterClassConfiguration =
	RulePlainConfiguration | RuleWithNoMisleadingCharacterClassOptions;
export type NoMisleadingInstantiatorConfiguration =
	RulePlainConfiguration | RuleWithNoMisleadingInstantiatorOptions;
export type NoMisplacedAssertionConfiguration =
	RulePlainConfiguration | RuleWithNoMisplacedAssertionOptions;
export type NoMisrefactoredShorthandAssignConfiguration =
	RulePlainConfiguration | RuleWithNoMisrefactoredShorthandAssignOptions;
export type NoNestedPromisesConfiguration =
	RulePlainConfiguration | RuleWithNoNestedPromisesOptions;
export type NoNonNullAssertedOptionalChainConfiguration =
	RulePlainConfiguration | RuleWithNoNonNullAssertedOptionalChainOptions;
export type NoOctalEscapeConfiguration =
	RulePlainConfiguration | RuleWithNoOctalEscapeOptions;
export type NoParametersOnlyUsedInRecursionConfiguration =
	RulePlainConfiguration | RuleWithNoParametersOnlyUsedInRecursionOptions;
export type NoPlaywrightForceOptionConfiguration =
	RulePlainConfiguration | RuleWithNoPlaywrightForceOptionOptions;
export type NoPlaywrightNetworkidleConfiguration =
	RulePlainConfiguration | RuleWithNoPlaywrightNetworkidleOptions;
export type NoPlaywrightPagePauseConfiguration =
	RulePlainConfiguration | RuleWithNoPlaywrightPagePauseOptions;
export type NoPlaywrightWaitForNavigationConfiguration =
	RulePlainConfiguration | RuleWithNoPlaywrightWaitForNavigationOptions;
export type NoPlaywrightWaitForTimeoutConfiguration =
	RulePlainConfiguration | RuleWithNoPlaywrightWaitForTimeoutOptions;
export type NoProtoConfiguration =
	RulePlainConfiguration | RuleWithNoProtoOptions;
export type NoPrototypeBuiltinsConfiguration =
	RulePlainConfiguration | RuleWithNoPrototypeBuiltinsOptions;
export type NoQuickfixBiomeConfiguration =
	RulePlainConfiguration | RuleWithNoQuickfixBiomeOptions;
export type NoReactForwardRefConfiguration =
	RulePlainConfiguration | RuleWithNoReactForwardRefOptions;
export type NoReactNativeDeepImportsConfiguration =
	RulePlainConfiguration | RuleWithNoReactNativeDeepImportsOptions;
export type NoReactSpecificPropsConfiguration =
	RulePlainConfiguration | RuleWithNoReactSpecificPropsOptions;
export type NoReactStringRefsConfiguration =
	RulePlainConfiguration | RuleWithNoReactStringRefsOptions;
export type NoRedeclareConfiguration =
	RulePlainConfiguration | RuleWithNoRedeclareOptions;
export type NoRedundantUseStrictConfiguration =
	RulePlainConfiguration | RuleWithNoRedundantUseStrictOptions;
export type NoReturnAssignConfiguration =
	RulePlainConfiguration | RuleWithNoReturnAssignOptions;
export type NoSelfCompareConfiguration =
	RulePlainConfiguration | RuleWithNoSelfCompareOptions;
export type NoShadowConfiguration =
	RulePlainConfiguration | RuleWithNoShadowOptions;
export type NoShadowRestrictedNamesConfiguration =
	RulePlainConfiguration | RuleWithNoShadowRestrictedNamesOptions;
export type NoShorthandPropertyOverridesConfiguration =
	RulePlainConfiguration | RuleWithNoShorthandPropertyOverridesOptions;
export type NoSkippedTestsConfiguration =
	RulePlainConfiguration | RuleWithNoSkippedTestsOptions;
export type NoSparseArrayConfiguration =
	RulePlainConfiguration | RuleWithNoSparseArrayOptions;
export type NoSuspiciousSemicolonInJsxConfiguration =
	RulePlainConfiguration | RuleWithNoSuspiciousSemicolonInJsxOptions;
export type NoTemplateCurlyInStringConfiguration =
	RulePlainConfiguration | RuleWithNoTemplateCurlyInStringOptions;
export type NoThenPropertyConfiguration =
	RulePlainConfiguration | RuleWithNoThenPropertyOptions;
export type NoTsIgnoreConfiguration =
	RulePlainConfiguration | RuleWithNoTsIgnoreOptions;
export type NoUnassignedVariablesConfiguration =
	RulePlainConfiguration | RuleWithNoUnassignedVariablesOptions;
export type NoUndeclaredEnvVarsConfiguration =
	RulePlainConfiguration | RuleWithNoUndeclaredEnvVarsOptions;
export type NoUnknownAtRulesConfiguration =
	RulePlainConfiguration | RuleWithNoUnknownAtRulesOptions;
export type NoUnknownAttributeConfiguration =
	RulePlainConfiguration | RuleWithNoUnknownAttributeOptions;
export type NoUnnecessaryConditionsConfiguration =
	RulePlainConfiguration | RuleWithNoUnnecessaryConditionsOptions;
export type NoUnsafeDeclarationMergingConfiguration =
	RulePlainConfiguration | RuleWithNoUnsafeDeclarationMergingOptions;
export type NoUnsafeNegationConfiguration =
	RulePlainConfiguration | RuleWithNoUnsafeNegationOptions;
export type NoUntrustedLicensesConfiguration =
	RulePlainConfiguration | RuleWithNoUntrustedLicensesOptions;
export type NoUnusedExpressionsConfiguration =
	RulePlainConfiguration | RuleWithNoUnusedExpressionsOptions;
export type NoUselessEscapeInStringConfiguration =
	RulePlainConfiguration | RuleWithNoUselessEscapeInStringOptions;
export type NoUselessRegexBackrefsConfiguration =
	RulePlainConfiguration | RuleWithNoUselessRegexBackrefsOptions;
export type NoVarConfiguration = RulePlainConfiguration | RuleWithNoVarOptions;
export type NoVueArrowFuncInWatchConfiguration =
	RulePlainConfiguration | RuleWithNoVueArrowFuncInWatchOptions;
export type NoWithConfiguration =
	RulePlainConfiguration | RuleWithNoWithOptions;
export type UseAdjacentOverloadSignaturesConfiguration =
	RulePlainConfiguration | RuleWithUseAdjacentOverloadSignaturesOptions;
export type UseArraySortCompareConfiguration =
	RulePlainConfiguration | RuleWithUseArraySortCompareOptions;
export type UseAwaitConfiguration =
	RulePlainConfiguration | RuleWithUseAwaitOptions;
export type UseBaselineConfiguration =
	RulePlainConfiguration | RuleWithUseBaselineOptions;
export type UseBiomeIgnoreFolderConfiguration =
	RulePlainConfiguration | RuleWithUseBiomeIgnoreFolderOptions;
export type UseDefaultSwitchClauseLastConfiguration =
	RulePlainConfiguration | RuleWithUseDefaultSwitchClauseLastOptions;
export type UseDeprecatedDateConfiguration =
	RulePlainConfiguration | RuleWithUseDeprecatedDateOptions;
export type UseErrorMessageConfiguration =
	RulePlainConfiguration | RuleWithUseErrorMessageOptions;
export type UseExpectConfiguration =
	RulePlainConfiguration | RuleWithUseExpectOptions;
export type UseGetterReturnConfiguration =
	RulePlainConfiguration | RuleWithUseGetterReturnOptions;
export type UseGoogleFontDisplayConfiguration =
	RulePlainConfiguration | RuleWithUseGoogleFontDisplayOptions;
export type UseGuardForInConfiguration =
	RulePlainConfiguration | RuleWithUseGuardForInOptions;
export type UseIsArrayConfiguration =
	RulePlainConfiguration | RuleWithUseIsArrayOptions;
export type UseIterableCallbackReturnConfiguration =
	RulePlainConfiguration | RuleWithUseIterableCallbackReturnOptions;
export type UseNamespaceKeywordConfiguration =
	RulePlainConfiguration | RuleWithUseNamespaceKeywordOptions;
export type UseNumberToFixedDigitsArgumentConfiguration =
	RulePlainConfiguration | RuleWithUseNumberToFixedDigitsArgumentOptions;
export type UseRequiredScriptsConfiguration =
	RulePlainConfiguration | RuleWithUseRequiredScriptsOptions;
export type UseScopedStylesConfiguration =
	RulePlainConfiguration | RuleWithUseScopedStylesOptions;
export type UseStaticResponseMethodsConfiguration =
	RulePlainConfiguration | RuleWithUseStaticResponseMethodsOptions;
export type UseStrictModeConfiguration =
	RulePlainConfiguration | RuleWithUseStrictModeOptions;
/**
 * Options for the `noDuplicateClasses` assist action.
 *
 * Controls which JSX attributes and utility functions are checked for duplicate classes.
 */
export interface NoDuplicateClassesOptions {
	/**
	 * Additional attributes whose classes are checked for duplicates.
	 */
	attributes?: string[];
	/**
	 * Names of the functions or tagged templates whose classes are checked for
	 * duplicates.
	 */
	functions?: string[];
}
export interface OrganizeImportsOptions {
	/**
	 * Groups to change how imports and exports are sorted.
	 */
	groups?: ImportGroups;
	/**
	 * Order used for sorting identifiers within imports and exports.
	 *
	 * Default: `natural`.
	 */
	identifierOrder?: SortOrder;
	/**
	 * If `true`, bare imports such as `import "module"` are sorted with other imports.
	 */
	sortBareImports?: boolean;
}
export type UseGraphqlSortedArgumentsOptions = {};
export type UseGraphqlSortedDefinitionsOptions = {};
export type UseGraphqlSortedVariablesOptions = {};
export interface UseSortedAttributesOptions {
	/**
	 * A list of attribute names that should be sorted before all other
	 * attributes, in the order they appear in this list. The remaining
	 * attributes are sorted after the listed ones.
	 *
	 * This is useful to keep attributes such as `key` first.
	 */
	sortFirst?: string[];
	sortOrder?: SortOrder;
}
export type UseSortedEnumMembersOptions = {};
export interface UseSortedInterfaceMembersOptions {
	/**
	 * When enabled, members separated by a blank line are kept in their own
	 * section and sorted only within that section. This preserves logical
	 * groupings the author intentionally introduced with empty lines.
	 */
	partitionByNewLine?: boolean;
}
export interface UseSortedKeysOptions {
	/**
	 * When enabled, groups object keys by their value's nesting depth before sorting.
	 * Simple values (primitives, single-line arrays, single-line objects) are sorted first,
	 * followed by nested values (multi-line objects, multi-line arrays).
	 */
	groupByNesting?: boolean;
	sortOrder?: SortOrder;
}
export type UseSortedPackageJsonOptions = {};
export type UseSortedPropertiesOptions = {};
export type UseSortedSelectionSetOptions = {};
export type UseSortedTypeFieldsOptions = {};
export type RulePlainConfiguration = "off" | "on" | "info" | "warn" | "error";
export interface RuleWithNoAccessKeyOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoAccessKeyOptions;
}
export interface RuleWithNoAmbiguousAnchorTextOptions {
	level: RulePlainConfiguration;
	options?: NoAmbiguousAnchorTextOptions;
}
export interface RuleWithNoAriaHiddenOnFocusableOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoAriaHiddenOnFocusableOptions;
}
export interface RuleWithNoAriaUnsupportedElementsOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoAriaUnsupportedElementsOptions;
}
export interface RuleWithNoAutofocusOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoAutofocusOptions;
}
export interface RuleWithNoDistractingElementsOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoDistractingElementsOptions;
}
export interface RuleWithNoHeaderScopeOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoHeaderScopeOptions;
}
export interface RuleWithNoInteractiveElementToNoninteractiveRoleOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoInteractiveElementToNoninteractiveRoleOptions;
}
export interface RuleWithNoLabelWithoutControlOptions {
	level: RulePlainConfiguration;
	options?: NoLabelWithoutControlOptions;
}
export interface RuleWithNoNoninteractiveElementInteractionsOptions {
	level: RulePlainConfiguration;
	options?: NoNoninteractiveElementInteractionsOptions;
}
export interface RuleWithNoNoninteractiveElementToInteractiveRoleOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoNoninteractiveElementToInteractiveRoleOptions;
}
export interface RuleWithNoNoninteractiveTabindexOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoNoninteractiveTabindexOptions;
}
export interface RuleWithNoPositiveTabindexOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoPositiveTabindexOptions;
}
export interface RuleWithNoRedundantAltOptions {
	level: RulePlainConfiguration;
	options?: NoRedundantAltOptions;
}
export interface RuleWithNoRedundantRolesOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoRedundantRolesOptions;
}
export interface RuleWithNoStaticElementInteractionsOptions {
	level: RulePlainConfiguration;
	options?: NoStaticElementInteractionsOptions;
}
export interface RuleWithNoSvgWithoutTitleOptions {
	level: RulePlainConfiguration;
	options?: NoSvgWithoutTitleOptions;
}
export interface RuleWithUseAltTextOptions {
	level: RulePlainConfiguration;
	options?: UseAltTextOptions;
}
export interface RuleWithUseAnchorContentOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseAnchorContentOptions;
}
export interface RuleWithUseAriaActivedescendantWithTabindexOptions {
	level: RulePlainConfiguration;
	options?: UseAriaActivedescendantWithTabindexOptions;
}
export interface RuleWithUseAriaPropsForRoleOptions {
	level: RulePlainConfiguration;
	options?: UseAriaPropsForRoleOptions;
}
export interface RuleWithUseAriaPropsSupportedByRoleOptions {
	level: RulePlainConfiguration;
	options?: UseAriaPropsSupportedByRoleOptions;
}
export interface RuleWithUseButtonTypeOptions {
	level: RulePlainConfiguration;
	options?: UseButtonTypeOptions;
}
export interface RuleWithUseFocusableInteractiveOptions {
	level: RulePlainConfiguration;
	options?: UseFocusableInteractiveOptions;
}
export interface RuleWithUseGenericFontNamesOptions {
	level: RulePlainConfiguration;
	options?: UseGenericFontNamesOptions;
}
export interface RuleWithUseHeadingContentOptions {
	level: RulePlainConfiguration;
	options?: UseHeadingContentOptions;
}
export interface RuleWithUseHtmlLangOptions {
	level: RulePlainConfiguration;
	options?: UseHtmlLangOptions;
}
export interface RuleWithUseIframeTitleOptions {
	level: RulePlainConfiguration;
	options?: UseIframeTitleOptions;
}
export interface RuleWithUseKeyWithClickEventsOptions {
	level: RulePlainConfiguration;
	options?: UseKeyWithClickEventsOptions;
}
export interface RuleWithUseKeyWithMouseEventsOptions {
	level: RulePlainConfiguration;
	options?: UseKeyWithMouseEventsOptions;
}
export interface RuleWithUseMediaCaptionOptions {
	level: RulePlainConfiguration;
	options?: UseMediaCaptionOptions;
}
export interface RuleWithUseSemanticElementsOptions {
	level: RulePlainConfiguration;
	options?: UseSemanticElementsOptions;
}
export interface RuleWithUseValidAnchorOptions {
	level: RulePlainConfiguration;
	options?: UseValidAnchorOptions;
}
export interface RuleWithUseValidAriaPropsOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseValidAriaPropsOptions;
}
export interface RuleWithUseValidAriaRoleOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseValidAriaRoleOptions;
}
export interface RuleWithUseValidAriaValuesOptions {
	level: RulePlainConfiguration;
	options?: UseValidAriaValuesOptions;
}
export interface RuleWithUseValidAutocompleteOptions {
	level: RulePlainConfiguration;
	options?: UseValidAutocompleteOptions;
}
export interface RuleWithUseValidLangOptions {
	level: RulePlainConfiguration;
	options?: UseValidLangOptions;
}
export interface RuleWithNoAdjacentSpacesInRegexOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoAdjacentSpacesInRegexOptions;
}
export interface RuleWithNoArgumentsOptions {
	level: RulePlainConfiguration;
	options?: NoArgumentsOptions;
}
export interface RuleWithNoBannedTypesOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoBannedTypesOptions;
}
export interface RuleWithNoCommaOperatorOptions {
	level: RulePlainConfiguration;
	options?: NoCommaOperatorOptions;
}
export interface RuleWithNoDivRegexOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoDivRegexOptions;
}
export interface RuleWithNoEmptyTypeParametersOptions {
	level: RulePlainConfiguration;
	options?: NoEmptyTypeParametersOptions;
}
export interface RuleWithNoExcessiveCognitiveComplexityOptions {
	level: RulePlainConfiguration;
	options?: NoExcessiveCognitiveComplexityOptions;
}
export interface RuleWithNoExcessiveLinesPerFunctionOptions {
	level: RulePlainConfiguration;
	options?: NoExcessiveLinesPerFunctionOptions;
}
export interface RuleWithNoExcessiveNestedCallbacksOptions {
	level: RulePlainConfiguration;
	options?: NoExcessiveNestedCallbacksOptions;
}
export interface RuleWithNoExcessiveNestedTestSuitesOptions {
	level: RulePlainConfiguration;
	options?: NoExcessiveNestedTestSuitesOptions;
}
export interface RuleWithNoExcessiveSelectorClassesOptions {
	level: RulePlainConfiguration;
	options?: NoExcessiveSelectorClassesOptions;
}
export interface RuleWithNoExtraBooleanCastOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoExtraBooleanCastOptions;
}
export interface RuleWithNoFlatMapIdentityOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoFlatMapIdentityOptions;
}
export interface RuleWithNoForEachOptions {
	level: RulePlainConfiguration;
	options?: NoForEachOptions;
}
export interface RuleWithNoImplicitCoercionsOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoImplicitCoercionsOptions;
}
export interface RuleWithNoImportantStylesOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoImportantStylesOptions;
}
export interface RuleWithNoPlaywrightUselessAwaitOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoPlaywrightUselessAwaitOptions;
}
export interface RuleWithNoRedundantDefaultExportOptions {
	level: RulePlainConfiguration;
	options?: NoRedundantDefaultExportOptions;
}
export interface RuleWithNoStaticOnlyClassOptions {
	level: RulePlainConfiguration;
	options?: NoStaticOnlyClassOptions;
}
export interface RuleWithNoThisInStaticOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoThisInStaticOptions;
}
export interface RuleWithNoUnnecessaryTemplateExpressionOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoUnnecessaryTemplateExpressionOptions;
}
export interface RuleWithNoUselessCatchOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoUselessCatchOptions;
}
export interface RuleWithNoUselessCatchBindingOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoUselessCatchBindingOptions;
}
export interface RuleWithNoUselessConstructorOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoUselessConstructorOptions;
}
export interface RuleWithNoUselessContinueOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoUselessContinueOptions;
}
export interface RuleWithNoUselessEmptyExportOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoUselessEmptyExportOptions;
}
export interface RuleWithNoUselessEscapeInRegexOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoUselessEscapeInRegexOptions;
}
export interface RuleWithNoUselessFragmentsOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoUselessFragmentsOptions;
}
export interface RuleWithNoUselessLabelOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoUselessLabelOptions;
}
export interface RuleWithNoUselessLoneBlockStatementsOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoUselessLoneBlockStatementsOptions;
}
export interface RuleWithNoUselessRenameOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoUselessRenameOptions;
}
export interface RuleWithNoUselessReturnOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoUselessReturnOptions;
}
export interface RuleWithNoUselessStringConcatOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoUselessStringConcatOptions;
}
export interface RuleWithNoUselessStringRawOptions {
	level: RulePlainConfiguration;
	options?: NoUselessStringRawOptions;
}
export interface RuleWithNoUselessSwitchCaseOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoUselessSwitchCaseOptions;
}
export interface RuleWithNoUselessTernaryOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoUselessTernaryOptions;
}
export interface RuleWithNoUselessThisAliasOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoUselessThisAliasOptions;
}
export interface RuleWithNoUselessTypeConstraintOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoUselessTypeConstraintOptions;
}
export interface RuleWithNoUselessUndefinedOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoUselessUndefinedOptions;
}
export interface RuleWithNoUselessUndefinedInitializationOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoUselessUndefinedInitializationOptions;
}
export interface RuleWithNoVoidOptions {
	level: RulePlainConfiguration;
	options?: NoVoidOptions;
}
export interface RuleWithUseArrayFindOptions {
	level: RulePlainConfiguration;
	options?: UseArrayFindOptions;
}
export interface RuleWithUseArraySomeOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseArraySomeOptions;
}
export interface RuleWithUseArrowFunctionOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseArrowFunctionOptions;
}
export interface RuleWithUseDateNowOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseDateNowOptions;
}
export interface RuleWithUseFlatMapOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseFlatMapOptions;
}
export interface RuleWithUseIndexOfOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseIndexOfOptions;
}
export interface RuleWithUseLiteralKeysOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseLiteralKeysOptions;
}
export interface RuleWithUseMathMinMaxOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseMathMinMaxOptions;
}
export interface RuleWithUseMaxParamsOptions {
	level: RulePlainConfiguration;
	options?: UseMaxParamsOptions;
}
export interface RuleWithUseNumericLiteralsOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseNumericLiteralsOptions;
}
export interface RuleWithUseOptionalChainOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseOptionalChainOptions;
}
export interface RuleWithUseRegexLiteralsOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseRegexLiteralsOptions;
}
export interface RuleWithUseRegexpTestOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseRegexpTestOptions;
}
export interface RuleWithUseSimpleNumberKeysOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseSimpleNumberKeysOptions;
}
export interface RuleWithUseSimplifiedLogicExpressionOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseSimplifiedLogicExpressionOptions;
}
export interface RuleWithUseWhileOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseWhileOptions;
}
export interface RuleWithNoBeforeInteractiveScriptOutsideDocumentOptions {
	level: RulePlainConfiguration;
	options?: NoBeforeInteractiveScriptOutsideDocumentOptions;
}
export interface RuleWithNoChildrenPropOptions {
	level: RulePlainConfiguration;
	options?: NoChildrenPropOptions;
}
export interface RuleWithNoComponentHookFactoriesOptions {
	level: RulePlainConfiguration;
	options?: NoComponentHookFactoriesOptions;
}
export interface RuleWithNoConstAssignOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoConstAssignOptions;
}
export interface RuleWithNoConstantConditionOptions {
	level: RulePlainConfiguration;
	options?: NoConstantConditionOptions;
}
export interface RuleWithNoConstantMathMinMaxClampOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoConstantMathMinMaxClampOptions;
}
export interface RuleWithNoConstructorReturnOptions {
	level: RulePlainConfiguration;
	options?: NoConstructorReturnOptions;
}
export interface RuleWithNoDuplicateArgumentNamesOptions {
	level: RulePlainConfiguration;
	options?: NoDuplicateArgumentNamesOptions;
}
export interface RuleWithNoDuplicateAttributesOptions {
	level: RulePlainConfiguration;
	options?: NoDuplicateAttributesOptions;
}
export interface RuleWithNoDuplicateEnumValueNamesOptions {
	level: RulePlainConfiguration;
	options?: NoDuplicateEnumValueNamesOptions;
}
export interface RuleWithNoDuplicateFieldDefinitionNamesOptions {
	level: RulePlainConfiguration;
	options?: NoDuplicateFieldDefinitionNamesOptions;
}
export interface RuleWithNoDuplicateInputFieldNamesOptions {
	level: RulePlainConfiguration;
	options?: NoDuplicateInputFieldNamesOptions;
}
export interface RuleWithNoDuplicateVariableNamesOptions {
	level: RulePlainConfiguration;
	options?: NoDuplicateVariableNamesOptions;
}
export interface RuleWithNoEmptyCharacterClassInRegexOptions {
	level: RulePlainConfiguration;
	options?: NoEmptyCharacterClassInRegexOptions;
}
export interface RuleWithNoEmptyPatternOptions {
	level: RulePlainConfiguration;
	options?: NoEmptyPatternOptions;
}
export interface RuleWithNoGlobalDirnameFilenameOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoGlobalDirnameFilenameOptions;
}
export interface RuleWithNoGlobalObjectCallsOptions {
	level: RulePlainConfiguration;
	options?: NoGlobalObjectCallsOptions;
}
export interface RuleWithNoInnerDeclarationsOptions {
	level: RulePlainConfiguration;
	options?: NoInnerDeclarationsOptions;
}
export interface RuleWithNoInvalidBuiltinInstantiationOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoInvalidBuiltinInstantiationOptions;
}
export interface RuleWithNoInvalidConstructorSuperOptions {
	level: RulePlainConfiguration;
	options?: NoInvalidConstructorSuperOptions;
}
export interface RuleWithNoInvalidDirectionInLinearGradientOptions {
	level: RulePlainConfiguration;
	options?: NoInvalidDirectionInLinearGradientOptions;
}
export interface RuleWithNoInvalidGridAreasOptions {
	level: RulePlainConfiguration;
	options?: NoInvalidGridAreasOptions;
}
export interface RuleWithNoInvalidPositionAtImportRuleOptions {
	level: RulePlainConfiguration;
	options?: NoInvalidPositionAtImportRuleOptions;
}
export interface RuleWithNoInvalidUseBeforeDeclarationOptions {
	level: RulePlainConfiguration;
	options?: NoInvalidUseBeforeDeclarationOptions;
}
export interface RuleWithNoJsxNamespaceOptions {
	level: RulePlainConfiguration;
	options?: NoJsxNamespaceOptions;
}
export interface RuleWithNoMissingVarFunctionOptions {
	level: RulePlainConfiguration;
	options?: NoMissingVarFunctionOptions;
}
export interface RuleWithNoNestedComponentDefinitionsOptions {
	level: RulePlainConfiguration;
	options?: NoNestedComponentDefinitionsOptions;
}
export interface RuleWithNoNextAsyncClientComponentOptions {
	level: RulePlainConfiguration;
	options?: NoNextAsyncClientComponentOptions;
}
export interface RuleWithNoNodejsModulesOptions {
	level: RulePlainConfiguration;
	options?: NoNodejsModulesOptions;
}
export interface RuleWithNoNonoctalDecimalEscapeOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoNonoctalDecimalEscapeOptions;
}
export interface RuleWithNoPlaywrightMissingAwaitOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoPlaywrightMissingAwaitOptions;
}
export interface RuleWithNoPrecisionLossOptions {
	level: RulePlainConfiguration;
	options?: NoPrecisionLossOptions;
}
export interface RuleWithNoPrivateImportsOptions {
	level: RulePlainConfiguration;
	options?: NoPrivateImportsOptions;
}
export interface RuleWithNoProcessGlobalOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoProcessGlobalOptions;
}
export interface RuleWithNoQwikUseVisibleTaskOptions {
	level: RulePlainConfiguration;
	options?: NoQwikUseVisibleTaskOptions;
}
export interface RuleWithNoReactNativeRawTextOptions {
	level: RulePlainConfiguration;
	options?: NoReactNativeRawTextOptions;
}
export interface RuleWithNoReactPropAssignmentsOptions {
	level: RulePlainConfiguration;
	options?: NoReactPropAssignmentsOptions;
}
export interface RuleWithNoRenderReturnValueOptions {
	level: RulePlainConfiguration;
	options?: NoRenderReturnValueOptions;
}
export interface RuleWithNoRestrictedElementsOptions {
	level: RulePlainConfiguration;
	options?: NoRestrictedElementsOptions;
}
export interface RuleWithNoSelfAssignOptions {
	level: RulePlainConfiguration;
	options?: NoSelfAssignOptions;
}
export interface RuleWithNoSetterReturnOptions {
	level: RulePlainConfiguration;
	options?: NoSetterReturnOptions;
}
export interface RuleWithNoSolidDestructuredPropsOptions {
	level: RulePlainConfiguration;
	options?: NoSolidDestructuredPropsOptions;
}
export interface RuleWithNoStringCaseMismatchOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoStringCaseMismatchOptions;
}
export interface RuleWithNoSwitchDeclarationsOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoSwitchDeclarationsOptions;
}
export interface RuleWithNoUndeclaredDependenciesOptions {
	level: RulePlainConfiguration;
	options?: NoUndeclaredDependenciesOptions;
}
export interface RuleWithNoUndeclaredVariablesOptions {
	level: RulePlainConfiguration;
	options?: NoUndeclaredVariablesOptions;
}
export interface RuleWithNoUnknownFunctionOptions {
	level: RulePlainConfiguration;
	options?: NoUnknownFunctionOptions;
}
export interface RuleWithNoUnknownMediaFeatureNameOptions {
	level: RulePlainConfiguration;
	options?: NoUnknownMediaFeatureNameOptions;
}
export interface RuleWithNoUnknownPropertyOptions {
	level: RulePlainConfiguration;
	options?: NoUnknownPropertyOptions;
}
export interface RuleWithNoUnknownPseudoClassOptions {
	level: RulePlainConfiguration;
	options?: NoUnknownPseudoClassOptions;
}
export interface RuleWithNoUnknownPseudoElementOptions {
	level: RulePlainConfiguration;
	options?: NoUnknownPseudoElementOptions;
}
export interface RuleWithNoUnknownTypeSelectorOptions {
	level: RulePlainConfiguration;
	options?: NoUnknownTypeSelectorOptions;
}
export interface RuleWithNoUnknownUnitOptions {
	level: RulePlainConfiguration;
	options?: NoUnknownUnitOptions;
}
export interface RuleWithNoUnmatchableAnbSelectorOptions {
	level: RulePlainConfiguration;
	options?: NoUnmatchableAnbSelectorOptions;
}
export interface RuleWithNoUnreachableOptions {
	level: RulePlainConfiguration;
	options?: NoUnreachableOptions;
}
export interface RuleWithNoUnreachableSuperOptions {
	level: RulePlainConfiguration;
	options?: NoUnreachableSuperOptions;
}
export interface RuleWithNoUnresolvedImportsOptions {
	level: RulePlainConfiguration;
	options?: NoUnresolvedImportsOptions;
}
export interface RuleWithNoUnsafeFinallyOptions {
	level: RulePlainConfiguration;
	options?: NoUnsafeFinallyOptions;
}
export interface RuleWithNoUnsafeOptionalChainingOptions {
	level: RulePlainConfiguration;
	options?: NoUnsafeOptionalChainingOptions;
}
export interface RuleWithNoUnusedFunctionParametersOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoUnusedFunctionParametersOptions;
}
export interface RuleWithNoUnusedImportsOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoUnusedImportsOptions;
}
export interface RuleWithNoUnusedInstantiationOptions {
	level: RulePlainConfiguration;
	options?: NoUnusedInstantiationOptions;
}
export interface RuleWithNoUnusedLabelsOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoUnusedLabelsOptions;
}
export interface RuleWithNoUnusedPrivateClassMembersOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoUnusedPrivateClassMembersOptions;
}
export interface RuleWithNoUnusedVariablesOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoUnusedVariablesOptions;
}
export interface RuleWithNoVoidElementsWithChildrenOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoVoidElementsWithChildrenOptions;
}
export interface RuleWithNoVoidTypeReturnOptions {
	level: RulePlainConfiguration;
	options?: NoVoidTypeReturnOptions;
}
export interface RuleWithNoVueDataObjectDeclarationOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoVueDataObjectDeclarationOptions;
}
export interface RuleWithNoVueDuplicateKeysOptions {
	level: RulePlainConfiguration;
	options?: NoVueDuplicateKeysOptions;
}
export interface RuleWithNoVueImportCompilerMacrosOptions {
	level: RulePlainConfiguration;
	options?: NoVueImportCompilerMacrosOptions;
}
export interface RuleWithNoVueRefAsOperandOptions {
	level: RulePlainConfiguration;
	options?: NoVueRefAsOperandOptions;
}
export interface RuleWithNoVueReservedKeysOptions {
	level: RulePlainConfiguration;
	options?: NoVueReservedKeysOptions;
}
export interface RuleWithNoVueReservedPropsOptions {
	level: RulePlainConfiguration;
	options?: NoVueReservedPropsOptions;
}
export interface RuleWithNoVueSetupPropsReactivityLossOptions {
	level: RulePlainConfiguration;
	options?: NoVueSetupPropsReactivityLossOptions;
}
export interface RuleWithNoVueVIfWithVForOptions {
	level: RulePlainConfiguration;
	options?: NoVueVIfWithVForOptions;
}
export interface RuleWithNoVueVOnNumberValuesOptions {
	level: RulePlainConfiguration;
	options?: NoVueVOnNumberValuesOptions;
}
export interface RuleWithUseExhaustiveDependenciesOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseExhaustiveDependenciesOptions;
}
export interface RuleWithUseGraphqlNamedOperationsOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseGraphqlNamedOperationsOptions;
}
export interface RuleWithUseHookAtTopLevelOptions {
	level: RulePlainConfiguration;
	options?: UseHookAtTopLevelOptions;
}
export interface RuleWithUseImageSizeOptions {
	level: RulePlainConfiguration;
	options?: UseImageSizeOptions;
}
export interface RuleWithUseImportExtensionsOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseImportExtensionsOptions;
}
export interface RuleWithUseInlineScriptIdOptions {
	level: RulePlainConfiguration;
	options?: UseInlineScriptIdOptions;
}
export interface RuleWithUseIsNanOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseIsNanOptions;
}
export interface RuleWithUseJsonImportAttributesOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseJsonImportAttributesOptions;
}
export interface RuleWithUseJsxKeyInIterableOptions {
	level: RulePlainConfiguration;
	options?: UseJsxKeyInIterableOptions;
}
export interface RuleWithUseLoneAnonymousOperationOptions {
	level: RulePlainConfiguration;
	options?: UseLoneAnonymousOperationOptions;
}
export interface RuleWithUseParseIntRadixOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseParseIntRadixOptions;
}
export interface RuleWithUsePlaywrightValidDescribeCallbackOptions {
	level: RulePlainConfiguration;
	options?: UsePlaywrightValidDescribeCallbackOptions;
}
export interface RuleWithUseQwikClasslistOptions {
	level: RulePlainConfiguration;
	options?: UseQwikClasslistOptions;
}
export interface RuleWithUseQwikLoaderLocationOptions {
	level: RulePlainConfiguration;
	options?: UseQwikLoaderLocationOptions;
}
export interface RuleWithUseQwikMethodUsageOptions {
	level: RulePlainConfiguration;
	options?: UseQwikMethodUsageOptions;
}
export interface RuleWithUseQwikValidLexicalScopeOptions {
	level: RulePlainConfiguration;
	options?: UseQwikValidLexicalScopeOptions;
}
export interface RuleWithUseReactAsyncServerFunctionOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseReactAsyncServerFunctionOptions;
}
export interface RuleWithUseReactNativePlatformComponentsOptions {
	level: RulePlainConfiguration;
	options?: UseReactNativePlatformComponentsOptions;
}
export interface RuleWithUseSingleJsDocAsteriskOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseSingleJsDocAsteriskOptions;
}
export interface RuleWithUseUniqueElementIdsOptions {
	level: RulePlainConfiguration;
	options?: UseUniqueElementIdsOptions;
}
export interface RuleWithUseValidForDirectionOptions {
	level: RulePlainConfiguration;
	options?: UseValidForDirectionOptions;
}
export interface RuleWithUseValidTypeofOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseValidTypeofOptions;
}
export interface RuleWithUseVueVForKeyOptions {
	level: RulePlainConfiguration;
	options?: UseVueVForKeyOptions;
}
export interface RuleWithUseVueValidTemplateRootOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseVueValidTemplateRootOptions;
}
export interface RuleWithUseVueValidVBindOptions {
	level: RulePlainConfiguration;
	options?: UseVueValidVBindOptions;
}
export interface RuleWithUseVueValidVCloakOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseVueValidVCloakOptions;
}
export interface RuleWithUseVueValidVElseOptions {
	level: RulePlainConfiguration;
	options?: UseVueValidVElseOptions;
}
export interface RuleWithUseVueValidVElseIfOptions {
	level: RulePlainConfiguration;
	options?: UseVueValidVElseIfOptions;
}
export interface RuleWithUseVueValidVForOptions {
	level: RulePlainConfiguration;
	options?: UseVueValidVForOptions;
}
export interface RuleWithUseVueValidVHtmlOptions {
	level: RulePlainConfiguration;
	options?: UseVueValidVHtmlOptions;
}
export interface RuleWithUseVueValidVIfOptions {
	level: RulePlainConfiguration;
	options?: UseVueValidVIfOptions;
}
export interface RuleWithUseVueValidVOnOptions {
	level: RulePlainConfiguration;
	options?: UseVueValidVOnOptions;
}
export interface RuleWithUseVueValidVOnceOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseVueValidVOnceOptions;
}
export interface RuleWithUseVueValidVPreOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseVueValidVPreOptions;
}
export interface RuleWithUseVueValidVTextOptions {
	level: RulePlainConfiguration;
	options?: UseVueValidVTextOptions;
}
export interface RuleWithUseYieldOptions {
	level: RulePlainConfiguration;
	options?: UseYieldOptions;
}
export interface RuleWithNoAccidentalBitwiseOperatorsOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoAccidentalBitwiseOperatorsOptions;
}
export interface RuleWithNoAmdOptions {
	level: RulePlainConfiguration;
	options?: NoAmdOptions;
}
export interface RuleWithNoArgumentsCallerOrCalleeOptions {
	level: RulePlainConfiguration;
	options?: NoArgumentsCallerOrCalleeOptions;
}
export interface RuleWithNoArrayDeleteOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoArrayDeleteOptions;
}
export interface RuleWithNoArrayMethodsOnArgumentsOptions {
	level: RulePlainConfiguration;
	options?: NoArrayMethodsOnArgumentsOptions;
}
export interface RuleWithNoArrayReduceOptions {
	level: RulePlainConfiguration;
	options?: NoArrayReduceOptions;
}
export interface RuleWithNoArrayReverseOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoArrayReverseOptions;
}
export interface RuleWithNoArraySortForMinMaxOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoArraySortForMinMaxOptions;
}
export interface RuleWithNoAstroComponentDefaultExportOptions {
	level: RulePlainConfiguration;
	options?: NoAstroComponentDefaultExportOptions;
}
export interface RuleWithNoAstroConflictingSetDirectivesOptions {
	level: RulePlainConfiguration;
	options?: NoAstroConflictingSetDirectivesOptions;
}
export interface RuleWithNoAstroSetHtmlDirectiveOptions {
	level: RulePlainConfiguration;
	options?: NoAstroSetHtmlDirectiveOptions;
}
export interface RuleWithNoAsyncPromiseFinallyOptions {
	level: RulePlainConfiguration;
	options?: NoAsyncPromiseFinallyOptions;
}
export interface RuleWithNoAwaitInPromiseMethodsOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoAwaitInPromiseMethodsOptions;
}
export interface RuleWithNoBaseToStringOptions {
	level: RulePlainConfiguration;
	options?: NoBaseToStringOptions;
}
export interface RuleWithNoBooleanSortComparatorOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoBooleanSortComparatorOptions;
}
export interface RuleWithNoBreakInNestedLoopOptions {
	level: RulePlainConfiguration;
	options?: NoBreakInNestedLoopOptions;
}
export interface RuleWithNoBufferConstructorOptions {
	level: RulePlainConfiguration;
	options?: NoBufferConstructorOptions;
}
export interface RuleWithNoBunModulesOptions {
	level: RulePlainConfiguration;
	options?: NoBunModulesOptions;
}
export interface RuleWithNoCanvasToImageOptions {
	level: RulePlainConfiguration;
	options?: NoCanvasToImageOptions;
}
export interface RuleWithNoChainedComparisonOptions {
	level: RulePlainConfiguration;
	options?: NoChainedComparisonOptions;
}
export interface RuleWithNoCollectionBracketAccessOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoCollectionBracketAccessOptions;
}
export interface RuleWithNoConfusingArraySpliceOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoConfusingArraySpliceOptions;
}
export interface RuleWithNoConsoleSpacesOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoConsoleSpacesOptions;
}
export interface RuleWithNoConstantComparisonsOptions {
	level: RulePlainConfiguration;
	options?: NoConstantComparisonsOptions;
}
export interface RuleWithNoConvexCollectInQueryOptions {
	level: RulePlainConfiguration;
	options?: NoConvexCollectInQueryOptions;
}
export interface RuleWithNoConvexDuplicateIndexesOptions {
	level: RulePlainConfiguration;
	options?: NoConvexDuplicateIndexesOptions;
}
export interface RuleWithNoConvexOldRegisteredFunctionSyntaxOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoConvexOldRegisteredFunctionSyntaxOptions;
}
export interface RuleWithNoConvexProcessEnvOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoConvexProcessEnvOptions;
}
export interface RuleWithNoConvexQueryFilterOptions {
	level: RulePlainConfiguration;
	options?: NoConvexQueryFilterOptions;
}
export interface RuleWithNoConvexTimeOrRandomInQueriesOptions {
	level: RulePlainConfiguration;
	options?: NoConvexTimeOrRandomInQueriesOptions;
}
export interface RuleWithNoConvexTopOfHourCronsOptions {
	level: RulePlainConfiguration;
	options?: NoConvexTopOfHourCronsOptions;
}
export interface RuleWithNoConvexWrongRuntimeImportsOptions {
	level: RulePlainConfiguration;
	options?: NoConvexWrongRuntimeImportsOptions;
}
export interface RuleWithNoDanglingUnderscoreOptions {
	level: RulePlainConfiguration;
	options?: NoDanglingUnderscoreOptions;
}
export interface RuleWithNoDeclarationsBeforeEarlyExitOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoDeclarationsBeforeEarlyExitOptions;
}
export interface RuleWithNoDisabledAttributeOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoDisabledAttributeOptions;
}
export interface RuleWithNoDoubleComparisonOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoDoubleComparisonOptions;
}
export interface RuleWithNoDrizzleDbObjectInsideTransactionOptions {
	level: RulePlainConfiguration;
	options?: NoDrizzleDbObjectInsideTransactionOptions;
}
export interface RuleWithNoDuplicateExportsOptions {
	level: RulePlainConfiguration;
	options?: NoDuplicateExportsOptions;
}
export interface RuleWithNoDuplicateIfBranchesOptions {
	level: RulePlainConfiguration;
	options?: NoDuplicateIfBranchesOptions;
}
export interface RuleWithNoDuplicateLogicalOperandsOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoDuplicateLogicalOperandsOptions;
}
export interface RuleWithNoDuplicateMapKeysOptions {
	level: RulePlainConfiguration;
	options?: NoDuplicateMapKeysOptions;
}
export interface RuleWithNoDuplicateTypeConstituentsOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoDuplicateTypeConstituentsOptions;
}
export interface RuleWithNoDynamicDeleteOptions {
	level: RulePlainConfiguration;
	options?: NoDynamicDeleteOptions;
}
export interface RuleWithNoDynamicRequireOptions {
	level: RulePlainConfiguration;
	options?: NoDynamicRequireOptions;
}
export interface RuleWithNoEagerArrayMethodsInLoopsOptions {
	level: RulePlainConfiguration;
	options?: NoEagerArrayMethodsInLoopsOptions;
}
export interface RuleWithNoErasingOperationOptions {
	level: RulePlainConfiguration;
	options?: NoErasingOperationOptions;
}
export interface RuleWithNoExcessiveNestedBlocksOptions {
	level: RulePlainConfiguration;
	options?: NoExcessiveNestedBlocksOptions;
}
export interface RuleWithNoExcessiveNestedCallsOptions {
	level: RulePlainConfiguration;
	options?: NoExcessiveNestedCallsOptions;
}
export interface RuleWithNoExcessiveSelectorComplexityOptions {
	level: RulePlainConfiguration;
	options?: NoExcessiveSelectorComplexityOptions;
}
export interface RuleWithNoExcessiveStatementsPerFunctionOptions {
	level: RulePlainConfiguration;
	options?: NoExcessiveStatementsPerFunctionOptions;
}
export interface RuleWithNoExpectToHaveBeenCalledOnceOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoExpectToHaveBeenCalledOnceOptions;
}
export interface RuleWithNoExtendNativeOptions {
	level: RulePlainConfiguration;
	options?: NoExtendNativeOptions;
}
export interface RuleWithNoFloatingPromisesOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoFloatingPromisesOptions;
}
export interface RuleWithNoGithubActionsWorkflowWildcardPermissionsOptions {
	level: RulePlainConfiguration;
	options?: NoGithubActionsWorkflowWildcardPermissionsOptions;
}
export interface RuleWithNoImmediateMutationOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoImmediateMutationOptions;
}
export interface RuleWithNoImpliedEvalOptions {
	level: RulePlainConfiguration;
	options?: NoImpliedEvalOptions;
}
export interface RuleWithNoInstanceofBuiltinsOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoInstanceofBuiltinsOptions;
}
export interface RuleWithNoInvalidFetchOptionsOptions {
	level: RulePlainConfiguration;
	options?: NoInvalidFetchOptionsOptions;
}
export interface RuleWithNoInvalidFileInputAcceptOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoInvalidFileInputAcceptOptions;
}
export interface RuleWithNoInvalidPropertyInitValueOptions {
	level: RulePlainConfiguration;
	options?: NoInvalidPropertyInitValueOptions;
}
export interface RuleWithNoInvalidRemoveEventListenerOptions {
	level: RulePlainConfiguration;
	options?: NoInvalidRemoveEventListenerOptions;
}
export interface RuleWithNoInvalidThisOptions {
	level: RulePlainConfiguration;
	options?: NoInvalidThisOptions;
}
export interface RuleWithNoJasmineGlobalsOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoJasmineGlobalsOptions;
}
export interface RuleWithNoJsRestrictedPropertiesOptions {
	level: RulePlainConfiguration;
	options?: NoJsRestrictedPropertiesOptions;
}
export interface RuleWithNoJsonUnsafeValuesOptions {
	level: RulePlainConfiguration;
	options?: NoJsonUnsafeValuesOptions;
}
export interface RuleWithNoLateCurrentTargetAccessOptions {
	level: RulePlainConfiguration;
	options?: NoLateCurrentTargetAccessOptions;
}
export interface RuleWithNoLateEventControlOptions {
	level: RulePlainConfiguration;
	options?: NoLateEventControlOptions;
}
export interface RuleWithNoMagicArrayFlatDepthOptions {
	level: RulePlainConfiguration;
	options?: NoMagicArrayFlatDepthOptions;
}
export interface RuleWithNoMapSpreadOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoMapSpreadOptions;
}
export interface RuleWithNoMeaninglessVoidOperatorOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoMeaninglessVoidOperatorOptions;
}
export interface RuleWithNoMisleadingLineBreaksOptions {
	level: RulePlainConfiguration;
	options?: NoMisleadingLineBreaksOptions;
}
export interface RuleWithNoMisleadingReturnTypeOptions {
	level: RulePlainConfiguration;
	options?: NoMisleadingReturnTypeOptions;
}
export interface RuleWithNoMismatchedAccessorTypesOptions {
	level: RulePlainConfiguration;
	options?: NoMismatchedAccessorTypesOptions;
}
export interface RuleWithNoMismatchedArraySpreadFallbackOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoMismatchedArraySpreadFallbackOptions;
}
export interface RuleWithNoMismatchedMapKeyOptions {
	level: RulePlainConfiguration;
	options?: NoMismatchedMapKeyOptions;
}
export interface RuleWithNoMisplacedListElementsOptions {
	level: RulePlainConfiguration;
	options?: NoMisplacedListElementsOptions;
}
export interface RuleWithNoMissingScssInterpolationOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoMissingScssInterpolationOptions;
}
export interface RuleWithNoMissingThrowOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoMissingThrowOptions;
}
export interface RuleWithNoMisusedPromisesOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoMisusedPromisesOptions;
}
export interface RuleWithNoMisusedSpreadOptions {
	level: RulePlainConfiguration;
	options?: NoMisusedSpreadOptions;
}
export interface RuleWithNoMixedReturnsOptions {
	level: RulePlainConfiguration;
	options?: NoMixedReturnsOptions;
}
export interface RuleWithNoMutableExportsOptions {
	level: RulePlainConfiguration;
	options?: NoMutableExportsOptions;
}
export interface RuleWithNoNegatedArrayPredicateOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoNegatedArrayPredicateOptions;
}
export interface RuleWithNoNegatedComparisonOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoNegatedComparisonOptions;
}
export interface RuleWithNoNegationInEqualityCheckOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoNegationInEqualityCheckOptions;
}
export interface RuleWithNoNestedSwitchOptions {
	level: RulePlainConfiguration;
	options?: NoNestedSwitchOptions;
}
export interface RuleWithNoNestedTemplateLiteralsOptions {
	level: RulePlainConfiguration;
	options?: NoNestedTemplateLiteralsOptions;
}
export interface RuleWithNoNewArrayOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoNewArrayOptions;
}
export interface RuleWithNoNewRequireOptions {
	level: RulePlainConfiguration;
	options?: NoNewRequireOptions;
}
export interface RuleWithNoNonScalableViewportOptions {
	level: RulePlainConfiguration;
	options?: NoNonScalableViewportOptions;
}
export interface RuleWithNoNullOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoNullOptions;
}
export interface RuleWithNoNumberArgumentOutOfRangeOptions {
	level: RulePlainConfiguration;
	options?: NoNumberArgumentOutOfRangeOptions;
}
export interface RuleWithNoObjectConstructorOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoObjectConstructorOptions;
}
export interface RuleWithNoObjectLiteralComparisonOptions {
	level: RulePlainConfiguration;
	options?: NoObjectLiteralComparisonOptions;
}
export interface RuleWithNoObsoleteAttributesOptions {
	level: RulePlainConfiguration;
	options?: NoObsoleteAttributesOptions;
}
export interface RuleWithNoObsoleteTagsOptions {
	level: RulePlainConfiguration;
	options?: NoObsoleteTagsOptions;
}
export interface RuleWithNoOctalOptions {
	level: RulePlainConfiguration;
	options?: NoOctalOptions;
}
export interface RuleWithNoOuterScopeInIsolatedFunctionsOptions {
	level: RulePlainConfiguration;
	options?: NoOuterScopeInIsolatedFunctionsOptions;
}
export interface RuleWithNoPathConcatOptions {
	level: RulePlainConfiguration;
	options?: NoPathConcatOptions;
}
export interface RuleWithNoPlaywrightNthMethodsOptions {
	level: RulePlainConfiguration;
	options?: NoPlaywrightNthMethodsOptions;
}
export interface RuleWithNoPlaywrightUnsafeReferencesOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoPlaywrightUnsafeReferencesOptions;
}
export interface RuleWithNoProcessExitOptions {
	level: RulePlainConfiguration;
	options?: NoProcessExitOptions;
}
export interface RuleWithNoPromiseExecutorReturnOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoPromiseExecutorReturnOptions;
}
export interface RuleWithNoPseudoElementInFunctionalPseudoClassOptions {
	level: RulePlainConfiguration;
	options?: NoPseudoElementInFunctionalPseudoClassOptions;
}
export interface RuleWithNoReactDirectStateMutationOptions {
	level: RulePlainConfiguration;
	options?: NoReactDirectStateMutationOptions;
}
export interface RuleWithNoReactObjectTypeAsDefaultPropOptions {
	level: RulePlainConfiguration;
	options?: NoReactObjectTypeAsDefaultPropOptions;
}
export interface RuleWithNoRedundantTypeConstituentsOptions {
	level: RulePlainConfiguration;
	options?: NoRedundantTypeConstituentsOptions;
}
export interface RuleWithNoRestrictedDependenciesOptions {
	level: RulePlainConfiguration;
	options?: NoRestrictedDependenciesOptions;
}
export interface RuleWithNoReturnArrayPushOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoReturnArrayPushOptions;
}
export interface RuleWithNoReturnInFinallyOptions {
	level: RulePlainConfiguration;
	options?: NoReturnInFinallyOptions;
}
export interface RuleWithNoReturnInTestOptions {
	level: RulePlainConfiguration;
	options?: NoReturnInTestOptions;
}
export interface RuleWithNoScssDeprecatedColorFunctionsOptions {
	level: RulePlainConfiguration;
	options?: NoScssDeprecatedColorFunctionsOptions;
}
export interface RuleWithNoScssNullComparisonOptions {
	level: RulePlainConfiguration;
	options?: NoScssNullComparisonOptions;
}
export interface RuleWithNoSelfImportOptions {
	level: RulePlainConfiguration;
	options?: NoSelfImportOptions;
}
export interface RuleWithNoSelfNestedLayerOptions {
	level: RulePlainConfiguration;
	options?: NoSelfNestedLayerOptions;
}
export interface RuleWithNoSharedBranchCodeOptions {
	level: RulePlainConfiguration;
	options?: NoSharedBranchCodeOptions;
}
export interface RuleWithNoShortTimeValuesOptions {
	level: RulePlainConfiguration;
	options?: NoShortTimeValuesOptions;
}
export interface RuleWithNoSinglePromiseInPromiseMethodsOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoSinglePromiseInPromiseMethodsOptions;
}
export interface RuleWithNoSolidEarlyReturnOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoSolidEarlyReturnOptions;
}
export interface RuleWithNoSubtractionComparisonOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoSubtractionComparisonOptions;
}
export interface RuleWithNoSvelteAddEventListenerOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoSvelteAddEventListenerOptions;
}
export interface RuleWithNoSvelteAsyncStoreOptions {
	level: RulePlainConfiguration;
	options?: NoSvelteAsyncStoreOptions;
}
export interface RuleWithNoSvelteAtDebugTagsOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoSvelteAtDebugTagsOptions;
}
export interface RuleWithNoSvelteAtHtmlTagsOptions {
	level: RulePlainConfiguration;
	options?: NoSvelteAtHtmlTagsOptions;
}
export interface RuleWithNoSvelteBindValueOnCheckableInputsOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoSvelteBindValueOnCheckableInputsOptions;
}
export interface RuleWithNoSvelteClassDirectiveOptions {
	level: RulePlainConfiguration;
	options?: NoSvelteClassDirectiveOptions;
}
export interface RuleWithNoSvelteExportLetOptions {
	level: RulePlainConfiguration;
	options?: NoSvelteExportLetOptions;
}
export interface RuleWithNoSvelteIgnoredUnsubscribeOptions {
	level: RulePlainConfiguration;
	options?: NoSvelteIgnoredUnsubscribeOptions;
}
export interface RuleWithNoSvelteInspectOptions {
	level: RulePlainConfiguration;
	options?: NoSvelteInspectOptions;
}
export interface RuleWithNoSvelteInternalOptions {
	level: RulePlainConfiguration;
	options?: NoSvelteInternalOptions;
}
export interface RuleWithNoSvelteLegacyConstOptions {
	level: RulePlainConfiguration;
	options?: NoSvelteLegacyConstOptions;
}
export interface RuleWithNoSvelteObjectInTextMustachesOptions {
	level: RulePlainConfiguration;
	options?: NoSvelteObjectInTextMustachesOptions;
}
export interface RuleWithNoSvelteUnnecessaryStateWrapOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoSvelteUnnecessaryStateWrapOptions;
}
export interface RuleWithNoSvelteUselessDerivedByOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoSvelteUselessDerivedByOptions;
}
export interface RuleWithNoSyncMethodsOptions {
	level: RulePlainConfiguration;
	options?: NoSyncMethodsOptions;
}
export interface RuleWithNoTailwindArbitraryValueOptions {
	level: RulePlainConfiguration;
	options?: NoTailwindArbitraryValueOptions;
}
export interface RuleWithNoTailwindConflictingClassesOptions {
	level: RulePlainConfiguration;
	options?: NoTailwindConflictingClassesOptions;
}
export interface RuleWithNoTailwindLegacyImportantOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoTailwindLegacyImportantOptions;
}
export interface RuleWithNoTailwindLegacyUtilitiesOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoTailwindLegacyUtilitiesOptions;
}
export interface RuleWithNoTailwindRawColorsOptions {
	level: RulePlainConfiguration;
	options?: NoTailwindRawColorsOptions;
}
export interface RuleWithNoTailwindRestrictedClassesOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoTailwindRestrictedClassesOptions;
}
export interface RuleWithNoTailwindRestyledComponentsOptions {
	level: RulePlainConfiguration;
	options?: NoTailwindRestyledComponentsOptions;
}
export interface RuleWithNoTanstackQueryRestDestructuringOptions {
	level: RulePlainConfiguration;
	options?: NoTanstackQueryRestDestructuringOptions;
}
export interface RuleWithNoTanstackQueryUnstableDepsOptions {
	level: RulePlainConfiguration;
	options?: NoTanstackQueryUnstableDepsOptions;
}
export interface RuleWithNoTanstackQueryVoidQueryFnOptions {
	level: RulePlainConfiguration;
	options?: NoTanstackQueryVoidQueryFnOptions;
}
export interface RuleWithNoTestGlobalsOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoTestGlobalsOptions;
}
export interface RuleWithNoTestHooksOptions {
	level: RulePlainConfiguration;
	options?: NoTestHooksOptions;
}
export interface RuleWithNoThisOutsideOfClassOptions {
	level: RulePlainConfiguration;
	options?: NoThisOutsideOfClassOptions;
}
export interface RuleWithNoTripleSlashReferenceOptions {
	level: RulePlainConfiguration;
	options?: NoTripleSlashReferenceOptions;
}
export interface RuleWithNoUndeclaredClassesOptions {
	level: RulePlainConfiguration;
	options?: NoUndeclaredClassesOptions;
}
export interface RuleWithNoUndeclaredCustomPropertiesOptions {
	level: RulePlainConfiguration;
	options?: NoUndeclaredCustomPropertiesOptions;
}
export interface RuleWithNoUninvokedArrayCallbackOptions {
	level: RulePlainConfiguration;
	options?: NoUninvokedArrayCallbackOptions;
}
export interface RuleWithNoUnknownAtRuleDescriptorOptions {
	level: RulePlainConfiguration;
	options?: NoUnknownAtRuleDescriptorOptions;
}
export interface RuleWithNoUnknownMediaFeatureValueOptions {
	level: RulePlainConfiguration;
	options?: NoUnknownMediaFeatureValueOptions;
}
export interface RuleWithNoUnmodifiedLoopConditionOptions {
	level: RulePlainConfiguration;
	options?: NoUnmodifiedLoopConditionOptions;
}
export interface RuleWithNoUnnecessaryStringTrimOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoUnnecessaryStringTrimOptions;
}
export interface RuleWithNoUnreadableForOfExpressionOptions {
	level: RulePlainConfiguration;
	options?: NoUnreadableForOfExpressionOptions;
}
export interface RuleWithNoUnreadableIifeOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoUnreadableIifeOptions;
}
export interface RuleWithNoUnresolvedDefaultImportOptions {
	level: RulePlainConfiguration;
	options?: NoUnresolvedDefaultImportOptions;
}
export interface RuleWithNoUnsafeIframeSandboxOptions {
	level: RulePlainConfiguration;
	options?: NoUnsafeIframeSandboxOptions;
}
export interface RuleWithNoUnsafeMemberAccessOptions {
	level: RulePlainConfiguration;
	options?: NoUnsafeMemberAccessOptions;
}
export interface RuleWithNoUnsafePlusOperandsOptions {
	level: RulePlainConfiguration;
	options?: NoUnsafePlusOperandsOptions;
}
export interface RuleWithNoUnsafeReturnOptions {
	level: RulePlainConfiguration;
	options?: NoUnsafeReturnOptions;
}
export interface RuleWithNoUnsafeSqliteInterpolationOptions {
	level: RulePlainConfiguration;
	options?: NoUnsafeSqliteInterpolationOptions;
}
export interface RuleWithNoUnsafeTypeAssertionOptions {
	level: RulePlainConfiguration;
	options?: NoUnsafeTypeAssertionOptions;
}
export interface RuleWithNoUnsafeUnaryMinusOptions {
	level: RulePlainConfiguration;
	options?: NoUnsafeUnaryMinusOptions;
}
export interface RuleWithNoUnusedClassesOptions {
	level: RulePlainConfiguration;
	options?: NoUnusedClassesOptions;
}
export interface RuleWithNoUselessAssignmentOptions {
	level: RulePlainConfiguration;
	options?: NoUselessAssignmentOptions;
}
export interface RuleWithNoUselessAwaitOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoUselessAwaitOptions;
}
export interface RuleWithNoUselessBindOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoUselessBindOptions;
}
export interface RuleWithNoUselessCallOptions {
	level: RulePlainConfiguration;
	options?: NoUselessCallOptions;
}
export interface RuleWithNoUselessDateGetTimeOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoUselessDateGetTimeOptions;
}
export interface RuleWithNoUselessDefaultAssignmentOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoUselessDefaultAssignmentOptions;
}
export interface RuleWithNoUselessFallbackInSpreadOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoUselessFallbackInSpreadOptions;
}
export interface RuleWithNoUselessLengthCheckOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoUselessLengthCheckOptions;
}
export interface RuleWithNoUselessNestedTernaryOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoUselessNestedTernaryOptions;
}
export interface RuleWithNoUselessParameterPropertyAssignmentOptions {
	level: RulePlainConfiguration;
	options?: NoUselessParameterPropertyAssignmentOptions;
}
export interface RuleWithNoUselessQualifierOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoUselessQualifierOptions;
}
export interface RuleWithNoUselessReExportAllOptions {
	level: RulePlainConfiguration;
	options?: NoUselessReExportAllOptions;
}
export interface RuleWithNoUselessRecursionOptions {
	level: RulePlainConfiguration;
	options?: NoUselessRecursionOptions;
}
export interface RuleWithNoUselessSetConstructionOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoUselessSetConstructionOptions;
}
export interface RuleWithNoUselessSpliceOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoUselessSpliceOptions;
}
export interface RuleWithNoUselessSpreadOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoUselessSpreadOptions;
}
export interface RuleWithNoUselessTypeAssertionOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoUselessTypeAssertionOptions;
}
export interface RuleWithNoUselessTypeConversionOptions {
	level: RulePlainConfiguration;
	options?: NoUselessTypeConversionOptions;
}
export interface RuleWithNoVueAsyncComputedOptions {
	level: RulePlainConfiguration;
	options?: NoVueAsyncComputedOptions;
}
export interface RuleWithNoVueBooleanDefaultOptions {
	level: RulePlainConfiguration;
	options?: NoVueBooleanDefaultOptions;
}
export interface RuleWithNoVueChildContentOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoVueChildContentOptions;
}
export interface RuleWithNoVueComputedPropertiesInDataOptions {
	level: RulePlainConfiguration;
	options?: NoVueComputedPropertiesInDataOptions;
}
export interface RuleWithNoVueComputedPropertyCallOptions {
	level: RulePlainConfiguration;
	options?: NoVueComputedPropertyCallOptions;
}
export interface RuleWithNoVueContentOutsideBlockOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoVueContentOutsideBlockOptions;
}
export interface RuleWithNoVueDefineModelDefaultOptions {
	level: RulePlainConfiguration;
	options?: NoVueDefineModelDefaultOptions;
}
export interface RuleWithNoVueDeprecatedConfigKeyCodesOptions {
	level: RulePlainConfiguration;
	options?: NoVueDeprecatedConfigKeyCodesOptions;
}
export interface RuleWithNoVueDeprecatedDeleteSetOptions {
	level: RulePlainConfiguration;
	options?: NoVueDeprecatedDeleteSetOptions;
}
export interface RuleWithNoVueDeprecatedDestroyedLifecycleOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoVueDeprecatedDestroyedLifecycleOptions;
}
export interface RuleWithNoVueDeprecatedEventsApiOptions {
	level: RulePlainConfiguration;
	options?: NoVueDeprecatedEventsApiOptions;
}
export interface RuleWithNoVueDeprecatedFilterOptions {
	level: RulePlainConfiguration;
	options?: NoVueDeprecatedFilterOptions;
}
export interface RuleWithNoVueDeprecatedFunctionalTemplateOptions {
	level: RulePlainConfiguration;
	options?: NoVueDeprecatedFunctionalTemplateOptions;
}
export interface RuleWithNoVueDeprecatedHtmlElementIsOptions {
	level: RulePlainConfiguration;
	options?: NoVueDeprecatedHtmlElementIsOptions;
}
export interface RuleWithNoVueDeprecatedInlineTemplateOptions {
	level: RulePlainConfiguration;
	options?: NoVueDeprecatedInlineTemplateOptions;
}
export interface RuleWithNoVueDeprecatedListenersOptions {
	level: RulePlainConfiguration;
	options?: NoVueDeprecatedListenersOptions;
}
export interface RuleWithNoVueDeprecatedModelDefinitionOptions {
	level: RulePlainConfiguration;
	options?: NoVueDeprecatedModelDefinitionOptions;
}
export interface RuleWithNoVueDeprecatedPropsDefaultThisOptions {
	level: RulePlainConfiguration;
	options?: NoVueDeprecatedPropsDefaultThisOptions;
}
export interface RuleWithNoVueDeprecatedRouterLinkTagPropOptions {
	level: RulePlainConfiguration;
	options?: NoVueDeprecatedRouterLinkTagPropOptions;
}
export interface RuleWithNoVueDeprecatedScopeAttributeOptions {
	level: RulePlainConfiguration;
	options?: NoVueDeprecatedScopeAttributeOptions;
}
export interface RuleWithNoVueDeprecatedScopedSlotsOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoVueDeprecatedScopedSlotsOptions;
}
export interface RuleWithNoVueDeprecatedSlotAttributeOptions {
	level: RulePlainConfiguration;
	options?: NoVueDeprecatedSlotAttributeOptions;
}
export interface RuleWithNoVueDeprecatedSlotScopeOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoVueDeprecatedSlotScopeOptions;
}
export interface RuleWithNoVueDeprecatedVBindSyncOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoVueDeprecatedVBindSyncOptions;
}
export interface RuleWithNoVueDeprecatedVIsOptions {
	level: RulePlainConfiguration;
	options?: NoVueDeprecatedVIsOptions;
}
export interface RuleWithNoVueDeprecatedVOnNativeModifierOptions {
	level: RulePlainConfiguration;
	options?: NoVueDeprecatedVOnNativeModifierOptions;
}
export interface RuleWithNoVueDuplicateVElseIfOptions {
	level: RulePlainConfiguration;
	options?: NoVueDuplicateVElseIfOptions;
}
export interface RuleWithNoVueExcessivePropsOptions {
	level: RulePlainConfiguration;
	options?: NoVueExcessivePropsOptions;
}
export interface RuleWithNoVueExportInScriptSetupOptions {
	level: RulePlainConfiguration;
	options?: NoVueExportInScriptSetupOptions;
}
export interface RuleWithNoVueExposeAfterAwaitOptions {
	level: RulePlainConfiguration;
	options?: NoVueExposeAfterAwaitOptions;
}
export interface RuleWithNoVueLifecycleAfterAwaitOptions {
	level: RulePlainConfiguration;
	options?: NoVueLifecycleAfterAwaitOptions;
}
export interface RuleWithNoVueLoneTemplateOptions {
	level: RulePlainConfiguration;
	options?: NoVueLoneTemplateOptions;
}
export interface RuleWithNoVueMixinOptions {
	level: RulePlainConfiguration;
	options?: NoVueMixinOptions;
}
export interface RuleWithNoVueMultipleObjectsInClassOptions {
	level: RulePlainConfiguration;
	options?: NoVueMultipleObjectsInClassOptions;
}
export interface RuleWithNoVueMultipleSlotArgsOptions {
	level: RulePlainConfiguration;
	options?: NoVueMultipleSlotArgsOptions;
}
export interface RuleWithNoVueMutatingPropsOptions {
	level: RulePlainConfiguration;
	options?: NoVueMutatingPropsOptions;
}
export interface RuleWithNoVueNegationElseOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoVueNegationElseOptions;
}
export interface RuleWithNoVueRefObjectReactivityLossOptions {
	level: RulePlainConfiguration;
	options?: NoVueRefObjectReactivityLossOptions;
}
export interface RuleWithNoVueRequiredPropWithDefaultOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoVueRequiredPropWithDefaultOptions;
}
export interface RuleWithNoVueRestrictedCallAfterAwaitOptions {
	level: RulePlainConfiguration;
	options?: NoVueRestrictedCallAfterAwaitOptions;
}
export interface RuleWithNoVueRestrictedComponentOptionsOptions {
	level: RulePlainConfiguration;
	options?: NoVueRestrictedComponentOptionsOptions;
}
export interface RuleWithNoVueRestrictedVOnOptions {
	level: RulePlainConfiguration;
	options?: NoVueRestrictedVOnOptions;
}
export interface RuleWithNoVueRootVIfOptions {
	level: RulePlainConfiguration;
	options?: NoVueRootVIfOptions;
}
export interface RuleWithNoVueShadowNativeEventsOptions {
	level: RulePlainConfiguration;
	options?: NoVueShadowNativeEventsOptions;
}
export interface RuleWithNoVueSideEffectsInComputedOptions {
	level: RulePlainConfiguration;
	options?: NoVueSideEffectsInComputedOptions;
}
export interface RuleWithNoVueTemplateKeyOptions {
	level: RulePlainConfiguration;
	options?: NoVueTemplateKeyOptions;
}
export interface RuleWithNoVueTemplateShadowOptions {
	level: RulePlainConfiguration;
	options?: NoVueTemplateShadowOptions;
}
export interface RuleWithNoVueTextareaMustacheOptions {
	level: RulePlainConfiguration;
	options?: NoVueTextareaMustacheOptions;
}
export interface RuleWithNoVueThisInBeforeRouteEnterOptions {
	level: RulePlainConfiguration;
	options?: NoVueThisInBeforeRouteEnterOptions;
}
export interface RuleWithNoVueThisInTemplateOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoVueThisInTemplateOptions;
}
export interface RuleWithNoVueUndeclaredDirectivesOptions {
	level: RulePlainConfiguration;
	options?: NoVueUndeclaredDirectivesOptions;
}
export interface RuleWithNoVueUndeclaredEmitsOptions {
	level: RulePlainConfiguration;
	options?: NoVueUndeclaredEmitsOptions;
}
export interface RuleWithNoVueUndeclaredPropertiesOptions {
	level: RulePlainConfiguration;
	options?: NoVueUndeclaredPropertiesOptions;
}
export interface RuleWithNoVueUndeclaredSlotsOptions {
	level: RulePlainConfiguration;
	options?: NoVueUndeclaredSlotsOptions;
}
export interface RuleWithNoVueUnusedEmitDeclarationsOptions {
	level: RulePlainConfiguration;
	options?: NoVueUnusedEmitDeclarationsOptions;
}
export interface RuleWithNoVueUnusedRefsOptions {
	level: RulePlainConfiguration;
	options?: NoVueUnusedRefsOptions;
}
export interface RuleWithNoVueUselessTemplateAttributesOptions {
	level: RulePlainConfiguration;
	options?: NoVueUselessTemplateAttributesOptions;
}
export interface RuleWithNoVueUselessVBindOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoVueUselessVBindOptions;
}
export interface RuleWithNoVueVForTemplateKeyOnChildOptions {
	level: RulePlainConfiguration;
	options?: NoVueVForTemplateKeyOnChildOptions;
}
export interface RuleWithNoVueVHtmlOptions {
	level: RulePlainConfiguration;
	options?: NoVueVHtmlOptions;
}
export interface RuleWithNoVueVTextOptions {
	level: RulePlainConfiguration;
	options?: NoVueVTextOptions;
}
export interface RuleWithNoVueVTextVHtmlOnComponentOptions {
	level: RulePlainConfiguration;
	options?: NoVueVTextVHtmlOnComponentOptions;
}
export interface RuleWithNoVueWatchAfterAwaitOptions {
	level: RulePlainConfiguration;
	options?: NoVueWatchAfterAwaitOptions;
}
export interface RuleWithNoXorAsExponentiationOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoXorAsExponentiationOptions;
}
export interface RuleWithNoYamlBooleanKeysOptions {
	level: RulePlainConfiguration;
	options?: NoYamlBooleanKeysOptions;
}
export interface RuleWithNoYamlEmptyMapKeysOptions {
	level: RulePlainConfiguration;
	options?: NoYamlEmptyMapKeysOptions;
}
export interface RuleWithNoYamlEmptyMapValuesOptions {
	level: RulePlainConfiguration;
	options?: NoYamlEmptyMapValuesOptions;
}
export interface RuleWithNoYamlEmptySequenceEntriesOptions {
	level: RulePlainConfiguration;
	options?: NoYamlEmptySequenceEntriesOptions;
}
export interface RuleWithNoZeroFractionsOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoZeroFractionsOptions;
}
export interface RuleWithNoZeroLengthUnitOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoZeroLengthUnitOptions;
}
export interface RuleWithUseAccessorPairsOptions {
	level: RulePlainConfiguration;
	options?: UseAccessorPairsOptions;
}
export interface RuleWithUseAstroClientOnlyDirectiveValueOptions {
	level: RulePlainConfiguration;
	options?: UseAstroClientOnlyDirectiveValueOptions;
}
export interface RuleWithUseAsyncPromiseFunctionOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseAsyncPromiseFunctionOptions;
}
export interface RuleWithUseAtomicUpdatesOptions {
	level: RulePlainConfiguration;
	options?: UseAtomicUpdatesOptions;
}
export interface RuleWithUseAwaitInsteadOfThenOptions {
	level: RulePlainConfiguration;
	options?: UseAwaitInsteadOfThenOptions;
}
export interface RuleWithUseAwaitThenableOptions {
	level: RulePlainConfiguration;
	options?: UseAwaitThenableOptions;
}
export interface RuleWithUseBetterDomTraversingOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseBetterDomTraversingOptions;
}
export interface RuleWithUseBigintLiteralsOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseBigintLiteralsOptions;
}
export interface RuleWithUseBiomeKindSetsOptions {
	level: RulePlainConfiguration;
	options?: UseBiomeKindSetsOptions;
}
export interface RuleWithUseBiomeTopLevelTypesOptions {
	level: RulePlainConfiguration;
	options?: UseBiomeTopLevelTypesOptions;
}
export interface RuleWithUseBlockStatementOverIifeOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseBlockStatementOverIifeOptions;
}
export interface RuleWithUseCalledWithOptions {
	level: RulePlainConfiguration;
	options?: UseCalledWithOptions;
}
export interface RuleWithUseCapitalizedConstructorsOptions {
	level: RulePlainConfiguration;
	options?: UseCapitalizedConstructorsOptions;
}
export interface RuleWithUseCatchErrorNameOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseCatchErrorNameOptions;
}
export interface RuleWithUseConsistentBlockLangOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseConsistentBlockLangOptions;
}
export interface RuleWithUseConsistentBooleanNameOptions {
	level: RulePlainConfiguration;
	options?: UseConsistentBooleanNameOptions;
}
export interface RuleWithUseConsistentBooleanPropsOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseConsistentBooleanPropsOptions;
}
export interface RuleWithUseConsistentDefaultExportStyleOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseConsistentDefaultExportStyleOptions;
}
export interface RuleWithUseConsistentExistenceIndexCheckOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseConsistentExistenceIndexCheckOptions;
}
export interface RuleWithUseConsistentFontWeightNotationOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseConsistentFontWeightNotationOptions;
}
export interface RuleWithUseConsistentFunctionStyleOptions {
	level: RulePlainConfiguration;
	options?: UseConsistentFunctionStyleOptions;
}
export interface RuleWithUseConsistentGenericConstructorsOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseConsistentGenericConstructorsOptions;
}
export interface RuleWithUseConsistentHeadingLevelOptions {
	level: RulePlainConfiguration;
	options?: UseConsistentHeadingLevelOptions;
}
export interface RuleWithUseConsistentIndexedObjectStyleOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseConsistentIndexedObjectStyleOptions;
}
export interface RuleWithUseConsistentJsonFileReadOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseConsistentJsonFileReadOptions;
}
export interface RuleWithUseConsistentLightnessNotationOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseConsistentLightnessNotationOptions;
}
export interface RuleWithUseConsistentObjectKeysOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseConsistentObjectKeysOptions;
}
export interface RuleWithUseConsistentTupleLabelsOptions {
	level: RulePlainConfiguration;
	options?: UseConsistentTupleLabelsOptions;
}
export interface RuleWithUseConsistentUnicodeBomOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseConsistentUnicodeBomOptions;
}
export interface RuleWithUseControlLabelOptions {
	level: RulePlainConfiguration;
	options?: UseControlLabelOptions;
}
export interface RuleWithUseConvexAccessControlOptions {
	level: RulePlainConfiguration;
	options?: UseConvexAccessControlOptions;
}
export interface RuleWithUseConvexArgsValidatorOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseConvexArgsValidatorOptions;
}
export interface RuleWithUseConvexExplicitTableIdsOptions {
	level: RulePlainConfiguration;
	options?: UseConvexExplicitTableIdsOptions;
}
export interface RuleWithUseCustomErrorDefinitionOptions {
	level: RulePlainConfiguration;
	options?: UseCustomErrorDefinitionOptions;
}
export interface RuleWithUseDescribeFunctionTitleOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseDescribeFunctionTitleOptions;
}
export interface RuleWithUseDisposablesOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseDisposablesOptions;
}
export interface RuleWithUseEarlyContinueOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseEarlyContinueOptions;
}
export interface RuleWithUseElseIfOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseElseIfOptions;
}
export interface RuleWithUseExhaustiveSwitchCasesOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseExhaustiveSwitchCasesOptions;
}
export interface RuleWithUseExpectEqualityMatcherOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseExpectEqualityMatcherOptions;
}
export interface RuleWithUseExpectToContainOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseExpectToContainOptions;
}
export interface RuleWithUseExpectToHaveBeenCalledOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseExpectToHaveBeenCalledOptions;
}
export interface RuleWithUseExpectToHaveBeenCalledTimesOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseExpectToHaveBeenCalledTimesOptions;
}
export interface RuleWithUseExpectToHaveLengthOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseExpectToHaveLengthOptions;
}
export interface RuleWithUseExpectToStrictEqualOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseExpectToStrictEqualOptions;
}
export interface RuleWithUseExplicitReturnTypeOptions {
	level: RulePlainConfiguration;
	options?: UseExplicitReturnTypeOptions;
}
export interface RuleWithUseExplicitTypeOptions {
	level: RulePlainConfiguration;
	options?: UseExplicitTypeOptions;
}
export interface RuleWithUseFencedCodeLanguageOptions {
	level: RulePlainConfiguration;
	options?: UseFencedCodeLanguageOptions;
}
export interface RuleWithUseFlatMathMinMaxOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseFlatMathMinMaxOptions;
}
export interface RuleWithUseFormMethodOptions {
	level: RulePlainConfiguration;
	options?: UseFormMethodOptions;
}
export interface RuleWithUseGithubActionsWorkflowJobNameOptions {
	level: RulePlainConfiguration;
	options?: UseGithubActionsWorkflowJobNameOptions;
}
export interface RuleWithUseGithubActionsWorkflowNameOptions {
	level: RulePlainConfiguration;
	options?: UseGithubActionsWorkflowNameOptions;
}
export interface RuleWithUseGithubActionsWorkflowStepNameOptions {
	level: RulePlainConfiguration;
	options?: UseGithubActionsWorkflowStepNameOptions;
}
export interface RuleWithUseGlobalRegexInMatchAllOptions {
	level: RulePlainConfiguration;
	options?: UseGlobalRegexInMatchAllOptions;
}
export interface RuleWithUseGlobalRegexInReplaceAllOptions {
	level: RulePlainConfiguration;
	options?: UseGlobalRegexInReplaceAllOptions;
}
export interface RuleWithUseIncludesOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseIncludesOptions;
}
export interface RuleWithUseIteratorZipOptions {
	level: RulePlainConfiguration;
	options?: UseIteratorZipOptions;
}
export interface RuleWithUseLayeredStylesOptions {
	level: RulePlainConfiguration;
	options?: UseLayeredStylesOptions;
}
export interface RuleWithUseLogicalPropertiesOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseLogicalPropertiesOptions;
}
export interface RuleWithUseLowercaseTestTitleOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseLowercaseTestTitleOptions;
}
export interface RuleWithUseMatchingFunctionNameOptions {
	level: RulePlainConfiguration;
	options?: UseMatchingFunctionNameOptions;
}
export interface RuleWithUseMathAbsOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseMathAbsOptions;
}
export interface RuleWithUseMathTruncOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseMathTruncOptions;
}
export interface RuleWithUseModernMathApisOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseModernMathApisOptions;
}
export interface RuleWithUseNamedFunctionOptions {
	level: RulePlainConfiguration;
	options?: UseNamedFunctionOptions;
}
export interface RuleWithUseNamedLayerOptions {
	level: RulePlainConfiguration;
	options?: UseNamedLayerOptions;
}
export interface RuleWithUseNegativeIndexOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseNegativeIndexOptions;
}
export interface RuleWithUseNextScriptForGoogleAnalyticsOptions {
	level: RulePlainConfiguration;
	options?: UseNextScriptForGoogleAnalyticsOptions;
}
export interface RuleWithUseNullishCoalescingOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseNullishCoalescingOptions;
}
export interface RuleWithUseObjectFromEntriesOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseObjectFromEntriesOptions;
}
export interface RuleWithUsePackageJsonCpuOptions {
	level: RulePlainConfiguration;
	options?: UsePackageJsonCpuOptions;
}
export interface RuleWithUsePackageJsonEnginesOptions {
	level: RulePlainConfiguration;
	options?: UsePackageJsonEnginesOptions;
}
export interface RuleWithUsePackageJsonValidCpuOptions {
	level: RulePlainConfiguration;
	options?: UsePackageJsonValidCpuOptions;
}
export interface RuleWithUsePackageJsonValidEnginesOptions {
	level: RulePlainConfiguration;
	options?: UsePackageJsonValidEnginesOptions;
}
export interface RuleWithUsePackageJsonValidLicenseOptions {
	level: RulePlainConfiguration;
	options?: UsePackageJsonValidLicenseOptions;
}
export interface RuleWithUsePackageJsonValidOsOptions {
	level: RulePlainConfiguration;
	options?: UsePackageJsonValidOsOptions;
}
export interface RuleWithUsePlaywrightWebFirstAssertionsOptions {
	level: RulePlainConfiguration;
	options?: UsePlaywrightWebFirstAssertionsOptions;
}
export interface RuleWithUsePromiseParamNamesOptions {
	level: RulePlainConfiguration;
	options?: UsePromiseParamNamesOptions;
}
export interface RuleWithUsePromiseRejectErrorsOptions {
	level: RulePlainConfiguration;
	options?: UsePromiseRejectErrorsOptions;
}
export interface RuleWithUseReactCompilerOptions {
	level: RulePlainConfiguration;
	options?: UseReactCompilerOptions;
}
export interface RuleWithUseReactFunctionComponentDefinitionOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseReactFunctionComponentDefinitionOptions;
}
export interface RuleWithUseReactNamingConventionOptions {
	level: RulePlainConfiguration;
	options?: UseReactNamingConventionOptions;
}
export interface RuleWithUseReactNativeValidPlatformColorsOptions {
	level: RulePlainConfiguration;
	options?: UseReactNativeValidPlatformColorsOptions;
}
export interface RuleWithUseRegexIgnoreCaseOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseRegexIgnoreCaseOptions;
}
export interface RuleWithUseRegexpExecOptions {
	level: RulePlainConfiguration;
	options?: UseRegexpExecOptions;
}
export interface RuleWithUseSetHasOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseSetHasOptions;
}
export interface RuleWithUseSetMethodsOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseSetMethodsOptions;
}
export interface RuleWithUseSetSizeOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseSetSizeOptions;
}
export interface RuleWithUseSimplifiedBooleanReturnOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseSimplifiedBooleanReturnOptions;
}
export interface RuleWithUseSingleTopLevelHeadingOptions {
	level: RulePlainConfiguration;
	options?: UseSingleTopLevelHeadingOptions;
}
export interface RuleWithUseSpyOnOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseSpyOnOptions;
}
export interface RuleWithUseStrictBooleanExpressionsOptions {
	level: RulePlainConfiguration;
	options?: UseStrictBooleanExpressionsOptions;
}
export interface RuleWithUseStringStartsEndsWithOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseStringStartsEndsWithOptions;
}
export interface RuleWithUseSvelteEventDispatcherTypesOptions {
	level: RulePlainConfiguration;
	options?: UseSvelteEventDispatcherTypesOptions;
}
export interface RuleWithUseSvelteKitResolveOptions {
	level: RulePlainConfiguration;
	options?: UseSvelteKitResolveOptions;
}
export interface RuleWithUseSvelteKitRuneImportsOptions {
	level: RulePlainConfiguration;
	options?: UseSvelteKitRuneImportsOptions;
}
export interface RuleWithUseSvelteReactiveClassesOptions {
	level: RulePlainConfiguration;
	options?: UseSvelteReactiveClassesOptions;
}
export interface RuleWithUseSvelteRequireEachKeyOptions {
	level: RulePlainConfiguration;
	options?: UseSvelteRequireEachKeyOptions;
}
export interface RuleWithUseSvelteShorthandDirectiveOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseSvelteShorthandDirectiveOptions;
}
export interface RuleWithUseSvelteStoreInitialValueOptions {
	level: RulePlainConfiguration;
	options?: UseSvelteStoreInitialValueOptions;
}
export interface RuleWithUseSvgViewBoxOptions {
	level: RulePlainConfiguration;
	options?: UseSvgViewBoxOptions;
}
export interface RuleWithUseTailwindShorthandClassesOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseTailwindShorthandClassesOptions;
}
export interface RuleWithUseTailwindSortedClassesOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseTailwindSortedClassesOptions;
}
export interface RuleWithUseTailwindStaticClassStringsOptions {
	level: RulePlainConfiguration;
	options?: UseTailwindStaticClassStringsOptions;
}
export interface RuleWithUseTailwindVariablesShorthandOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseTailwindVariablesShorthandOptions;
}
export interface RuleWithUseTanstackQueryExhaustiveDependenciesOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseTanstackQueryExhaustiveDependenciesOptions;
}
export interface RuleWithUseTanstackQueryInfiniteQueryPropertyOrderOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseTanstackQueryInfiniteQueryPropertyOrderOptions;
}
export interface RuleWithUseTanstackQueryMutationPropertyOrderOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseTanstackQueryMutationPropertyOrderOptions;
}
export interface RuleWithUseTanstackQueryQueryOptionsOptions {
	level: RulePlainConfiguration;
	options?: UseTanstackQueryQueryOptionsOptions;
}
export interface RuleWithUseTanstackQueryStableQueryClientOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseTanstackQueryStableQueryClientOptions;
}
export interface RuleWithUseTopLevelDescribeOptions {
	level: RulePlainConfiguration;
	options?: UseTopLevelDescribeOptions;
}
export interface RuleWithUseTopLevelHeadingOptions {
	level: RulePlainConfiguration;
	options?: UseTopLevelHeadingOptions;
}
export interface RuleWithUseTopLevelRequireOptions {
	level: RulePlainConfiguration;
	options?: UseTopLevelRequireOptions;
}
export interface RuleWithUseUnaryMinusOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseUnaryMinusOptions;
}
export interface RuleWithUseValidCharacterComparisonOptions {
	level: RulePlainConfiguration;
	options?: UseValidCharacterComparisonOptions;
}
export interface RuleWithUseValidNamespaceImportsOptions {
	level: RulePlainConfiguration;
	options?: UseValidNamespaceImportsOptions;
}
export interface RuleWithUseValidTestTitleOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseValidTestTitleOptions;
}
export interface RuleWithUseVueBaseImportOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseVueBaseImportOptions;
}
export interface RuleWithUseVueBlockOrderOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseVueBlockOrderOptions;
}
export interface RuleWithUseVueBooleanPropTypeFirstOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseVueBooleanPropTypeFirstOptions;
}
export interface RuleWithUseVueComponentIsOptions {
	level: RulePlainConfiguration;
	options?: UseVueComponentIsOptions;
}
export interface RuleWithUseVueComputedPropertyReturnOptions {
	level: RulePlainConfiguration;
	options?: UseVueComputedPropertyReturnOptions;
}
export interface RuleWithUseVueConsistentBooleanPropStyleOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseVueConsistentBooleanPropStyleOptions;
}
export interface RuleWithUseVueConsistentDefineEmitsDeclarationOptions {
	level: RulePlainConfiguration;
	options?: UseVueConsistentDefineEmitsDeclarationOptions;
}
export interface RuleWithUseVueConsistentEventHyphenationOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseVueConsistentEventHyphenationOptions;
}
export interface RuleWithUseVueConsistentPropNameCasingOptions {
	level: RulePlainConfiguration;
	options?: UseVueConsistentPropNameCasingOptions;
}
export interface RuleWithUseVueConsistentVForDelimiterOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseVueConsistentVForDelimiterOptions;
}
export interface RuleWithUseVueConsistentVOnHandlerStyleOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseVueConsistentVOnHandlerStyleOptions;
}
export interface RuleWithUseVueConsistentVSlotStyleOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseVueConsistentVSlotStyleOptions;
}
export interface RuleWithUseVueDefaultExportOptions {
	level: RulePlainConfiguration;
	options?: UseVueDefaultExportOptions;
}
export interface RuleWithUseVueDefaultPropOptions {
	level: RulePlainConfiguration;
	options?: UseVueDefaultPropOptions;
}
export interface RuleWithUseVueDefineOptionsOptions {
	level: RulePlainConfiguration;
	options?: UseVueDefineOptionsOptions;
}
export interface RuleWithUseVueDefinePropsDestructuringOptions {
	level: RulePlainConfiguration;
	options?: UseVueDefinePropsDestructuringOptions;
}
export interface RuleWithUseVueEmitValidatorOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseVueEmitValidatorOptions;
}
export interface RuleWithUseVueEmitsValidatorReturnOptions {
	level: RulePlainConfiguration;
	options?: UseVueEmitsValidatorReturnOptions;
}
export interface RuleWithUseVueExposeOptions {
	level: RulePlainConfiguration;
	options?: UseVueExposeOptions;
}
export interface RuleWithUseVueMacroVariableNameOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseVueMacroVariableNameOptions;
}
export interface RuleWithUseVueMatchingComponentFileNameOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseVueMatchingComponentFileNameOptions;
}
export interface RuleWithUseVueOneComponentPerFileOptions {
	level: RulePlainConfiguration;
	options?: UseVueOneComponentPerFileOptions;
}
export interface RuleWithUseVuePropTypeConstructorOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseVuePropTypeConstructorOptions;
}
export interface RuleWithUseVueRegisteredComponentNameCasingOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseVueRegisteredComponentNameCasingOptions;
}
export interface RuleWithUseVueRenderReturnOptions {
	level: RulePlainConfiguration;
	options?: UseVueRenderReturnOptions;
}
export interface RuleWithUseVueSeparateStaticClassOptions {
	level: RulePlainConfiguration;
	options?: UseVueSeparateStaticClassOptions;
}
export interface RuleWithUseVueSingleEventPayloadOptions {
	level: RulePlainConfiguration;
	options?: UseVueSingleEventPayloadOptions;
}
export interface RuleWithUseVueSlotNameCasingOptions {
	level: RulePlainConfiguration;
	options?: UseVueSlotNameCasingOptions;
}
export interface RuleWithUseVueSlotsAsFunctionsOptions {
	level: RulePlainConfiguration;
	options?: UseVueSlotsAsFunctionsOptions;
}
export interface RuleWithUseVueTemplateRefOptions {
	level: RulePlainConfiguration;
	options?: UseVueTemplateRefOptions;
}
export interface RuleWithUseVueToggleInsideTransitionOptions {
	level: RulePlainConfiguration;
	options?: UseVueToggleInsideTransitionOptions;
}
export interface RuleWithUseVueTypedObjectPropsOptions {
	level: RulePlainConfiguration;
	options?: UseVueTypedObjectPropsOptions;
}
export interface RuleWithUseVueTypedPropsOptions {
	level: RulePlainConfiguration;
	options?: UseVueTypedPropsOptions;
}
export interface RuleWithUseVueTypedRefOptions {
	level: RulePlainConfiguration;
	options?: UseVueTypedRefOptions;
}
export interface RuleWithUseVueVModelOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseVueVModelOptions;
}
export interface RuleWithUseVueVOnExactOptions {
	level: RulePlainConfiguration;
	options?: UseVueVOnExactOptions;
}
export interface RuleWithUseVueValidAttributeNameOptions {
	level: RulePlainConfiguration;
	options?: UseVueValidAttributeNameOptions;
}
export interface RuleWithUseVueValidDefaultPropOptions {
	level: RulePlainConfiguration;
	options?: UseVueValidDefaultPropOptions;
}
export interface RuleWithUseVueValidDefineEmitsOptions {
	level: RulePlainConfiguration;
	options?: UseVueValidDefineEmitsOptions;
}
export interface RuleWithUseVueValidDefineOptionsOptions {
	level: RulePlainConfiguration;
	options?: UseVueValidDefineOptionsOptions;
}
export interface RuleWithUseVueValidDefinePropsOptions {
	level: RulePlainConfiguration;
	options?: UseVueValidDefinePropsOptions;
}
export interface RuleWithUseVueValidNextTickOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseVueValidNextTickOptions;
}
export interface RuleWithUseVueValidVIsOptions {
	level: RulePlainConfiguration;
	options?: UseVueValidVIsOptions;
}
export interface RuleWithUseVueValidVMemoOptions {
	level: RulePlainConfiguration;
	options?: UseVueValidVMemoOptions;
}
export interface RuleWithUseVueValidVModelOptions {
	level: RulePlainConfiguration;
	options?: UseVueValidVModelOptions;
}
export interface RuleWithUseVueValidVShowOptions {
	level: RulePlainConfiguration;
	options?: UseVueValidVShowOptions;
}
export interface RuleWithUseVueValidVSlotOptions {
	level: RulePlainConfiguration;
	options?: UseVueValidVSlotOptions;
}
export interface RuleWithUseWhileLoopConditionOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseWhileLoopConditionOptions;
}
export interface RuleWithNoAccumulatingSpreadOptions {
	level: RulePlainConfiguration;
	options?: NoAccumulatingSpreadOptions;
}
export interface RuleWithNoAwaitInLoopsOptions {
	level: RulePlainConfiguration;
	options?: NoAwaitInLoopsOptions;
}
export interface RuleWithNoBarrelFileOptions {
	level: RulePlainConfiguration;
	options?: NoBarrelFileOptions;
}
export interface RuleWithNoDeleteOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoDeleteOptions;
}
export interface RuleWithNoDynamicNamespaceImportAccessOptions {
	level: RulePlainConfiguration;
	options?: NoDynamicNamespaceImportAccessOptions;
}
export interface RuleWithNoImgElementOptions {
	level: RulePlainConfiguration;
	options?: NoImgElementOptions;
}
export interface RuleWithNoJsxPropsBindOptions {
	level: RulePlainConfiguration;
	options?: NoJsxPropsBindOptions;
}
export interface RuleWithNoNamespaceImportOptions {
	level: RulePlainConfiguration;
	options?: NoNamespaceImportOptions;
}
export interface RuleWithNoReExportAllOptions {
	level: RulePlainConfiguration;
	options?: NoReExportAllOptions;
}
export interface RuleWithNoSyncScriptsOptions {
	level: RulePlainConfiguration;
	options?: NoSyncScriptsOptions;
}
export interface RuleWithNoUnwantedPolyfillioOptions {
	level: RulePlainConfiguration;
	options?: NoUnwantedPolyfillioOptions;
}
export interface RuleWithUseDomNodeTextContentOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseDomNodeTextContentOptions;
}
export interface RuleWithUseGoogleFontPreconnectOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseGoogleFontPreconnectOptions;
}
export interface RuleWithUseSolidForComponentOptions {
	level: RulePlainConfiguration;
	options?: UseSolidForComponentOptions;
}
export interface RuleWithUseTopLevelRegexOptions {
	level: RulePlainConfiguration;
	options?: UseTopLevelRegexOptions;
}
export interface RuleWithUseVueVaporOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseVueVaporOptions;
}
export interface RuleWithNoBlankTargetOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoBlankTargetOptions;
}
export interface RuleWithNoDangerouslySetInnerHtmlOptions {
	level: RulePlainConfiguration;
	options?: NoDangerouslySetInnerHtmlOptions;
}
export interface RuleWithNoDangerouslySetInnerHtmlWithChildrenOptions {
	level: RulePlainConfiguration;
	options?: NoDangerouslySetInnerHtmlWithChildrenOptions;
}
export interface RuleWithNoGlobalEvalOptions {
	level: RulePlainConfiguration;
	options?: NoGlobalEvalOptions;
}
export interface RuleWithNoScriptUrlOptions {
	level: RulePlainConfiguration;
	options?: NoScriptUrlOptions;
}
export interface RuleWithNoSecretsOptions {
	level: RulePlainConfiguration;
	options?: NoSecretsOptions;
}
export interface RuleWithUseIframeSandboxOptions {
	level: RulePlainConfiguration;
	options?: UseIframeSandboxOptions;
}
export interface RuleWithNoCommonJsOptions {
	level: RulePlainConfiguration;
	options?: NoCommonJsOptions;
}
export interface RuleWithNoContinueOptions {
	level: RulePlainConfiguration;
	options?: NoContinueOptions;
}
export interface RuleWithNoDefaultExportOptions {
	level: RulePlainConfiguration;
	options?: NoDefaultExportOptions;
}
export interface RuleWithNoDescendingSpecificityOptions {
	level: RulePlainConfiguration;
	options?: NoDescendingSpecificityOptions;
}
export interface RuleWithNoDoneCallbackOptions {
	level: RulePlainConfiguration;
	options?: NoDoneCallbackOptions;
}
export interface RuleWithNoEnumOptions {
	level: RulePlainConfiguration;
	options?: NoEnumOptions;
}
export interface RuleWithNoExcessiveClassesPerFileOptions {
	level: RulePlainConfiguration;
	options?: NoExcessiveClassesPerFileOptions;
}
export interface RuleWithNoExcessiveLinesPerFileOptions {
	level: RulePlainConfiguration;
	options?: NoExcessiveLinesPerFileOptions;
}
export interface RuleWithNoExportedImportsOptions {
	level: RulePlainConfiguration;
	options?: NoExportedImportsOptions;
}
export interface RuleWithNoHeadElementOptions {
	level: RulePlainConfiguration;
	options?: NoHeadElementOptions;
}
export interface RuleWithNoHexColorsOptions {
	level: RulePlainConfiguration;
	options?: NoHexColorsOptions;
}
export interface RuleWithNoImplicitBooleanOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoImplicitBooleanOptions;
}
export interface RuleWithNoIncrementDecrementOptions {
	level: RulePlainConfiguration;
	options?: NoIncrementDecrementOptions;
}
export interface RuleWithNoInferrableTypesOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoInferrableTypesOptions;
}
export interface RuleWithNoInlineStylesOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoInlineStylesOptions;
}
export interface RuleWithNoJsxLiteralsOptions {
	level: RulePlainConfiguration;
	options?: NoJsxLiteralsOptions;
}
export interface RuleWithNoMagicNumbersOptions {
	level: RulePlainConfiguration;
	options?: NoMagicNumbersOptions;
}
export interface RuleWithNoMultiAssignOptions {
	level: RulePlainConfiguration;
	options?: NoMultiAssignOptions;
}
export interface RuleWithNoMultilineStringOptions {
	level: RulePlainConfiguration;
	options?: NoMultilineStringOptions;
}
export interface RuleWithNoNamespaceOptions {
	level: RulePlainConfiguration;
	options?: NoNamespaceOptions;
}
export interface RuleWithNoNegationElseOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoNegationElseOptions;
}
export interface RuleWithNoNestedTernaryOptions {
	level: RulePlainConfiguration;
	options?: NoNestedTernaryOptions;
}
export interface RuleWithNoNonNullAssertionOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoNonNullAssertionOptions;
}
export interface RuleWithNoParameterAssignOptions {
	level: RulePlainConfiguration;
	options?: NoParameterAssignOptions;
}
export interface RuleWithNoParameterPropertiesOptions {
	level: RulePlainConfiguration;
	options?: NoParameterPropertiesOptions;
}
export interface RuleWithNoPlaywrightElementHandleOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoPlaywrightElementHandleOptions;
}
export interface RuleWithNoPlaywrightEvalOptions {
	level: RulePlainConfiguration;
	options?: NoPlaywrightEvalOptions;
}
export interface RuleWithNoPlaywrightWaitForSelectorOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoPlaywrightWaitForSelectorOptions;
}
export interface RuleWithNoProcessEnvOptions {
	level: RulePlainConfiguration;
	options?: NoProcessEnvOptions;
}
export interface RuleWithNoReactNativeLiteralColorsOptions {
	level: RulePlainConfiguration;
	options?: NoReactNativeLiteralColorsOptions;
}
export interface RuleWithNoRestrictedGlobalsOptions {
	level: RulePlainConfiguration;
	options?: NoRestrictedGlobalsOptions;
}
export interface RuleWithNoRestrictedImportsOptions {
	level: RulePlainConfiguration;
	options?: NoRestrictedImportsOptions;
}
export interface RuleWithNoRestrictedTypesOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoRestrictedTypesOptions;
}
export interface RuleWithNoRootTypeOptions {
	level: RulePlainConfiguration;
	options?: NoRootTypeOptions;
}
export interface RuleWithNoShoutyConstantsOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoShoutyConstantsOptions;
}
export interface RuleWithNoSubstrOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoSubstrOptions;
}
export interface RuleWithNoTernaryOptions {
	level: RulePlainConfiguration;
	options?: NoTernaryOptions;
}
export interface RuleWithNoTopLevelLiteralsOptions {
	level: RulePlainConfiguration;
	options?: NoTopLevelLiteralsOptions;
}
export interface RuleWithNoUnusedTemplateLiteralOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoUnusedTemplateLiteralOptions;
}
export interface RuleWithNoUselessElseOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoUselessElseOptions;
}
export interface RuleWithNoValueAtRuleOptions {
	level: RulePlainConfiguration;
	options?: NoValueAtRuleOptions;
}
export interface RuleWithNoVueOptionsApiOptions {
	level: RulePlainConfiguration;
	options?: NoVueOptionsApiOptions;
}
export interface RuleWithNoYodaExpressionOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoYodaExpressionOptions;
}
export interface RuleWithUseArrayLiteralsOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseArrayLiteralsOptions;
}
export interface RuleWithUseAsConstAssertionOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseAsConstAssertionOptions;
}
export interface RuleWithUseAtIndexOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseAtIndexOptions;
}
export interface RuleWithUseBlockStatementsOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseBlockStatementsOptions;
}
export interface RuleWithUseCollapsedElseIfOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseCollapsedElseIfOptions;
}
export interface RuleWithUseCollapsedIfOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseCollapsedIfOptions;
}
export interface RuleWithUseComponentExportOnlyModulesOptions {
	level: RulePlainConfiguration;
	options?: UseComponentExportOnlyModulesOptions;
}
export interface RuleWithUseConsistentArrayTypeOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseConsistentArrayTypeOptions;
}
export interface RuleWithUseConsistentArrowReturnOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseConsistentArrowReturnOptions;
}
export interface RuleWithUseConsistentBuiltinInstantiationOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseConsistentBuiltinInstantiationOptions;
}
export interface RuleWithUseConsistentCurlyBracesOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseConsistentCurlyBracesOptions;
}
export interface RuleWithUseConsistentEnumValueTypeOptions {
	level: RulePlainConfiguration;
	options?: UseConsistentEnumValueTypeOptions;
}
export interface RuleWithUseConsistentGraphqlDescriptionsOptions {
	level: RulePlainConfiguration;
	options?: UseConsistentGraphqlDescriptionsOptions;
}
export interface RuleWithUseConsistentMemberAccessibilityOptions {
	level: RulePlainConfiguration;
	options?: UseConsistentMemberAccessibilityOptions;
}
export interface RuleWithUseConsistentMethodSignaturesOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseConsistentMethodSignaturesOptions;
}
export interface RuleWithUseConsistentObjectDefinitionsOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseConsistentObjectDefinitionsOptions;
}
export interface RuleWithUseConsistentTestItOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseConsistentTestItOptions;
}
export interface RuleWithUseConsistentTypeDefinitionsOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseConsistentTypeDefinitionsOptions;
}
export interface RuleWithUseConstOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseConstOptions;
}
export interface RuleWithUseDefaultParameterLastOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseDefaultParameterLastOptions;
}
export interface RuleWithUseDefaultSwitchClauseOptions {
	level: RulePlainConfiguration;
	options?: UseDefaultSwitchClauseOptions;
}
export interface RuleWithUseDeprecatedReasonOptions {
	level: RulePlainConfiguration;
	options?: UseDeprecatedReasonOptions;
}
export interface RuleWithUseDestructuringOptions {
	level: RulePlainConfiguration;
	options?: UseDestructuringOptions;
}
export interface RuleWithUseDomQuerySelectorOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseDomQuerySelectorOptions;
}
export interface RuleWithUseEnumInitializersOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseEnumInitializersOptions;
}
export interface RuleWithUseErrorCauseOptions {
	level: RulePlainConfiguration;
	options?: UseErrorCauseOptions;
}
export interface RuleWithUseExplicitLengthCheckOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseExplicitLengthCheckOptions;
}
export interface RuleWithUseExponentiationOperatorOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseExponentiationOperatorOptions;
}
export interface RuleWithUseExportTypeOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseExportTypeOptions;
}
export interface RuleWithUseExportsLastOptions {
	level: RulePlainConfiguration;
	options?: UseExportsLastOptions;
}
export interface RuleWithUseFilenamingConventionOptions {
	level: RulePlainConfiguration;
	options?: UseFilenamingConventionOptions;
}
export interface RuleWithUseForOfOptions {
	level: RulePlainConfiguration;
	options?: UseForOfOptions;
}
export interface RuleWithUseFragmentSyntaxOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseFragmentSyntaxOptions;
}
export interface RuleWithUseGlobalThisOptions {
	level: RulePlainConfiguration;
	options?: UseGlobalThisOptions;
}
export interface RuleWithUseGraphqlNamingConventionOptions {
	level: RulePlainConfiguration;
	options?: UseGraphqlNamingConventionOptions;
}
export interface RuleWithUseGroupedAccessorPairsOptions {
	level: RulePlainConfiguration;
	options?: UseGroupedAccessorPairsOptions;
}
export interface RuleWithUseImportTypeOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseImportTypeOptions;
}
export interface RuleWithUseImportsFirstOptions {
	level: RulePlainConfiguration;
	options?: UseImportsFirstOptions;
}
export interface RuleWithUseInputNameOptions {
	level: RulePlainConfiguration;
	options?: UseInputNameOptions;
}
export interface RuleWithUseLiteralEnumMembersOptions {
	level: RulePlainConfiguration;
	options?: UseLiteralEnumMembersOptions;
}
export interface RuleWithUseLoneExecutableDefinitionOptions {
	level: RulePlainConfiguration;
	options?: UseLoneExecutableDefinitionOptions;
}
export interface RuleWithUseNamedCaptureGroupOptions {
	level: RulePlainConfiguration;
	options?: UseNamedCaptureGroupOptions;
}
export interface RuleWithUseNamingConventionOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseNamingConventionOptions;
}
export interface RuleWithUseNodeAssertStrictOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseNodeAssertStrictOptions;
}
export interface RuleWithUseNodejsImportProtocolOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseNodejsImportProtocolOptions;
}
export interface RuleWithUseNumberNamespaceOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseNumberNamespaceOptions;
}
export interface RuleWithUseNumericSeparatorsOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseNumericSeparatorsOptions;
}
export interface RuleWithUseObjectSpreadOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseObjectSpreadOptions;
}
export interface RuleWithUseReactFunctionComponentsOptions {
	level: RulePlainConfiguration;
	options?: UseReactFunctionComponentsOptions;
}
export interface RuleWithUseReadonlyClassPropertiesOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseReadonlyClassPropertiesOptions;
}
export interface RuleWithUseReduceTypeParameterOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseReduceTypeParameterOptions;
}
export interface RuleWithUseSelfClosingElementsOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseSelfClosingElementsOptions;
}
export interface RuleWithUseShorthandAssignOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseShorthandAssignOptions;
}
export interface RuleWithUseShorthandFunctionTypeOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseShorthandFunctionTypeOptions;
}
export interface RuleWithUseSingleVarDeclaratorOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseSingleVarDeclaratorOptions;
}
export interface RuleWithUseSpreadOverApplyOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseSpreadOverApplyOptions;
}
export interface RuleWithUseSymbolDescriptionOptions {
	level: RulePlainConfiguration;
	options?: UseSymbolDescriptionOptions;
}
export interface RuleWithUseTemplateOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseTemplateOptions;
}
export interface RuleWithUseTestHooksInOrderOptions {
	level: RulePlainConfiguration;
	options?: UseTestHooksInOrderOptions;
}
export interface RuleWithUseTestHooksOnTopOptions {
	level: RulePlainConfiguration;
	options?: UseTestHooksOnTopOptions;
}
export interface RuleWithUseThisInClassMethodsOptions {
	level: RulePlainConfiguration;
	options?: UseThisInClassMethodsOptions;
}
export interface RuleWithUseThrowNewErrorOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseThrowNewErrorOptions;
}
export interface RuleWithUseThrowOnlyErrorOptions {
	level: RulePlainConfiguration;
	options?: UseThrowOnlyErrorOptions;
}
export interface RuleWithUseTrimStartEndOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseTrimStartEndOptions;
}
export interface RuleWithUseUnicodeRegexOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseUnicodeRegexOptions;
}
export interface RuleWithUseUnifiedTypeSignaturesOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseUnifiedTypeSignaturesOptions;
}
export interface RuleWithUseVarsOnTopOptions {
	level: RulePlainConfiguration;
	options?: UseVarsOnTopOptions;
}
export interface RuleWithUseVueConsistentDefinePropsDeclarationOptions {
	level: RulePlainConfiguration;
	options?: UseVueConsistentDefinePropsDeclarationOptions;
}
export interface RuleWithUseVueConsistentVBindStyleOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseVueConsistentVBindStyleOptions;
}
export interface RuleWithUseVueConsistentVOnStyleOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseVueConsistentVOnStyleOptions;
}
export interface RuleWithUseVueDefineMacrosOrderOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseVueDefineMacrosOrderOptions;
}
export interface RuleWithUseVueHyphenatedAttributesOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseVueHyphenatedAttributesOptions;
}
export interface RuleWithUseVueMultiWordComponentNamesOptions {
	level: RulePlainConfiguration;
	options?: UseVueMultiWordComponentNamesOptions;
}
export interface RuleWithUseVueNextTickPromiseOptions {
	level: RulePlainConfiguration;
	options?: UseVueNextTickPromiseOptions;
}
export interface RuleWithNoAlertOptions {
	level: RulePlainConfiguration;
	options?: NoAlertOptions;
}
export interface RuleWithNoApproximativeNumericConstantOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoApproximativeNumericConstantOptions;
}
export interface RuleWithNoArrayIndexKeyOptions {
	level: RulePlainConfiguration;
	options?: NoArrayIndexKeyOptions;
}
export interface RuleWithNoAssignInExpressionsOptions {
	level: RulePlainConfiguration;
	options?: NoAssignInExpressionsOptions;
}
export interface RuleWithNoAsyncPromiseExecutorOptions {
	level: RulePlainConfiguration;
	options?: NoAsyncPromiseExecutorOptions;
}
export interface RuleWithNoBiomeFirstExceptionOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoBiomeFirstExceptionOptions;
}
export interface RuleWithNoBitwiseOperatorsOptions {
	level: RulePlainConfiguration;
	options?: NoBitwiseOperatorsOptions;
}
export interface RuleWithNoCatchAssignOptions {
	level: RulePlainConfiguration;
	options?: NoCatchAssignOptions;
}
export interface RuleWithNoClassAssignOptions {
	level: RulePlainConfiguration;
	options?: NoClassAssignOptions;
}
export interface RuleWithNoCommentTextOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoCommentTextOptions;
}
export interface RuleWithNoCompareNegZeroOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoCompareNegZeroOptions;
}
export interface RuleWithNoConditionalExpectOptions {
	level: RulePlainConfiguration;
	options?: NoConditionalExpectOptions;
}
export interface RuleWithNoConfusingLabelsOptions {
	level: RulePlainConfiguration;
	options?: NoConfusingLabelsOptions;
}
export interface RuleWithNoConfusingVoidTypeOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoConfusingVoidTypeOptions;
}
export interface RuleWithNoConsoleOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoConsoleOptions;
}
export interface RuleWithNoConstEnumOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoConstEnumOptions;
}
export interface RuleWithNoConstantBinaryExpressionsOptions {
	level: RulePlainConfiguration;
	options?: NoConstantBinaryExpressionsOptions;
}
export interface RuleWithNoControlCharactersInRegexOptions {
	level: RulePlainConfiguration;
	options?: NoControlCharactersInRegexOptions;
}
export interface RuleWithNoDebuggerOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoDebuggerOptions;
}
export interface RuleWithNoDeprecatedImportsOptions {
	level: RulePlainConfiguration;
	options?: NoDeprecatedImportsOptions;
}
export interface RuleWithNoDeprecatedMediaTypeOptions {
	level: RulePlainConfiguration;
	options?: NoDeprecatedMediaTypeOptions;
}
export interface RuleWithNoDocumentCookieOptions {
	level: RulePlainConfiguration;
	options?: NoDocumentCookieOptions;
}
export interface RuleWithNoDocumentImportInPageOptions {
	level: RulePlainConfiguration;
	options?: NoDocumentImportInPageOptions;
}
export interface RuleWithNoDoubleEqualsOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoDoubleEqualsOptions;
}
export interface RuleWithNoDrizzleDeleteWithoutWhereOptions {
	level: RulePlainConfiguration;
	options?: NoDrizzleDeleteWithoutWhereOptions;
}
export interface RuleWithNoDrizzleUpdateWithoutWhereOptions {
	level: RulePlainConfiguration;
	options?: NoDrizzleUpdateWithoutWhereOptions;
}
export interface RuleWithNoDuplicateAtImportRulesOptions {
	level: RulePlainConfiguration;
	options?: NoDuplicateAtImportRulesOptions;
}
export interface RuleWithNoDuplicateCaseOptions {
	level: RulePlainConfiguration;
	options?: NoDuplicateCaseOptions;
}
export interface RuleWithNoDuplicateClassMembersOptions {
	level: RulePlainConfiguration;
	options?: NoDuplicateClassMembersOptions;
}
export interface RuleWithNoDuplicateCustomPropertiesOptions {
	level: RulePlainConfiguration;
	options?: NoDuplicateCustomPropertiesOptions;
}
export interface RuleWithNoDuplicateDependenciesOptions {
	level: RulePlainConfiguration;
	options?: NoDuplicateDependenciesOptions;
}
export interface RuleWithNoDuplicateElseIfOptions {
	level: RulePlainConfiguration;
	options?: NoDuplicateElseIfOptions;
}
export interface RuleWithNoDuplicateEnumValuesOptions {
	level: RulePlainConfiguration;
	options?: NoDuplicateEnumValuesOptions;
}
export interface RuleWithNoDuplicateFieldsOptions {
	level: RulePlainConfiguration;
	options?: NoDuplicateFieldsOptions;
}
export interface RuleWithNoDuplicateFontNamesOptions {
	level: RulePlainConfiguration;
	options?: NoDuplicateFontNamesOptions;
}
export interface RuleWithNoDuplicateGraphqlOperationNameOptions {
	level: RulePlainConfiguration;
	options?: NoDuplicateGraphqlOperationNameOptions;
}
export interface RuleWithNoDuplicateJsxPropsOptions {
	level: RulePlainConfiguration;
	options?: NoDuplicateJsxPropsOptions;
}
export interface RuleWithNoDuplicateObjectKeysOptions {
	level: RulePlainConfiguration;
	options?: NoDuplicateObjectKeysOptions;
}
export interface RuleWithNoDuplicateParametersOptions {
	level: RulePlainConfiguration;
	options?: NoDuplicateParametersOptions;
}
export interface RuleWithNoDuplicatePropertiesOptions {
	level: RulePlainConfiguration;
	options?: NoDuplicatePropertiesOptions;
}
export interface RuleWithNoDuplicateSelectorsOptions {
	level: RulePlainConfiguration;
	options?: NoDuplicateSelectorsOptions;
}
export interface RuleWithNoDuplicateSelectorsKeyframeBlockOptions {
	level: RulePlainConfiguration;
	options?: NoDuplicateSelectorsKeyframeBlockOptions;
}
export interface RuleWithNoDuplicateTestHooksOptions {
	level: RulePlainConfiguration;
	options?: NoDuplicateTestHooksOptions;
}
export interface RuleWithNoDuplicatedSpreadPropsOptions {
	level: RulePlainConfiguration;
	options?: NoDuplicatedSpreadPropsOptions;
}
export interface RuleWithNoEmptyBlockOptions {
	level: RulePlainConfiguration;
	options?: NoEmptyBlockOptions;
}
export interface RuleWithNoEmptyBlockStatementsOptions {
	level: RulePlainConfiguration;
	options?: NoEmptyBlockStatementsOptions;
}
export interface RuleWithNoEmptyInterfaceOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoEmptyInterfaceOptions;
}
export interface RuleWithNoEmptyObjectKeysOptions {
	level: RulePlainConfiguration;
	options?: NoEmptyObjectKeysOptions;
}
export interface RuleWithNoEmptySourceOptions {
	level: RulePlainConfiguration;
	options?: NoEmptySourceOptions;
}
export interface RuleWithNoEqualsToNullOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoEqualsToNullOptions;
}
export interface RuleWithNoEvolvingTypesOptions {
	level: RulePlainConfiguration;
	options?: NoEvolvingTypesOptions;
}
export interface RuleWithNoExplicitAnyOptions {
	level: RulePlainConfiguration;
	options?: NoExplicitAnyOptions;
}
export interface RuleWithNoExportsInTestOptions {
	level: RulePlainConfiguration;
	options?: NoExportsInTestOptions;
}
export interface RuleWithNoExtraNonNullAssertionOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoExtraNonNullAssertionOptions;
}
export interface RuleWithNoFallthroughSwitchClauseOptions {
	level: RulePlainConfiguration;
	options?: NoFallthroughSwitchClauseOptions;
}
export interface RuleWithNoFocusedTestsOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoFocusedTestsOptions;
}
export interface RuleWithNoForInOptions {
	level: RulePlainConfiguration;
	options?: NoForInOptions;
}
export interface RuleWithNoFunctionAssignOptions {
	level: RulePlainConfiguration;
	options?: NoFunctionAssignOptions;
}
export interface RuleWithNoGlobalAssignOptions {
	level: RulePlainConfiguration;
	options?: NoGlobalAssignOptions;
}
export interface RuleWithNoGlobalIsFiniteOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoGlobalIsFiniteOptions;
}
export interface RuleWithNoGlobalIsNanOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoGlobalIsNanOptions;
}
export interface RuleWithNoHeadImportInDocumentOptions {
	level: RulePlainConfiguration;
	options?: NoHeadImportInDocumentOptions;
}
export interface RuleWithNoIdenticalTestTitleOptions {
	level: RulePlainConfiguration;
	options?: NoIdenticalTestTitleOptions;
}
export interface RuleWithNoImplicitAnyLetOptions {
	level: RulePlainConfiguration;
	options?: NoImplicitAnyLetOptions;
}
export interface RuleWithNoImportAssignOptions {
	level: RulePlainConfiguration;
	options?: NoImportAssignOptions;
}
export interface RuleWithNoImportCyclesOptions {
	level: RulePlainConfiguration;
	options?: NoImportCyclesOptions;
}
export interface RuleWithNoImportantInKeyframeOptions {
	level: RulePlainConfiguration;
	options?: NoImportantInKeyframeOptions;
}
export interface RuleWithNoIrregularWhitespaceOptions {
	level: RulePlainConfiguration;
	options?: NoIrregularWhitespaceOptions;
}
export interface RuleWithNoJsxLeakedDollarOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoJsxLeakedDollarOptions;
}
export interface RuleWithNoLabelVarOptions {
	level: RulePlainConfiguration;
	options?: NoLabelVarOptions;
}
export interface RuleWithNoLeakedRenderOptions {
	level: RulePlainConfiguration;
	options?: NoLeakedRenderOptions;
}
export interface RuleWithNoLoopFuncOptions {
	level: RulePlainConfiguration;
	options?: NoLoopFuncOptions;
}
export interface RuleWithNoMisleadingCharacterClassOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoMisleadingCharacterClassOptions;
}
export interface RuleWithNoMisleadingInstantiatorOptions {
	level: RulePlainConfiguration;
	options?: NoMisleadingInstantiatorOptions;
}
export interface RuleWithNoMisplacedAssertionOptions {
	level: RulePlainConfiguration;
	options?: NoMisplacedAssertionOptions;
}
export interface RuleWithNoMisrefactoredShorthandAssignOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoMisrefactoredShorthandAssignOptions;
}
export interface RuleWithNoNestedPromisesOptions {
	level: RulePlainConfiguration;
	options?: NoNestedPromisesOptions;
}
export interface RuleWithNoNonNullAssertedOptionalChainOptions {
	level: RulePlainConfiguration;
	options?: NoNonNullAssertedOptionalChainOptions;
}
export interface RuleWithNoOctalEscapeOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoOctalEscapeOptions;
}
export interface RuleWithNoParametersOnlyUsedInRecursionOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoParametersOnlyUsedInRecursionOptions;
}
export interface RuleWithNoPlaywrightForceOptionOptions {
	level: RulePlainConfiguration;
	options?: NoPlaywrightForceOptionOptions;
}
export interface RuleWithNoPlaywrightNetworkidleOptions {
	level: RulePlainConfiguration;
	options?: NoPlaywrightNetworkidleOptions;
}
export interface RuleWithNoPlaywrightPagePauseOptions {
	level: RulePlainConfiguration;
	options?: NoPlaywrightPagePauseOptions;
}
export interface RuleWithNoPlaywrightWaitForNavigationOptions {
	level: RulePlainConfiguration;
	options?: NoPlaywrightWaitForNavigationOptions;
}
export interface RuleWithNoPlaywrightWaitForTimeoutOptions {
	level: RulePlainConfiguration;
	options?: NoPlaywrightWaitForTimeoutOptions;
}
export interface RuleWithNoProtoOptions {
	level: RulePlainConfiguration;
	options?: NoProtoOptions;
}
export interface RuleWithNoPrototypeBuiltinsOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoPrototypeBuiltinsOptions;
}
export interface RuleWithNoQuickfixBiomeOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoQuickfixBiomeOptions;
}
export interface RuleWithNoReactForwardRefOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoReactForwardRefOptions;
}
export interface RuleWithNoReactNativeDeepImportsOptions {
	level: RulePlainConfiguration;
	options?: NoReactNativeDeepImportsOptions;
}
export interface RuleWithNoReactSpecificPropsOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoReactSpecificPropsOptions;
}
export interface RuleWithNoReactStringRefsOptions {
	level: RulePlainConfiguration;
	options?: NoReactStringRefsOptions;
}
export interface RuleWithNoRedeclareOptions {
	level: RulePlainConfiguration;
	options?: NoRedeclareOptions;
}
export interface RuleWithNoRedundantUseStrictOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoRedundantUseStrictOptions;
}
export interface RuleWithNoReturnAssignOptions {
	level: RulePlainConfiguration;
	options?: NoReturnAssignOptions;
}
export interface RuleWithNoSelfCompareOptions {
	level: RulePlainConfiguration;
	options?: NoSelfCompareOptions;
}
export interface RuleWithNoShadowOptions {
	level: RulePlainConfiguration;
	options?: NoShadowOptions;
}
export interface RuleWithNoShadowRestrictedNamesOptions {
	level: RulePlainConfiguration;
	options?: NoShadowRestrictedNamesOptions;
}
export interface RuleWithNoShorthandPropertyOverridesOptions {
	level: RulePlainConfiguration;
	options?: NoShorthandPropertyOverridesOptions;
}
export interface RuleWithNoSkippedTestsOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoSkippedTestsOptions;
}
export interface RuleWithNoSparseArrayOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoSparseArrayOptions;
}
export interface RuleWithNoSuspiciousSemicolonInJsxOptions {
	level: RulePlainConfiguration;
	options?: NoSuspiciousSemicolonInJsxOptions;
}
export interface RuleWithNoTemplateCurlyInStringOptions {
	level: RulePlainConfiguration;
	options?: NoTemplateCurlyInStringOptions;
}
export interface RuleWithNoThenPropertyOptions {
	level: RulePlainConfiguration;
	options?: NoThenPropertyOptions;
}
export interface RuleWithNoTsIgnoreOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoTsIgnoreOptions;
}
export interface RuleWithNoUnassignedVariablesOptions {
	level: RulePlainConfiguration;
	options?: NoUnassignedVariablesOptions;
}
export interface RuleWithNoUndeclaredEnvVarsOptions {
	level: RulePlainConfiguration;
	options?: NoUndeclaredEnvVarsOptions;
}
export interface RuleWithNoUnknownAtRulesOptions {
	level: RulePlainConfiguration;
	options?: NoUnknownAtRulesOptions;
}
export interface RuleWithNoUnknownAttributeOptions {
	level: RulePlainConfiguration;
	options?: NoUnknownAttributeOptions;
}
export interface RuleWithNoUnnecessaryConditionsOptions {
	level: RulePlainConfiguration;
	options?: NoUnnecessaryConditionsOptions;
}
export interface RuleWithNoUnsafeDeclarationMergingOptions {
	level: RulePlainConfiguration;
	options?: NoUnsafeDeclarationMergingOptions;
}
export interface RuleWithNoUnsafeNegationOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoUnsafeNegationOptions;
}
export interface RuleWithNoUntrustedLicensesOptions {
	level: RulePlainConfiguration;
	options?: NoUntrustedLicensesOptions;
}
export interface RuleWithNoUnusedExpressionsOptions {
	level: RulePlainConfiguration;
	options?: NoUnusedExpressionsOptions;
}
export interface RuleWithNoUselessEscapeInStringOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoUselessEscapeInStringOptions;
}
export interface RuleWithNoUselessRegexBackrefsOptions {
	level: RulePlainConfiguration;
	options?: NoUselessRegexBackrefsOptions;
}
export interface RuleWithNoVarOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoVarOptions;
}
export interface RuleWithNoVueArrowFuncInWatchOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: NoVueArrowFuncInWatchOptions;
}
export interface RuleWithNoWithOptions {
	level: RulePlainConfiguration;
	options?: NoWithOptions;
}
export interface RuleWithUseAdjacentOverloadSignaturesOptions {
	level: RulePlainConfiguration;
	options?: UseAdjacentOverloadSignaturesOptions;
}
export interface RuleWithUseArraySortCompareOptions {
	level: RulePlainConfiguration;
	options?: UseArraySortCompareOptions;
}
export interface RuleWithUseAwaitOptions {
	level: RulePlainConfiguration;
	options?: UseAwaitOptions;
}
export interface RuleWithUseBaselineOptions {
	level: RulePlainConfiguration;
	options?: UseBaselineOptions;
}
export interface RuleWithUseBiomeIgnoreFolderOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseBiomeIgnoreFolderOptions;
}
export interface RuleWithUseDefaultSwitchClauseLastOptions {
	level: RulePlainConfiguration;
	options?: UseDefaultSwitchClauseLastOptions;
}
export interface RuleWithUseDeprecatedDateOptions {
	level: RulePlainConfiguration;
	options?: UseDeprecatedDateOptions;
}
export interface RuleWithUseErrorMessageOptions {
	level: RulePlainConfiguration;
	options?: UseErrorMessageOptions;
}
export interface RuleWithUseExpectOptions {
	level: RulePlainConfiguration;
	options?: UseExpectOptions;
}
export interface RuleWithUseGetterReturnOptions {
	level: RulePlainConfiguration;
	options?: UseGetterReturnOptions;
}
export interface RuleWithUseGoogleFontDisplayOptions {
	level: RulePlainConfiguration;
	options?: UseGoogleFontDisplayOptions;
}
export interface RuleWithUseGuardForInOptions {
	level: RulePlainConfiguration;
	options?: UseGuardForInOptions;
}
export interface RuleWithUseIsArrayOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseIsArrayOptions;
}
export interface RuleWithUseIterableCallbackReturnOptions {
	level: RulePlainConfiguration;
	options?: UseIterableCallbackReturnOptions;
}
export interface RuleWithUseNamespaceKeywordOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseNamespaceKeywordOptions;
}
export interface RuleWithUseNumberToFixedDigitsArgumentOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseNumberToFixedDigitsArgumentOptions;
}
export interface RuleWithUseRequiredScriptsOptions {
	level: RulePlainConfiguration;
	options?: UseRequiredScriptsOptions;
}
export interface RuleWithUseScopedStylesOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseScopedStylesOptions;
}
export interface RuleWithUseStaticResponseMethodsOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseStaticResponseMethodsOptions;
}
export interface RuleWithUseStrictModeOptions {
	/**
	 * Controls the applicability of the rule's fix. `none` suppresses the fix, while `safe` and `unsafe` reclassify its applicability. This setting does not change the fix itself.
	 */
	fix?: FixKind;
	level: RulePlainConfiguration;
	options?: UseStrictModeOptions;
}
export type ImportGroups = ImportGroup[];
export type SortOrder = "natural" | "lexicographic";
/**
 * Used to identify the kind of code action emitted by a rule
 */
export type FixKind = "none" | "safe" | "unsafe";
export type NoAccessKeyOptions = {};
export interface NoAmbiguousAnchorTextOptions {
	/**
	 * It allows users to modify the strings that can be checked for in the anchor text. Useful for specifying other words in other languages
	 */
	words?: string[];
}
export type NoAriaHiddenOnFocusableOptions = {};
export type NoAriaUnsupportedElementsOptions = {};
export type NoAutofocusOptions = {};
export type NoDistractingElementsOptions = {};
export type NoHeaderScopeOptions = {};
export type NoInteractiveElementToNoninteractiveRoleOptions = {};
export interface NoLabelWithoutControlOptions {
	/**
	 * Array of component names that should be considered the same as an `input` element.
	 */
	inputComponents?: string[];
	/**
	 * Array of attributes that should be treated as the `label` accessible text content.
	 */
	labelAttributes?: string[];
	/**
	 * Array of component names that should be considered the same as a `label` element.
	 */
	labelComponents?: string[];
}
export type NoNoninteractiveElementInteractionsOptions = {};
export type NoNoninteractiveElementToInteractiveRoleOptions = {};
export type NoNoninteractiveTabindexOptions = {};
export type NoPositiveTabindexOptions = {};
export type NoRedundantAltOptions = {};
export interface NoRedundantRolesOptions {
	/**
	 * Array of element names that the rule should ignore.
	 */
	ignoreElements?: string[];
}
export type NoStaticElementInteractionsOptions = {};
export type NoSvgWithoutTitleOptions = {};
export type UseAltTextOptions = {};
export type UseAnchorContentOptions = {};
export type UseAriaActivedescendantWithTabindexOptions = {};
export type UseAriaPropsForRoleOptions = {};
export type UseAriaPropsSupportedByRoleOptions = {};
export type UseButtonTypeOptions = {};
export type UseFocusableInteractiveOptions = {};
export type UseGenericFontNamesOptions = {};
export type UseHeadingContentOptions = {};
export type UseHtmlLangOptions = {};
export type UseIframeTitleOptions = {};
export type UseKeyWithClickEventsOptions = {};
export type UseKeyWithMouseEventsOptions = {};
export type UseMediaCaptionOptions = {};
export type UseSemanticElementsOptions = {};
export type UseValidAnchorOptions = {};
export type UseValidAriaPropsOptions = {};
export interface UseValidAriaRoleOptions {
	/**
	 * It allows specifying a list of roles that might be invalid otherwise
	 */
	allowInvalidRoles?: string[];
	/**
	 * Use this option to ignore non-DOM elements, such as custom components
	 */
	ignoreNonDom?: boolean;
}
export type UseValidAriaValuesOptions = {};
export interface UseValidAutocompleteOptions {
	/**
	 * `input` like custom components that should be checked.
	 */
	inputComponents?: string[];
}
export type UseValidLangOptions = {};
export type NoAdjacentSpacesInRegexOptions = {};
export type NoArgumentsOptions = {};
export type NoBannedTypesOptions = {};
export type NoCommaOperatorOptions = {};
export type NoDivRegexOptions = {};
export type NoEmptyTypeParametersOptions = {};
export interface NoExcessiveCognitiveComplexityOptions {
	/**
	 * The maximum complexity score that we allow. Anything higher is considered excessive.
	 */
	maxAllowedComplexity?: number;
}
export interface NoExcessiveLinesPerFunctionOptions {
	/**
	 * The maximum number of lines allowed in a function body.
	 */
	maxLines?: number;
	/**
	 * When this options is set to `true`, blank lines in the function body are not counted towards the maximum line limit.
	 */
	skipBlankLines?: boolean;
	/**
	 * When this option is set to `true`, Immediately Invoked Function Expressions (IIFEs) are not checked for the maximum line limit.
	 */
	skipIifes?: boolean;
}
export interface NoExcessiveNestedCallbacksOptions {
	/**
	 * Maximum callback nesting depth allowed (default: 5)
	 */
	max?: number;
}
export type NoExcessiveNestedTestSuitesOptions = {};
export interface NoExcessiveSelectorClassesOptions {
	/**
	 * The maximum number of class selectors allowed in a single selector.
	 *
	 * This option is required to enable the rule.
	 * Use `0` to disallow class selectors entirely.
	 */
	maxClasses?: number;
}
export type NoExtraBooleanCastOptions = {};
export type NoFlatMapIdentityOptions = {};
export interface NoForEachOptions {
	/**
	 * A list of variable names allowed for `forEach` calls.
	 */
	allowedIdentifiers?: string[];
}
export interface NoImplicitCoercionsOptions {
	/**
	 * Whether to allow implicitly coercing values to booleans via `!!value`.
	 */
	allowDoubleNegation?: boolean;
}
export type NoImportantStylesOptions = {};
export type NoPlaywrightUselessAwaitOptions = {};
export type NoRedundantDefaultExportOptions = {};
export type NoStaticOnlyClassOptions = {};
export type NoThisInStaticOptions = {};
export type NoUnnecessaryTemplateExpressionOptions = {};
export type NoUselessCatchOptions = {};
/**
 * Options for the `noUselessCatchBinding` rule.
 * Currently empty; reserved for future extensions (e.g. allowlist of names).
 */
export type NoUselessCatchBindingOptions = {};
export type NoUselessConstructorOptions = {};
export type NoUselessContinueOptions = {};
export type NoUselessEmptyExportOptions = {};
export type NoUselessEscapeInRegexOptions = {};
export type NoUselessFragmentsOptions = {};
export type NoUselessLabelOptions = {};
export type NoUselessLoneBlockStatementsOptions = {};
export type NoUselessRenameOptions = {};
export type NoUselessReturnOptions = {};
export type NoUselessStringConcatOptions = {};
export type NoUselessStringRawOptions = {};
export type NoUselessSwitchCaseOptions = {};
export type NoUselessTernaryOptions = {};
export type NoUselessThisAliasOptions = {};
export type NoUselessTypeConstraintOptions = {};
export type NoUselessUndefinedOptions = {};
export type NoUselessUndefinedInitializationOptions = {};
export type NoVoidOptions = {};
export type UseArrayFindOptions = {};
export type UseArraySomeOptions = {};
export type UseArrowFunctionOptions = {};
export type UseDateNowOptions = {};
export type UseFlatMapOptions = {};
export type UseIndexOfOptions = {};
export type UseLiteralKeysOptions = {};
export type UseMathMinMaxOptions = {};
export interface UseMaxParamsOptions {
	/**
	 * Maximum number of parameters allowed (default: 4)
	 */
	max?: number;
}
export type UseNumericLiteralsOptions = {};
export type UseOptionalChainOptions = {};
export type UseRegexLiteralsOptions = {};
export type UseRegexpTestOptions = {};
export type UseSimpleNumberKeysOptions = {};
export type UseSimplifiedLogicExpressionOptions = {};
export type UseWhileOptions = {};
export type NoBeforeInteractiveScriptOutsideDocumentOptions = {};
export type NoChildrenPropOptions = {};
export type NoComponentHookFactoriesOptions = {};
export type NoConstAssignOptions = {};
export type NoConstantConditionOptions = {};
export type NoConstantMathMinMaxClampOptions = {};
export type NoConstructorReturnOptions = {};
export type NoDuplicateArgumentNamesOptions = {};
export type NoDuplicateAttributesOptions = {};
export type NoDuplicateEnumValueNamesOptions = {};
export type NoDuplicateFieldDefinitionNamesOptions = {};
export type NoDuplicateInputFieldNamesOptions = {};
export type NoDuplicateVariableNamesOptions = {};
export type NoEmptyCharacterClassInRegexOptions = {};
export type NoEmptyPatternOptions = {};
export type NoGlobalDirnameFilenameOptions = {};
export type NoGlobalObjectCallsOptions = {};
export type NoInnerDeclarationsOptions = {};
export type NoInvalidBuiltinInstantiationOptions = {};
export type NoInvalidConstructorSuperOptions = {};
export type NoInvalidDirectionInLinearGradientOptions = {};
export type NoInvalidGridAreasOptions = {};
export type NoInvalidPositionAtImportRuleOptions = {};
export type NoInvalidUseBeforeDeclarationOptions = {};
export type NoJsxNamespaceOptions = {};
export type NoMissingVarFunctionOptions = {};
export type NoNestedComponentDefinitionsOptions = {};
export type NoNextAsyncClientComponentOptions = {};
export type NoNodejsModulesOptions = {};
export type NoNonoctalDecimalEscapeOptions = {};
export type NoPlaywrightMissingAwaitOptions = {};
export type NoPrecisionLossOptions = {};
export interface NoPrivateImportsOptions {
	/**
	 * The default visibility to assume for symbols without visibility tag.
	 *
	 * Default: **public**.
	 */
	defaultVisibility?: Visibility;
}
export type NoProcessGlobalOptions = {};
export type NoQwikUseVisibleTaskOptions = {};
export interface NoReactNativeRawTextOptions {
	/**
	 * Names of additional components that are allowed to contain raw text.
	 */
	skip?: string[];
}
export type NoReactPropAssignmentsOptions = {};
export type NoRenderReturnValueOptions = {};
export interface NoRestrictedElementsOptions {
	/**
	 * Elements to restrict.
	 * Each key is the element name, and the value is the message to show when the element is used.
	 */
	elements?: CustomRestrictedElements;
}
export type NoSelfAssignOptions = {};
export type NoSetterReturnOptions = {};
export type NoSolidDestructuredPropsOptions = {};
export type NoStringCaseMismatchOptions = {};
export type NoSwitchDeclarationsOptions = {};
export interface NoUndeclaredDependenciesOptions {
	/**
	 * If set to `false`, then the rule will show an error when `bundleDependencies` are imported. Defaults to `true`.
	 */
	bundleDependencies?: DependencyAvailability;
	/**
	 * If set to `false`, then the rule will show an error when `devDependencies` are imported. Defaults to `true`.
	 */
	devDependencies?: DependencyAvailability;
	/**
	 * If set to `false`, then the rule will show an error when `optionalDependencies` are imported. Defaults to `true`.
	 */
	optionalDependencies?: DependencyAvailability;
	/**
	 * If set to `false`, then the rule will show an error when `peerDependencies` are imported. Defaults to `true`.
	 */
	peerDependencies?: DependencyAvailability;
}
export interface NoUndeclaredVariablesOptions {
	/**
	 * Check undeclared types.
	 */
	checkTypes?: boolean;
}
export interface NoUnknownFunctionOptions {
	/**
	 * A list of unknown function names to ignore (case-insensitive).
	 */
	ignore?: string[];
}
export type NoUnknownMediaFeatureNameOptions = {};
export interface NoUnknownPropertyOptions {
	/**
	 * A list of unknown property names to ignore (case-insensitive).
	 */
	ignore?: string[];
}
export interface NoUnknownPseudoClassOptions {
	/**
	 * A list of unknown pseudo-class names to ignore (case-insensitive).
	 */
	ignore?: string[];
}
export interface NoUnknownPseudoElementOptions {
	/**
	 * A list of unknown pseudo-element names to ignore (case-insensitive).
	 */
	ignore?: string[];
}
export type NoUnknownTypeSelectorOptions = {};
export type NoUnknownUnitOptions = {};
export type NoUnmatchableAnbSelectorOptions = {};
export type NoUnreachableOptions = {};
export type NoUnreachableSuperOptions = {};
export type NoUnresolvedImportsOptions = {};
export type NoUnsafeFinallyOptions = {};
export type NoUnsafeOptionalChainingOptions = {};
export interface NoUnusedFunctionParametersOptions {
	/**
	 * Whether to ignore unused variables from an object destructuring with a spread.
	 */
	ignoreRestSiblings?: boolean;
}
export type NoUnusedImportsOptions = {};
export type NoUnusedInstantiationOptions = {};
export type NoUnusedLabelsOptions = {};
export type NoUnusedPrivateClassMembersOptions = {};
export interface NoUnusedVariablesOptions {
	/**
	 * An object defining ignored identifiers for different language constructs.
	 */
	ignore?: NoUnusedVariablesOptionsIgnore;
	/**
	 * Whether to ignore unused variables from an object destructuring with a spread.
	 */
	ignoreRestSiblings?: boolean;
	/**
	 * Whether to ignore unused variables declared with `using` or `await using`.
	 */
	ignoreUsingDeclarations?: boolean;
}
export type NoVoidElementsWithChildrenOptions = {};
export type NoVoidTypeReturnOptions = {};
export type NoVueDataObjectDeclarationOptions = {};
export type NoVueDuplicateKeysOptions = {};
export type NoVueImportCompilerMacrosOptions = {};
export type NoVueRefAsOperandOptions = {};
export type NoVueReservedKeysOptions = {};
export type NoVueReservedPropsOptions = {};
export type NoVueSetupPropsReactivityLossOptions = {};
export type NoVueVIfWithVForOptions = {};
export type NoVueVOnNumberValuesOptions = {};
export interface UseExhaustiveDependenciesOptions {
	/**
	 * List of hooks of which the dependencies should be validated.
	 */
	hooks?: Hook[];
	/**
	 * Whether to report an error when a hook has no dependencies array.
	 */
	reportMissingDependenciesArray?: boolean;
	/**
	 * Whether to report an error when a dependency is listed in the dependencies array but isn't used. Defaults to true.
	 */
	reportUnnecessaryDependencies?: boolean;
}
export type UseGraphqlNamedOperationsOptions = {};
export interface UseHookAtTopLevelOptions {
	/**
	 * List of function names that should not be treated as hooks.
	 * Functions in this list will be ignored by the rule even if they follow the `use*` naming convention.
	 */
	ignore?: string[];
}
export type UseImageSizeOptions = null;
export interface UseImportExtensionsOptions {
	/**
	 * A map of file extensions to their suggested replacements.
	 * For example, `{"ts": "js"}` would suggest `.js` extensions for TypeScript imports.
	 */
	extensionMappings?: Record<string, string>;
	/**
	 * If `true`, the suggested extension is always `.js` regardless of what
	 * extension the source file has in your project.
	 */
	forceJsExtensions?: boolean;
}
export type UseInlineScriptIdOptions = {};
export type UseIsNanOptions = {};
export type UseJsonImportAttributesOptions = {};
export interface UseJsxKeyInIterableOptions {
	/**
	 * Set to `true` to check shorthand fragments (`<></>`)
	 */
	checkShorthandFragments?: boolean;
}
export type UseLoneAnonymousOperationOptions = {};
export type UseParseIntRadixOptions = {};
export type UsePlaywrightValidDescribeCallbackOptions = {};
export type UseQwikClasslistOptions = {};
export type UseQwikLoaderLocationOptions = {};
export type UseQwikMethodUsageOptions = {};
export type UseQwikValidLexicalScopeOptions = {};
export type UseReactAsyncServerFunctionOptions = {};
export interface UseReactNativePlatformComponentsOptions {
	/**
	 * A list of glob patterns to identify Android-specific files.
	 * Defaults to `["**\/*.android.{js,jsx,ts,tsx}"]`.
	 */
	androidPathPatterns?: NormalizedGlob[];
	/**
	 * A list of glob patterns to identify iOS-specific files.
	 * Defaults to `["**\/*.ios.{js,jsx,ts,tsx}"]`.
	 */
	iosPathPatterns?: NormalizedGlob[];
}
export type UseSingleJsDocAsteriskOptions = {};
export interface UseUniqueElementIdsOptions {
	/**
	 * Component names that accept an `id` prop that does not translate
	 * to a DOM element id.
	 */
	excludedComponents?: string[];
}
export type UseValidForDirectionOptions = {};
export type UseValidTypeofOptions = {};
export type UseVueVForKeyOptions = {};
export type UseVueValidTemplateRootOptions = {};
export type UseVueValidVBindOptions = {};
export type UseVueValidVCloakOptions = {};
export type UseVueValidVElseOptions = {};
export type UseVueValidVElseIfOptions = {};
export type UseVueValidVForOptions = {};
export type UseVueValidVHtmlOptions = {};
export type UseVueValidVIfOptions = {};
export interface UseVueValidVOnOptions {
	/**
	 * Additional modifiers that should be considered valid
	 */
	modifiers?: string[];
}
export type UseVueValidVOnceOptions = {};
export type UseVueValidVPreOptions = {};
export type UseVueValidVTextOptions = {};
export type UseYieldOptions = {};
export type NoAccidentalBitwiseOperatorsOptions = {};
export type NoAmdOptions = {};
export type NoArgumentsCallerOrCalleeOptions = {};
export type NoArrayDeleteOptions = {};
export type NoArrayMethodsOnArgumentsOptions = {};
export type NoArrayReduceOptions = {};
export interface NoArrayReverseOptions {
	/**
	 * Allow `reverse()` calls whose return value isn't used, such as `array.reverse();`.
	 * Enabled by default.
	 */
	allowExpressionStatement?: boolean;
}
export type NoArraySortForMinMaxOptions = {};
export type NoAstroComponentDefaultExportOptions = {};
export type NoAstroConflictingSetDirectivesOptions = {};
export type NoAstroSetHtmlDirectiveOptions = {};
export type NoAsyncPromiseFinallyOptions = {};
export type NoAwaitInPromiseMethodsOptions = {};
export interface NoBaseToStringOptions {
	ignoredTypeNames?: string[];
}
export type NoBooleanSortComparatorOptions = {};
export interface NoBreakInNestedLoopOptions {
	/**
	 * Also report `continue` statements without a label inside nested loops and inside
	 * `switch` statements in loops (default: false).
	 */
	checkContinue?: boolean;
}
export type NoBufferConstructorOptions = {};
export type NoBunModulesOptions = {};
export type NoCanvasToImageOptions = {};
export type NoChainedComparisonOptions = {};
export type NoCollectionBracketAccessOptions = {};
export type NoConfusingArraySpliceOptions = {};
export type NoConsoleSpacesOptions = {};
export type NoConstantComparisonsOptions = {};
export type NoConvexCollectInQueryOptions = {};
export type NoConvexDuplicateIndexesOptions = {};
export type NoConvexOldRegisteredFunctionSyntaxOptions = {};
export type NoConvexProcessEnvOptions = {};
export type NoConvexQueryFilterOptions = {};
export type NoConvexTimeOrRandomInQueriesOptions = {};
export type NoConvexTopOfHourCronsOptions = {};
export type NoConvexWrongRuntimeImportsOptions = {};
export type NoDanglingUnderscoreOptions = {};
export type NoDeclarationsBeforeEarlyExitOptions = {};
export type NoDisabledAttributeOptions = {};
export type NoDoubleComparisonOptions = {};
export interface NoDrizzleDbObjectInsideTransactionOptions {
	/**
	 * List of variable names to consider as Drizzle ORM instances.
	 */
	drizzleObjectName?: string[];
}
export type NoDuplicateExportsOptions = {};
export type NoDuplicateIfBranchesOptions = {};
export type NoDuplicateLogicalOperandsOptions = {};
export type NoDuplicateMapKeysOptions = {};
export interface NoDuplicateTypeConstituentsOptions {
	/**
	 * Whether to skip checking intersection types (`A & B`).
	 */
	ignoreIntersections?: boolean;
	/**
	 * Whether to skip checking union types (`A | B`), including `undefined` in
	 * the type of an optional parameter.
	 */
	ignoreUnions?: boolean;
}
export type NoDynamicDeleteOptions = {};
export interface NoDynamicRequireOptions {
	/**
	 * Also report `import()` calls whose module name isn't a fixed string.
	 * Disabled by default.
	 */
	checkDynamicImports?: boolean;
}
export type NoEagerArrayMethodsInLoopsOptions = {};
export type NoErasingOperationOptions = {};
export interface NoExcessiveNestedBlocksOptions {
	/**
	 * Names of at-rules whose blocks don't count as a nesting level and are never reported,
	 * without the leading `@` (case-insensitive). Only applies to CSS.
	 */
	ignoreAtRules?: string[];
	/**
	 * Maximum block nesting depth allowed (default: 4)
	 */
	max?: number;
}
export interface NoExcessiveNestedCallsOptions {
	/**
	 * The maximum number of calls that can be nested inside each other's arguments (default: 3).
	 */
	max?: number;
}
export interface NoExcessiveSelectorComplexityOptions {
	/**
	 * Attribute selector operators that aren't allowed.
	 *
	 * Accepted values are `"="`, `"~="`, `"|="`, `"^="`, `"$="`, and `"*="`.
	 */
	disallowAttributeMatchers?: AttributeMatcherOperator[];
	/**
	 * Attribute names that aren't allowed in attribute selectors, such as `"class"`.
	 * Names must match exactly, including letter case.
	 */
	disallowAttributes?: string[];
	/**
	 * Combinators that aren't allowed in selectors.
	 *
	 * Accepted values are `" "` (a space, which selects descendants), `">"`, `"+"`, `"~"`,
	 * and `"||"`.
	 */
	disallowCombinators?: SelectorCombinator[];
	/**
	 * Pseudo-classes that aren't allowed in selectors, written without the leading colon,
	 * such as `"hover"`. Names are compared without regard to letter case.
	 */
	disallowPseudoClasses?: string[];
	/**
	 * Pseudo-elements that aren't allowed in selectors, written without the leading colons,
	 * such as `"before"`. Names are compared without regard to letter case.
	 *
	 * The older single-colon forms `:before`, `:after`, `:first-line`, and `:first-letter`
	 * count as pseudo-elements.
	 */
	disallowPseudoElements?: string[];
	/**
	 * The maximum number of attribute selectors, such as `[type="text"]`, allowed in a single
	 * selector.
	 *
	 * When this option isn't set, any number of attribute selectors is allowed.
	 */
	maxAttributes?: number;
	/**
	 * The maximum number of combinators allowed in a single selector.
	 *
	 * A combinator joins two compound selectors: a space, `>`, `+`, `~`, or `||`.
	 *
	 * When this option isn't set, any number of combinators is allowed.
	 */
	maxCombinators?: number;
	/**
	 * The maximum number of compound selectors allowed in a single selector.
	 *
	 * A compound selector is a group of selectors written together without spaces or
	 * combinators, such as `a.link:hover`.
	 *
	 * When this option isn't set, any number of compound selectors is allowed.
	 */
	maxCompounds?: number;
	/**
	 * The maximum number of ID selectors, such as `#main`, allowed in a single selector.
	 *
	 * When this option isn't set, any number of ID selectors is allowed.
	 */
	maxIds?: number;
	/**
	 * The maximum number of pseudo-classes, such as `:hover`, allowed in a single selector.
	 *
	 * When this option isn't set, any number of pseudo-classes is allowed.
	 */
	maxPseudoClasses?: number;
	/**
	 * The maximum number of type selectors, such as `div` or `a`, allowed in a single selector.
	 *
	 * When this option isn't set, any number of type selectors is allowed.
	 */
	maxTypes?: number;
	/**
	 * The maximum number of universal selectors (`*`) allowed in a single selector.
	 *
	 * When this option isn't set, any number of universal selectors is allowed.
	 */
	maxUniversals?: number;
}
export interface NoExcessiveStatementsPerFunctionOptions {
	/**
	 * When this option is set to `true`, a function that isn't nested in another function is
	 * not checked, as long as it's the only such function in the file (default: false).
	 */
	ignoreTopLevelFunctions?: boolean;
	/**
	 * The maximum number of statements allowed in a function (default: 10).
	 */
	max?: number;
}
export type NoExpectToHaveBeenCalledOnceOptions = {};
/**
 * Options for the `noExtendNative` rule.
 */
export interface NoExtendNativeOptions {
	/**
	 * Built-in names to ignore. Extending the prototype of an ignored
	 * name will not trigger this rule.
	 */
	ignore?: string[];
}
export type NoFloatingPromisesOptions = {};
export type NoGithubActionsWorkflowWildcardPermissionsOptions = {};
export type NoImmediateMutationOptions = {};
export type NoImpliedEvalOptions = {};
export interface NoInstanceofBuiltinsOptions {
	/**
	 * Constructors to skip. Takes precedence over all other options. Defaults to an empty list.
	 */
	exclude?: string[];
	/**
	 * Additional global constructors to check. Defaults to an empty list. The rule always skips `Array`.
	 */
	include?: string[];
	/**
	 * Which built-in constructors to check. Defaults to `"loose"`.
	 */
	strategy?: InstanceofBuiltinsStrategy;
	/**
	 * Report `instanceof Error` and suggest `Error.isError()` in both strategies. Defaults to `false`.
	 */
	useErrorIsError?: boolean;
}
export type NoInvalidFetchOptionsOptions = {};
export type NoInvalidFileInputAcceptOptions = {};
export type NoInvalidPropertyInitValueOptions = {};
export type NoInvalidRemoveEventListenerOptions = {};
export type NoInvalidThisOptions = {};
export type NoJasmineGlobalsOptions = {};
export interface NoJsRestrictedPropertiesOptions {
	/**
	 * Restriction entries for object/property access.
	 *
	 * Each entry can describe one of these cases:
	 *
	 * - exact object/property match:
	 *   `{ "object": "require", "property": "ensure" }`
	 * - property-wide restriction with allowed objects:
	 *   `{ "property": "__defineGetter__", "allowObjects": ["Object"] }`
	 * - object-wide restriction with allowed properties:
	 *   `{ "object": "arguments", "allowProperties": ["length"] }`
	 */
	entries?: RestrictedPropertyEntry[];
}
export type NoJsonUnsafeValuesOptions = {};
export type NoLateCurrentTargetAccessOptions = {};
export type NoLateEventControlOptions = {};
export type NoMagicArrayFlatDepthOptions = {};
export interface NoMapSpreadOptions {
	/**
	 * Ignores `map()` and `flatMap()` calls on a function parameter. The caller owns the
	 * array, so changing its items in place could affect code outside the
	 * function. Enabled by default.
	 */
	ignoreArgs?: boolean;
	/**
	 * Ignores `map()` and `flatMap()` calls on a variable that is read again after the call.
	 * Code that reads the original array later may rely on the copies to keep
	 * the original items unchanged. Enabled by default.
	 */
	ignoreRereads?: boolean;
}
export type NoMeaninglessVoidOperatorOptions = {};
export type NoMisleadingLineBreaksOptions = {};
export type NoMisleadingReturnTypeOptions = {};
export type NoMismatchedAccessorTypesOptions = {};
export type NoMismatchedArraySpreadFallbackOptions = {};
export type NoMismatchedMapKeyOptions = {};
export type NoMisplacedListElementsOptions = {};
export type NoMissingScssInterpolationOptions = {};
export type NoMissingThrowOptions = {};
export type NoMisusedPromisesOptions = {};
export type NoMisusedSpreadOptions = {};
export type NoMixedReturnsOptions = {};
export type NoMutableExportsOptions = {};
export type NoNegatedArrayPredicateOptions = {};
export type NoNegatedComparisonOptions = {};
export type NoNegationInEqualityCheckOptions = {};
export type NoNestedSwitchOptions = {};
export type NoNestedTemplateLiteralsOptions = {};
export type NoNewArrayOptions = {};
export type NoNewRequireOptions = {};
export type NoNonScalableViewportOptions = {};
export type NoNullOptions = {};
export type NoNumberArgumentOutOfRangeOptions = {};
export type NoObjectConstructorOptions = {};
export type NoObjectLiteralComparisonOptions = {};
export type NoObsoleteAttributesOptions = {};
export type NoObsoleteTagsOptions = {};
export type NoOctalOptions = {};
export type NoOuterScopeInIsolatedFunctionsOptions = {};
export type NoPathConcatOptions = {};
export type NoPlaywrightNthMethodsOptions = {};
export type NoPlaywrightUnsafeReferencesOptions = {};
export type NoProcessExitOptions = {};
export type NoPromiseExecutorReturnOptions = {};
export type NoPseudoElementInFunctionalPseudoClassOptions = {};
export type NoReactDirectStateMutationOptions = {};
export type NoReactObjectTypeAsDefaultPropOptions = {};
export type NoRedundantTypeConstituentsOptions = {};
export type NoRestrictedDependenciesOptions = {};
export type NoReturnArrayPushOptions = {};
export type NoReturnInFinallyOptions = {};
export type NoReturnInTestOptions = {};
export type NoScssDeprecatedColorFunctionsOptions = {};
export type NoScssNullComparisonOptions = {};
export type NoSelfImportOptions = {};
export type NoSelfNestedLayerOptions = {};
export type NoSharedBranchCodeOptions = {};
export interface NoShortTimeValuesOptions {
	/**
	 * The shortest time allowed for animations and transitions, as a whole number of milliseconds.
	 *
	 * This option is required to enable the rule.
	 */
	minimum?: number;
}
export type NoSinglePromiseInPromiseMethodsOptions = {};
export type NoSolidEarlyReturnOptions = {};
export type NoSubtractionComparisonOptions = {};
export type NoSvelteAddEventListenerOptions = {};
export type NoSvelteAsyncStoreOptions = {};
export type NoSvelteAtDebugTagsOptions = {};
export type NoSvelteAtHtmlTagsOptions = {};
export type NoSvelteBindValueOnCheckableInputsOptions = {};
export type NoSvelteClassDirectiveOptions = {};
export type NoSvelteExportLetOptions = {};
export type NoSvelteIgnoredUnsubscribeOptions = {};
export type NoSvelteInspectOptions = {};
export type NoSvelteInternalOptions = {};
export type NoSvelteLegacyConstOptions = {};
export type NoSvelteObjectInTextMustachesOptions = {};
export interface NoSvelteUnnecessaryStateWrapOptions {
	/**
	 * Additional class names to treat as already reactive (beyond the built-in `svelte/reactivity` classes).
	 */
	additionalReactiveClasses?: string[];
	/**
	 * When `true`, allows `$state()` wrapping for variables that are reassigned after declaration.
	 */
	allowReassign?: boolean;
}
export type NoSvelteUselessDerivedByOptions = {};
/**
 * Options for the `noSyncMethods` rule.
 */
export interface NoSyncMethodsOptions {
	/**
	 * Allows synchronous calls at the top level of a file, outside of any function.
	 *
	 * Defaults to `false`.
	 */
	allowAtRootLevel?: boolean;
	/**
	 * Names of synchronous functions that the rule doesn't report, such as `readFileSync`.
	 *
	 * Defaults to `[]`.
	 */
	ignore?: string[];
}
export interface NoTailwindArbitraryValueOptions {
	/**
	 * Categories of utilities that may use arbitrary values. Defaults to an empty list.
	 */
	allowedCategories?: TailwindUtilityCategory[];
	/**
	 * Classes that may use arbitrary values, such as `w-[320px]`. Defaults to an empty list.
	 */
	allowedClasses?: string[];
}
export type NoTailwindConflictingClassesOptions = {};
export type NoTailwindLegacyImportantOptions = {};
export type NoTailwindLegacyUtilitiesOptions = {};
export interface NoTailwindRawColorsOptions {
	/**
	 * Whether to allow `black` and `white`, such as `bg-white` or `text-black`. Defaults to `true`.
	 */
	allowBlackAndWhite?: boolean;
	/**
	 * Exact palette colors to allow, such as `slate-950` or `pink-500`. Defaults to none.
	 */
	allowedColors?: string[];
}
export interface NoTailwindRestrictedClassesOptions {
	/**
	 * Classes to restrict.
	 *
	 * Each key is a class without variants or `!`, such as `text-green-500`.
	 * A `*` can stand for the whole utility name, as in `*-md`, the whole
	 * value, as in `bg-*`, or the value of an arbitrary property, as in
	 * `[color:*]`. Each value is either the message to show, or an object with
	 * an optional `message` and an optional `use` replacement.
	 */
	classes?: Record<string, TailwindRestriction>;
	/**
	 * Variants to restrict.
	 *
	 * Each key is a variant, such as `dark` or `group-hover`. A `*` can stand
	 * for the parts at the end, as in `group-*`, or at the start, as in
	 * `*-hover`, and `[*]` matches any arbitrary variant. Each value is either
	 * the message to show, or an object with an optional `message` and an
	 * optional `use` replacement.
	 */
	variants?: Record<string, TailwindRestriction>;
}
export interface NoTailwindRestyledComponentsOptions {
	/**
	 * Additional component-specific exceptions. Defaults to an empty list.
	 */
	allow?: TailwindComponentAllowance[];
}
export type NoTanstackQueryRestDestructuringOptions = {};
export type NoTanstackQueryUnstableDepsOptions = {};
export type NoTanstackQueryVoidQueryFnOptions = {};
export type NoTestGlobalsOptions = {};
export type NoTestHooksOptions = {};
export type NoThisOutsideOfClassOptions = {};
export interface NoTripleSlashReferenceOptions {
	/**
	 * Whether `/// <reference lib="..." />` comments are allowed.
	 * Set it to `"never"` to report all of them. Defaults to `"always"`.
	 */
	lib?: TripleSlashReferenceUsage;
	/**
	 * Whether `/// <reference path="..." />` comments are allowed.
	 * Set it to `"always"` to allow all of them. Defaults to `"never"`.
	 */
	path?: TripleSlashReferenceUsage;
	/**
	 * Whether `/// <reference types="..." />` comments are allowed.
	 * With `"preferImport"`, a comment is reported only when the file also imports the same
	 * package. Defaults to `"preferImport"`.
	 */
	types?: TripleSlashTypesReferenceUsage;
}
/**
 * Options for the `noUndeclaredClasses` rule.
 */
export type NoUndeclaredClassesOptions = {};
export type NoUndeclaredCustomPropertiesOptions = {};
export type NoUninvokedArrayCallbackOptions = {};
export interface NoUnknownAtRuleDescriptorOptions {
	/**
	 * Descriptor names to allow in any at-rule (case-insensitive).
	 */
	allow?: string[];
}
export interface NoUnknownMediaFeatureValueOptions {
	/**
	 * Additional values to allow for each media feature (case-insensitive).
	 * Each key is the name of a media feature, without a `min-`, `max-`, or vendor prefix.
	 * The value `*` allows any value.
	 */
	allow?: Record<string, string[]>;
}
export type NoUnmodifiedLoopConditionOptions = {};
export type NoUnnecessaryStringTrimOptions = {};
export type NoUnreadableForOfExpressionOptions = {};
export type NoUnreadableIifeOptions = {};
export type NoUnresolvedDefaultImportOptions = {};
export type NoUnsafeIframeSandboxOptions = {};
export type NoUnsafeMemberAccessOptions = {};
export type NoUnsafePlusOperandsOptions = {};
export type NoUnsafeReturnOptions = {};
export type NoUnsafeSqliteInterpolationOptions = {};
export type NoUnsafeTypeAssertionOptions = {};
export type NoUnsafeUnaryMinusOptions = {};
export type NoUnusedClassesOptions = {};
export type NoUselessAssignmentOptions = {};
export type NoUselessAwaitOptions = {};
export type NoUselessBindOptions = {};
export type NoUselessCallOptions = {};
export type NoUselessDateGetTimeOptions = {};
export type NoUselessDefaultAssignmentOptions = {};
export type NoUselessFallbackInSpreadOptions = {};
export type NoUselessLengthCheckOptions = {};
export type NoUselessNestedTernaryOptions = {};
export type NoUselessParameterPropertyAssignmentOptions = {};
export type NoUselessQualifierOptions = {};
export type NoUselessReExportAllOptions = {};
export type NoUselessRecursionOptions = {};
export type NoUselessSetConstructionOptions = {};
export type NoUselessSpliceOptions = {};
export type NoUselessSpreadOptions = {};
export type NoUselessTypeAssertionOptions = {};
export type NoUselessTypeConversionOptions = {};
export interface NoVueAsyncComputedOptions {
	/**
	 * Names of objects whose `then()`, `catch()`, and `finally()` methods aren't treated as
	 * asynchronous, such as `z` from the Zod validation library.
	 */
	ignoreObjects?: string[];
}
export type NoVueBooleanDefaultOptions = {};
export interface NoVueChildContentOptions {
	/**
	 * Names of other directives that replace the content of their element, written without
	 * the `v-` prefix. For example, `"t"` checks the `v-t` directive. `v-html` and `v-text`
	 * are always checked. Defaults to an empty list.
	 */
	additionalDirectives?: string[];
}
export type NoVueComputedPropertiesInDataOptions = {};
export type NoVueComputedPropertyCallOptions = {};
export type NoVueContentOutsideBlockOptions = {};
export type NoVueDefineModelDefaultOptions = {};
export type NoVueDeprecatedConfigKeyCodesOptions = {};
export type NoVueDeprecatedDeleteSetOptions = {};
export type NoVueDeprecatedDestroyedLifecycleOptions = {};
export type NoVueDeprecatedEventsApiOptions = {};
export type NoVueDeprecatedFilterOptions = {};
export type NoVueDeprecatedFunctionalTemplateOptions = {};
export type NoVueDeprecatedHtmlElementIsOptions = {};
export type NoVueDeprecatedInlineTemplateOptions = {};
export type NoVueDeprecatedListenersOptions = {};
export type NoVueDeprecatedModelDefinitionOptions = {};
export type NoVueDeprecatedPropsDefaultThisOptions = {};
export interface NoVueDeprecatedRouterLinkTagPropOptions {
	/**
	 * Names of the link components to check for the `tag` prop.
	 */
	components?: string[];
}
export type NoVueDeprecatedScopeAttributeOptions = {};
export type NoVueDeprecatedScopedSlotsOptions = {};
export interface NoVueDeprecatedSlotAttributeOptions {
	/**
	 * Names of elements that can use the `slot` attribute.
	 *
	 * Case and hyphens are ignored, so `my-component` also matches `MyComponent`.
	 */
	ignore?: string[];
	/**
	 * Names of elements whose direct children can use the `slot` attribute.
	 *
	 * Case and hyphens are ignored, so `my-web-component` also matches `MyWebComponent`.
	 */
	ignoreParents?: string[];
}
export type NoVueDeprecatedSlotScopeOptions = {};
export type NoVueDeprecatedVBindSyncOptions = {};
export type NoVueDeprecatedVIsOptions = {};
export type NoVueDeprecatedVOnNativeModifierOptions = {};
export type NoVueDuplicateVElseIfOptions = {};
export interface NoVueExcessivePropsOptions {
	/**
	 * The maximum number of props a component can declare.
	 */
	maxProps?: number;
}
export type NoVueExportInScriptSetupOptions = {};
export type NoVueExposeAfterAwaitOptions = {};
export type NoVueLifecycleAfterAwaitOptions = {};
export interface NoVueLoneTemplateOptions {
	/**
	 * Allows a `<template>` without a directive when it has an `id` or `ref`
	 * attribute, written plainly or bound with `v-bind`. Disabled by default.
	 */
	ignoreAccessible?: boolean;
}
export type NoVueMixinOptions = {};
export type NoVueMultipleObjectsInClassOptions = {};
export type NoVueMultipleSlotArgsOptions = {};
export type NoVueMutatingPropsOptions = {};
export type NoVueNegationElseOptions = {};
export type NoVueRefObjectReactivityLossOptions = {};
export type NoVueRequiredPropWithDefaultOptions = {};
export interface NoVueRestrictedCallAfterAwaitOptions {
	/**
	 * Functions that must not be called after an `await` in `setup()`. Defaults to an empty list.
	 */
	functions?: RestrictedFunction[];
}
export interface NoVueRestrictedComponentOptionsOptions {
	/**
	 * Component options that must not be used. Defaults to an empty list.
	 */
	componentOptions?: RestrictedComponentOption[];
}
export interface NoVueRestrictedVOnOptions {
	/**
	 * Event listeners to restrict.
	 *
	 * A `v-on` directive is reported when it matches every condition of an entry.
	 */
	listeners?: RestrictedVOnListener[];
}
export type NoVueRootVIfOptions = {};
export type NoVueShadowNativeEventsOptions = {};
export type NoVueSideEffectsInComputedOptions = {};
export type NoVueTemplateKeyOptions = {};
export interface NoVueTemplateShadowOptions {
	/**
	 * Names that template variables may reuse from an outer scope.
	 */
	allow?: string[];
}
export type NoVueTextareaMustacheOptions = {};
export type NoVueThisInBeforeRouteEnterOptions = {};
export type NoVueThisInTemplateOptions = {};
export interface NoVueUndeclaredDirectivesOptions {
	/**
	 * Names of directives registered globally with `app.directive(...)`,
	 * written in kebab-case without the `v-` prefix, such as
	 * `click-outside` for `v-click-outside`.
	 */
	globals?: string[];
}
export type NoVueUndeclaredEmitsOptions = {};
export interface NoVueUndeclaredPropertiesOptions {
	/**
	 * Property names that are never reported, for example properties that a plugin adds to
	 * every component.
	 */
	ignore?: string[];
}
export type NoVueUndeclaredSlotsOptions = {};
export type NoVueUnusedEmitDeclarationsOptions = {};
export type NoVueUnusedRefsOptions = {};
export type NoVueUselessTemplateAttributesOptions = {};
export interface NoVueUselessVBindOptions {
	/**
	 * Doesn't report a `v-bind` directive whose value contains a comment, such
	 * as `:id="'foo' /* note *\/"`. Disabled by default.
	 */
	ignoreComments?: boolean;
	/**
	 * Doesn't report a `v-bind` directive whose string contains an escape
	 * sequence for a special character, such as `:title="'Line 1\nLine 2'"`.
	 * Disabled by default.
	 */
	ignoreStringEscapes?: boolean;
}
export type NoVueVForTemplateKeyOnChildOptions = {};
export type NoVueVHtmlOptions = {};
export type NoVueVTextOptions = {};
export type NoVueVTextVHtmlOnComponentOptions = {};
export type NoVueWatchAfterAwaitOptions = {};
export type NoXorAsExponentiationOptions = {};
export type NoYamlBooleanKeysOptions = {};
export type NoYamlEmptyMapKeysOptions = {};
export type NoYamlEmptyMapValuesOptions = {};
export type NoYamlEmptySequenceEntriesOptions = {};
export type NoZeroFractionsOptions = {};
export type NoZeroLengthUnitOptions = {};
export type UseAccessorPairsOptions = {};
export type UseAstroClientOnlyDirectiveValueOptions = {};
export interface UseAsyncPromiseFunctionOptions {
	/**
	 * Allows functions whose return type is `any` or `unknown` to not be
	 * `async`. When set to `false`, these functions are reported, because
	 * they might return a Promise. Enabled by default.
	 */
	allowAny?: boolean;
}
export type UseAtomicUpdatesOptions = {};
export type UseAwaitInsteadOfThenOptions = {};
export type UseAwaitThenableOptions = {};
export type UseBetterDomTraversingOptions = {};
export type UseBigintLiteralsOptions = {};
export type UseBiomeKindSetsOptions = {};
export type UseBiomeTopLevelTypesOptions = {};
export type UseBlockStatementOverIifeOptions = {};
export type UseCalledWithOptions = {};
export type UseCapitalizedConstructorsOptions = {};
export interface UseCatchErrorNameOptions {
	/**
	 * Names that are always allowed.
	 */
	ignore?: string[];
	/**
	 * The required name of caught errors.
	 * Defaults to `error`.
	 */
	name?: string;
}
export interface UseConsistentBlockLangOptions {
	/**
	 * The top-level blocks to check in Vue and Svelte components.
	 *
	 * Each key is the tag name of a block, without angle brackets, such as
	 * `script`, `style`, or a Vue custom block like `i18n`. Blocks that aren't
	 * listed aren't checked. When this option is omitted, the rule doesn't
	 * check anything.
	 */
	blocks?: Record<string, BlockLangOptions>;
}
/**
 * Options for the `useConsistentBooleanName` rule.
 */
export interface UseConsistentBooleanNameOptions {
	/**
	 * Names that the rule doesn't check.
	 */
	ignore?: string[];
	/**
	 * Prefixes to enable or disable, merged with the default prefixes.
	 *
	 * A prefix set to `true` is accepted on boolean names, and names that
	 * start with it must be booleans. A prefix set to `false` is disabled.
	 */
	prefixes?: Record<string, boolean>;
}
export interface UseConsistentBooleanPropsOptions {
	/**
	 * How to write JSX props whose value is `true`. Defaults to `explicit`.
	 */
	mode?: BooleanPropMode;
}
/**
 * Configures the required declaration style for default-exported functions and classes.
 */
export interface UseConsistentDefaultExportStyleOptions {
	/**
	 * The declaration style for default-exported classes. Default: `"inline"`.
	 */
	classes?: DefaultExportStyle;
	/**
	 * The declaration style for default-exported functions. Default: `"inline"`.
	 */
	functions?: DefaultExportStyle;
}
export type UseConsistentExistenceIndexCheckOptions = {};
export interface UseConsistentFontWeightNotationOptions {
	/**
	 * Whether to allow the relative keywords `bolder` and `lighter` when `notation` is `"numeric"`.
	 *
	 * Default: `false`
	 */
	ignoreRelative?: boolean;
	/**
	 * Whether font weights should be written as numbers, or as keywords where a keyword exists.
	 *
	 * Default: `"numeric"`
	 */
	notation?: FontWeightNotation;
}
/**
 * Configures the required function style and whether declaration mode permits arrow functions.
 */
export interface UseConsistentFunctionStyleOptions {
	/**
	 * Allow arrow functions when declarations are required. Default: `false`.
	 */
	allowArrowFunctions?: boolean;
	/**
	 * The function style to enforce. Default: `"expression"`.
	 */
	style?: FunctionStyle;
}
export interface UseConsistentGenericConstructorsOptions {
	/**
	 * Where the type arguments of a constructor call must be written.
	 */
	style?: GenericConstructorStyle;
}
export type UseConsistentHeadingLevelOptions = {};
export interface UseConsistentIndexedObjectStyleOptions {
	/**
	 * The style that object types with arbitrary keys must use.
	 */
	style?: IndexedObjectStyle;
}
export interface UseConsistentJsonFileReadOptions {
	/**
	 * Whether JSON files should be read as strings or as `Buffer`s before they are passed to `JSON.parse()`.
	 *
	 * Default: `"string"`
	 */
	readAs?: JsonFileReadAs;
}
export interface UseConsistentLightnessNotationOptions {
	/**
	 * Whether the lightness of `lab()`, `lch()`, `oklab()`, and `oklch()` colors should be written as a percentage or as a number.
	 *
	 * Default: `"percentage"`
	 */
	notation?: LightnessNotation;
}
export interface UseConsistentObjectKeysOptions {
	/**
	 * The Unicode normalization form that every object key must use so equivalent characters share one encoding. Defaults to `NFC`.
	 */
	form?: NormalizationForm;
}
export type UseConsistentTupleLabelsOptions = {};
export interface UseConsistentUnicodeBomOptions {
	/**
	 * Whether files must start with a Unicode byte order mark. Defaults to `"never"`.
	 */
	bom?: UnicodeBom;
}
/**
 * Configuration for the `useControlLabel` lint rule.
 */
export type UseControlLabelOptions = {};
export interface UseConvexAccessControlOptions {
	/**
	 * Names of functions that count as access control functions, in addition to the names
	 * matched by `prefixes`.
	 */
	functions?: string[];
	/**
	 * Words that start the name of an access control function. A name matches a prefix when it's
	 * the prefix on its own, or the prefix followed by an uppercase letter or `_`.
	 *
	 * Setting this option replaces the default prefixes: `assert`, `can`, `check`, `ensure`,
	 * `has` and `require`.
	 */
	prefixes?: string[];
}
export interface UseConvexArgsValidatorOptions {
	/**
	 * Allow Convex functions without an `args` validator when their handler doesn't take an
	 * arguments parameter.
	 * Disabled by default.
	 */
	ignoreUnusedArguments?: boolean;
}
export type UseConvexExplicitTableIdsOptions = {};
export type UseCustomErrorDefinitionOptions = {};
export type UseDescribeFunctionTitleOptions = {};
export type UseDisposablesOptions = {};
export interface UseEarlyContinueOptions {
	/**
	 * The largest number of statements that an `if` statement at the end of a loop body can
	 * contain before the rule reports it (default: 1).
	 */
	maximumStatements?: number;
}
export type UseElseIfOptions = {};
export interface UseExhaustiveSwitchCasesOptions {
	/**
	 * Require a `case` for each value in the union, even when the switch has a `default` clause.
	 * Default: `false`.
	 */
	requireExplicitCase?: boolean;
}
export type UseExpectEqualityMatcherOptions = {};
export type UseExpectToContainOptions = {};
export type UseExpectToHaveBeenCalledOptions = {};
export type UseExpectToHaveBeenCalledTimesOptions = {};
export type UseExpectToHaveLengthOptions = {};
export type UseExpectToStrictEqualOptions = {};
/**
 * Options for the `useExplicitReturnType` rule.
 */
export interface UseExplicitReturnTypeOptions {
	/**
	 * Whether to ignore function expressions (functions that are not part of a declaration).
	 * When `true`, only declarations (function statements and class methods) are checked.
	 */
	allowExpressions?: boolean;
	/**
	 * Whether to allow IIFEs (Immediately Invoked Function Expressions) without explicit return types.
	 */
	allowIifes?: boolean;
	/**
	 * A list of function names that are allowed to not have explicit return types.
	 */
	allowedNames?: string[];
}
export type UseExplicitTypeOptions = {};
/**
 * Configures the language tags and info-string content accepted by fenced code blocks.
 */
export interface UseFencedCodeLanguageOptions {
	/**
	 * The language tags a fenced code block is allowed to declare.
	 * An empty list accepts every language tag.
	 */
	allowedLanguages?: string[];
	/**
	 * Requires the info string to contain only a language tag, without metadata or other
	 * non-whitespace content.
	 */
	languageOnly?: boolean;
}
export type UseFlatMathMinMaxOptions = {};
export type UseFormMethodOptions = {};
export type UseGithubActionsWorkflowJobNameOptions = {};
export type UseGithubActionsWorkflowNameOptions = {};
export type UseGithubActionsWorkflowStepNameOptions = {};
export type UseGlobalRegexInMatchAllOptions = {};
export type UseGlobalRegexInReplaceAllOptions = {};
/**
 * Options for the `useIncludes` rule.
 */
export type UseIncludesOptions = {};
export type UseIteratorZipOptions = {};
export interface UseLayeredStylesOptions {
	/**
	 * Require `@import` rules to have a cascade layer. Defaults to `true`.
	 */
	requireImportLayers?: boolean;
}
export interface UseLogicalPropertiesOptions {
	/**
	 * The text direction used to map physical inline properties. Defaults to `"ltr"`.
	 */
	direction?: UseLogicalPropertiesDirection;
}
export interface UseLowercaseTestTitleOptions {
	/**
	 * A list of prefixes. Titles that start with one of these prefixes are not checked.
	 */
	allowedPrefixes?: string[];
}
export type UseMatchingFunctionNameOptions = {};
export type UseMathAbsOptions = {};
export type UseMathTruncOptions = {};
export type UseModernMathApisOptions = {};
export type UseNamedFunctionOptions = {};
export type UseNamedLayerOptions = {};
export type UseNegativeIndexOptions = {};
export type UseNextScriptForGoogleAnalyticsOptions = {};
/**
 * Options for the `useNullishCoalescing` rule.
 */
export interface UseNullishCoalescingOptions {
	/**
	 * Whether to ignore `||` and `||=` whose value is passed to the global `Boolean()` function (default: `false`).
	 */
	ignoreBooleanCoercion?: boolean;
	/**
	 * Ignore `||` and `||=` whose value decides the test of an `if`, `while`, `do-while`, `for`, or ternary expression (default: `true`).
	 */
	ignoreConditionalTests?: boolean;
	/**
	 * Whether to ignore `if` statements that only assign to a nullish variable and could be rewritten as `??=` (default: `false`).
	 */
	ignoreIfStatements?: boolean;
	/**
	 * Whether to ignore `||` and `||=` binary operations that are part of a mixed logical expression with `&&` (default: `false`).
	 */
	ignoreMixedLogicalExpressions?: boolean;
	/**
	 * Whether to ignore `||` and `||=` operations whose non-nullish operand types are all primitives of the configured kinds. Accepts `true` for every primitive, or an object selecting `string`, `number`, `boolean`, `bigint` (default: none).
	 */
	ignorePrimitives?: IgnorePrimitives;
	/**
	 * Ignore ternary expressions that check for `null` or `undefined` (default: `false`).
	 */
	ignoreTernaryTests?: boolean;
}
export interface UseObjectFromEntriesOptions {
	/**
	 * Extra functions that build an object from key-value pairs, such as `utils.fromPairs`.
	 * A name can contain dots to match a function accessed through an object.
	 */
	functions?: string[];
}
export type UsePackageJsonCpuOptions = {};
export type UsePackageJsonEnginesOptions = {};
export type UsePackageJsonValidCpuOptions = {};
export type UsePackageJsonValidEnginesOptions = {};
export type UsePackageJsonValidLicenseOptions = {};
export type UsePackageJsonValidOsOptions = {};
export type UsePlaywrightWebFirstAssertionsOptions = {};
export interface UsePromiseParamNamesOptions {
	/**
	 * Names allowed for the second parameter of the function passed to `new Promise()`.
	 * Each name is also allowed with a leading underscore.
	 *
	 * Default: `["reject"]`
	 */
	rejectNames?: string[];
	/**
	 * Names allowed for the first parameter of the function passed to `new Promise()`.
	 * Each name is also allowed with a leading underscore.
	 *
	 * Default: `["resolve"]`
	 */
	resolveNames?: string[];
}
export type UsePromiseRejectErrorsOptions = {};
export interface UseReactCompilerOptions {
	/**
	 * Which functions React Compiler analyzes. Defaults to `infer`.
	 */
	compilationMode?: CompilationMode;
}
export interface UseReactFunctionComponentDefinitionOptions {
	/**
	 * The function style to enforce for named React components.
	 */
	namedComponents?: ComponentDefinitionStyle;
}
export type UseReactNamingConventionOptions = {};
export type UseReactNativeValidPlatformColorsOptions = {};
export type UseRegexIgnoreCaseOptions = {};
export type UseRegexpExecOptions = {};
export interface UseSetHasOptions {
	/**
	 * The smallest number of items an array must have before the rule reports it (default: 0).
	 *
	 * When this is greater than `0`, the rule only reports arrays whose number of items is
	 * written directly in the code, such as `[1, 2, 3]`, `Array.of(1, 2, 3)`, or `new Array(3)`.
	 */
	minimumItems?: number;
}
export type UseSetMethodsOptions = {};
export type UseSetSizeOptions = {};
export type UseSimplifiedBooleanReturnOptions = {};
export interface UseSingleTopLevelHeadingOptions {
	/**
	 * The heading level that is treated as the document's top-level heading.
	 */
	level?: number;
}
export type UseSpyOnOptions = {};
export type UseStrictBooleanExpressionsOptions = {};
export type UseStringStartsEndsWithOptions = {};
export type UseSvelteEventDispatcherTypesOptions = {};
export interface UseSvelteKitResolveOptions {
	/**
	 * Whether to ignore all `goto()` calls. Default: `false`.
	 */
	ignoreGoto?: boolean;
	/**
	 * Whether to ignore all `<a>` elements. Default: `false`.
	 */
	ignoreLinks?: boolean;
	/**
	 * Whether to ignore all `pushState()` calls. Default: `false`.
	 */
	ignorePushState?: boolean;
	/**
	 * Whether to ignore all `replaceState()` calls. Default: `false`.
	 */
	ignoreReplaceState?: boolean;
}
export type UseSvelteKitRuneImportsOptions = {};
export type UseSvelteReactiveClassesOptions = {};
export type UseSvelteRequireEachKeyOptions = {};
export type UseSvelteShorthandDirectiveOptions = {};
export type UseSvelteStoreInitialValueOptions = {};
export type UseSvgViewBoxOptions = {};
export type UseTailwindShorthandClassesOptions = {};
export type UseTailwindSortedClassesOptions = {};
export type UseTailwindStaticClassStringsOptions = {};
export type UseTailwindVariablesShorthandOptions = {};
export interface UseTanstackQueryExhaustiveDependenciesOptions {
	/**
	 * Names of TypeScript types. The query function can use a variable or parameter declared
	 * with one of these types, such as `client: ApiClient`, without adding it to the query key.
	 */
	ignoredTypes?: string[];
	/**
	 * Names of variables that the query function can use without adding them to the query
	 * key. This also covers the properties read from these variables.
	 */
	ignoredVariables?: string[];
}
export type UseTanstackQueryInfiniteQueryPropertyOrderOptions = {};
export type UseTanstackQueryMutationPropertyOrderOptions = {};
export type UseTanstackQueryQueryOptionsOptions = {};
export type UseTanstackQueryStableQueryClientOptions = {};
export interface UseTopLevelDescribeOptions {
	/**
	 * The maximum number of `describe` blocks allowed at the top level of a file.
	 *
	 * When this option isn't set, any number of top-level `describe` blocks is allowed.
	 */
	maxTopLevelDescribes?: number;
}
export type UseTopLevelHeadingOptions = {};
export type UseTopLevelRequireOptions = {};
export type UseUnaryMinusOptions = {};
export type UseValidCharacterComparisonOptions = {};
export type UseValidNamespaceImportsOptions = {};
export interface UseValidTestTitleOptions {
	/**
	 * A list of words that are disallowed in test titles.
	 */
	disallowedWords?: string[];
}
export type UseVueBaseImportOptions = {};
export interface UseVueBlockOrderOptions {
	/**
	 * The order of the top-level blocks of a Vue component.
	 *
	 * Each entry is either the tag name of a block, such as `"style"`, or a
	 * list of tag names whose blocks may appear in any order relative to each
	 * other. Blocks whose tag name isn't listed can appear anywhere.
	 *
	 * Defaults to `[["script", "template"], "style"]`.
	 */
	order?: BlockOrderEntry[];
}
export type UseVueBooleanPropTypeFirstOptions = {};
export type UseVueComponentIsOptions = {};
export type UseVueComputedPropertyReturnOptions = {};
export interface UseVueConsistentBooleanPropStyleOptions {
	/**
	 * A list of prop names that must use the opposite of `style`.
	 * Names must match exactly, as written in the template.
	 */
	except?: string[];
	/**
	 * How a component prop set to `true` should be written: `"shorthand"` writes only the
	 * prop name, and `"longhand"` writes the value `true` explicitly.
	 * Default: `"shorthand"`.
	 */
	style?: BooleanPropStyle;
}
export interface UseVueConsistentDefineEmitsDeclarationOptions {
	/**
	 * The style that `defineEmits` calls must use to declare events.
	 * Defaults to `type`.
	 */
	style?: DefineEmitsDeclarationStyle;
}
export interface UseVueConsistentEventHyphenationOptions {
	/**
	 * Whether event names in `v-on` directives must be hyphenated (`"always"`) or must not
	 * contain hyphens (`"never"`). If omitted, hyphenated names are required.
	 */
	hyphenation?: EventHyphenation;
	/**
	 * List of event names to exempt from the check.
	 */
	ignore?: string[];
	/**
	 * List of tag names whose events should not be checked.
	 */
	ignoreTags?: string[];
}
export interface UseVueConsistentPropNameCasingOptions {
	/**
	 * The casing that prop names must follow. If omitted, prop names must be in camelCase.
	 */
	casing?: PropNameCasing;
	/**
	 * List of prop names to exempt from the check.
	 */
	ignore?: string[];
}
export interface UseVueConsistentVForDelimiterOptions {
	/**
	 * The word to use between the item and the list in `v-for` directives:
	 * `"in"` or `"of"`. Defaults to `"in"`.
	 */
	delimiter?: VueVForDelimiter;
}
export interface UseVueConsistentVOnHandlerStyleOptions {
	/**
	 * The handler style to enforce in `v-on` directives.
	 * If omitted, `"methodOrInlineFunction"` is used.
	 */
	style?: VueVOnHandlerStyle;
}
export interface UseVueConsistentVSlotStyleOptions {
	/**
	 * Preferred style for the default slot when `v-slot` is placed directly on a component,
	 * as in `<MyComponent v-slot="props">`.
	 * If omitted, `"v-slot"` is preferred.
	 */
	atComponent?: VueSlotStyle;
	/**
	 * Preferred style for the default slot on a `<template>` element,
	 * as in `<template #default>`.
	 * If omitted, `"shorthand"` is preferred.
	 */
	default?: VueSlotStyle;
	/**
	 * Preferred style for named slots, as in `<template #header>`.
	 * If omitted, `"shorthand"` is preferred.
	 */
	named?: VueNamedSlotStyle;
}
export type UseVueDefaultExportOptions = {};
export type UseVueDefaultPropOptions = {};
export type UseVueDefineOptionsOptions = {};
export type UseVueDefinePropsDestructuringOptions = {};
export type UseVueEmitValidatorOptions = {};
export type UseVueEmitsValidatorReturnOptions = {};
export type UseVueExposeOptions = {};
export interface UseVueMacroVariableNameOptions {
	/**
	 * The required name of the variable that stores the result of `defineEmits()`.
	 * Defaults to `emit`.
	 */
	defineEmits?: string;
	/**
	 * The required name of the variable that stores the result of `defineProps()`.
	 * Defaults to `props`.
	 */
	defineProps?: string;
	/**
	 * The required name of the variable that stores the result of `defineSlots()`.
	 * Defaults to `slots`.
	 */
	defineSlots?: string;
	/**
	 * The required name of the variable that stores the result of `useAttrs()`.
	 * Defaults to `attrs`.
	 */
	useAttrs?: string;
	/**
	 * The required name of the variable that stores the result of `useSlots()`.
	 * Defaults to `slots`.
	 */
	useSlots?: string;
}
export type UseVueMatchingComponentFileNameOptions = {};
export type UseVueOneComponentPerFileOptions = {};
export type UseVuePropTypeConstructorOptions = {};
export interface UseVueRegisteredComponentNameCasingOptions {
	/**
	 * The casing that the names of components registered in the `components` option must
	 * follow. If omitted, names must be in PascalCase.
	 */
	casing?: RegisteredComponentNameCasing;
}
export type UseVueRenderReturnOptions = {};
export type UseVueSeparateStaticClassOptions = {};
export type UseVueSingleEventPayloadOptions = {};
export interface UseVueSlotNameCasingOptions {
	/**
	 * The casing that slot names must follow. If omitted, slot names must be in camelCase.
	 */
	casing?: SlotNameCasing;
}
export type UseVueSlotsAsFunctionsOptions = {};
export type UseVueTemplateRefOptions = {};
export type UseVueToggleInsideTransitionOptions = {};
export type UseVueTypedObjectPropsOptions = {};
export type UseVueTypedPropsOptions = {};
export type UseVueTypedRefOptions = {};
export type UseVueVModelOptions = {};
export type UseVueVOnExactOptions = {};
export type UseVueValidAttributeNameOptions = {};
export type UseVueValidDefaultPropOptions = {};
export type UseVueValidDefineEmitsOptions = {};
export type UseVueValidDefineOptionsOptions = {};
export type UseVueValidDefinePropsOptions = {};
export type UseVueValidNextTickOptions = {};
export type UseVueValidVIsOptions = {};
export type UseVueValidVMemoOptions = {};
export type UseVueValidVModelOptions = {};
export type UseVueValidVShowOptions = {};
export type UseVueValidVSlotOptions = {};
export type UseWhileLoopConditionOptions = {};
export type NoAccumulatingSpreadOptions = {};
export type NoAwaitInLoopsOptions = {};
export type NoBarrelFileOptions = {};
export type NoDeleteOptions = {};
export type NoDynamicNamespaceImportAccessOptions = {};
export type NoImgElementOptions = {};
export type NoJsxPropsBindOptions = {};
export type NoNamespaceImportOptions = {};
export type NoReExportAllOptions = {};
export type NoSyncScriptsOptions = {};
export type NoUnwantedPolyfillioOptions = {};
export type UseDomNodeTextContentOptions = {};
export type UseGoogleFontPreconnectOptions = {};
export type UseSolidForComponentOptions = {};
export type UseTopLevelRegexOptions = {};
export type UseVueVaporOptions = {};
export interface NoBlankTargetOptions {
	/**
	 * List of domains where `target="_blank"` is allowed without
	 * `rel="noopener"`.
	 */
	allowDomains?: string[];
	/**
	 * Whether `noreferrer` is allowed in addition to `noopener`.
	 */
	allowNoReferrer?: boolean;
}
export type NoDangerouslySetInnerHtmlOptions = {};
export type NoDangerouslySetInnerHtmlWithChildrenOptions = {};
export type NoGlobalEvalOptions = {};
export type NoScriptUrlOptions = {};
export interface NoSecretsOptions {
	/**
	 * Set entropy threshold (default is 41).
	 */
	entropyThreshold?: number;
}
export type UseIframeSandboxOptions = {};
export type NoCommonJsOptions = {};
export type NoContinueOptions = {};
export type NoDefaultExportOptions = {};
export type NoDescendingSpecificityOptions = {};
export type NoDoneCallbackOptions = {};
export type NoEnumOptions = {};
export interface NoExcessiveClassesPerFileOptions {
	/**
	 * The maximum number of classes allowed in a file.
	 */
	maxClasses?: number;
}
export interface NoExcessiveLinesPerFileOptions {
	/**
	 * The maximum number of lines allowed in a file.
	 */
	maxLines?: number;
	/**
	 * When this option is set to `true`, blank lines are not counted towards the maximum line limit.
	 */
	skipBlankLines?: boolean;
}
export type NoExportedImportsOptions = {};
export type NoHeadElementOptions = {};
export type NoHexColorsOptions = {};
export type NoImplicitBooleanOptions = {};
export interface NoIncrementDecrementOptions {
	/**
	 * Allows unary operators ++ and -- in the afterthought (final expression) of a for loop.
	 */
	allowForLoopAfterthoughts?: boolean;
}
export type NoInferrableTypesOptions = {};
export type NoInlineStylesOptions = {};
export interface NoJsxLiteralsOptions {
	/**
	 * An array of strings that won't trigger the rule. Surrounding whitespace is ignored.
	 */
	allowedStrings?: string[];
	/**
	 * When enabled, strings inside props are always ignored
	 */
	ignoreProps?: boolean;
	/**
	 * When enabled, also flag string literals inside JSX expressions and attributes
	 */
	noStrings?: boolean;
}
export type NoMagicNumbersOptions = {};
export type NoMultiAssignOptions = {};
export type NoMultilineStringOptions = {};
export type NoNamespaceOptions = {};
export type NoNegationElseOptions = {};
export type NoNestedTernaryOptions = {};
export type NoNonNullAssertionOptions = {};
export interface NoParameterAssignOptions {
	/**
	 * Whether to report an error when a dependency is listed in the dependencies array but isn't used. Defaults to `allow`.
	 */
	propertyAssignment?: PropertyAssignmentMode;
}
export type NoParameterPropertiesOptions = {};
export type NoPlaywrightElementHandleOptions = {};
export type NoPlaywrightEvalOptions = {};
export type NoPlaywrightWaitForSelectorOptions = {};
export type NoProcessEnvOptions = {};
export type NoReactNativeLiteralColorsOptions = {};
export interface NoRestrictedGlobalsOptions {
	/**
	 * A list of names that should trigger the rule
	 */
	deniedGlobals?: Record<string, string>;
}
export interface NoRestrictedImportsOptions {
	/**
	 * A list of import paths that should trigger the rule.
	 */
	paths?: Record<string, Paths>;
	/**
	 * gitignore-style patterns that should trigger the rule.
	 */
	patterns?: Patterns[];
}
export interface NoRestrictedTypesOptions {
	types?: Record<string, CustomRestrictedType>;
}
export interface NoRootTypeOptions {
	/**
	 * A list of disallowed root types (e.g. "mutation" and/or "subscription").
	 * The values of the list are case-insensitive.
	 */
	disallow?: string[];
}
export type NoShoutyConstantsOptions = {};
export type NoSubstrOptions = {};
export type NoTernaryOptions = {};
export type NoTopLevelLiteralsOptions = {};
export type NoUnusedTemplateLiteralOptions = {};
export type NoUselessElseOptions = {};
export type NoValueAtRuleOptions = {};
export type NoVueOptionsApiOptions = {};
export type NoYodaExpressionOptions = {};
export type UseArrayLiteralsOptions = {};
export type UseAsConstAssertionOptions = {};
export type UseAtIndexOptions = {};
export type UseBlockStatementsOptions = {};
export type UseCollapsedElseIfOptions = {};
export type UseCollapsedIfOptions = {};
export interface UseComponentExportOnlyModulesOptions {
	/**
	 * Allows the export of constants. This option is for environments that support it, such as [Vite](https://vitejs.dev/)
	 */
	allowConstantExport?: boolean;
	/**
	 * A list of names that can be additionally exported from the module This option is for exports that do not hinder [React Fast Refresh](https://github.com/facebook/react/tree/main/packages/react-refresh), such as [`meta` in Remix](https://remix.run/docs/en/main/route/meta)
	 */
	allowExportNames?: string[];
}
export interface UseConsistentArrayTypeOptions {
	syntax?: ConsistentArrayType;
}
/**
 * Options for the `useConsistentArrowReturn` rule.
 */
export interface UseConsistentArrowReturnOptions {
	/**
	 * Determines whether the rule enforces a consistent style when the return value is an object literal.
	 *
	 * This option is only applicable when used in conjunction with the `asNeeded` option.
	 */
	requireForObjectLiteral?: boolean;
	/**
	 * The style to enforce for arrow function return statements.
	 */
	style?: UseConsistentArrowReturnStyle;
}
export type UseConsistentBuiltinInstantiationOptions = {};
export type UseConsistentCurlyBracesOptions = {};
export type UseConsistentEnumValueTypeOptions = {};
export interface UseConsistentGraphqlDescriptionsOptions {
	/**
	 * The description style to enforce. Defaults to "block"
	 */
	style?: UseConsistentGraphqlDescriptionsStyle;
}
export interface UseConsistentMemberAccessibilityOptions {
	/**
	 * The kind of accessibility you want to enforce. Default to "noPublic"
	 */
	accessibility?: Accessibility;
}
/**
 * Options type for `useConsistentMethodSignatures`.
 */
export interface UseConsistentMethodSignaturesOptions {
	/**
	 * The style of method signatures whose usage will be enforced.
	 *
	 * Default: "property"
	 */
	style?: MethodSignatureStyle;
}
export interface UseConsistentObjectDefinitionsOptions {
	/**
	 * The preferred syntax to enforce.
	 */
	syntax?: ObjectPropertySyntax;
}
/**
 * Options for the `useConsistentTestIt` rule
 */
export interface UseConsistentTestItOptions {
	/**
	 * The function to use for top-level tests (outside describe blocks).
	 * Default: `"it"`
	 */
	function?: TestFunctionKind;
	/**
	 * The function to use for tests inside describe blocks.
	 * Default: `"it"`
	 */
	withinDescribe?: TestFunctionKind;
}
export interface UseConsistentTypeDefinitionsOptions {
	style?: ConsistentTypeDefinition;
}
export type UseConstOptions = {};
export type UseDefaultParameterLastOptions = {};
export type UseDefaultSwitchClauseOptions = {};
export type UseDeprecatedReasonOptions = {};
export interface UseDestructuringOptions {
	assignmentExpression?: DestructuringConfig;
	variableDeclarator?: DestructuringConfig;
}
export interface UseDomQuerySelectorOptions {
	/**
	 * A list of receiver identifiers to ignore.
	 *
	 * In the expression `document.querySelector('div')`, the receiver is `document`.
	 */
	ignore?: string[];
}
export type UseEnumInitializersOptions = {};
/**
 * Options for the `useErrorCause` rule.
 */
export interface UseErrorCauseOptions {
	/**
	 * When set to `true`, the rule requires that `catch` clauses have a parameter.
	 */
	requireCatchParameter?: boolean;
}
export type UseExplicitLengthCheckOptions = {};
export type UseExponentiationOperatorOptions = {};
export interface UseExportTypeOptions {
	/**
	 * The style to apply when exporting types. Default to "auto".
	 */
	style?: UseExportTypeStyle;
}
export type UseExportsLastOptions = {};
export interface UseFilenamingConventionOptions {
	/**
	 * Allowed cases for file names.
	 */
	filenameCases?: FilenameCases;
	/**
	 * Regular expression to enforce
	 */
	match?: Regex;
	/**
	 * If `false`, then non-ASCII characters are allowed.
	 */
	requireAscii?: boolean;
	/**
	 * If `false`, then consecutive uppercase are allowed in _camel_ and _pascal_ cases.
	 * This does not affect other [Case].
	 */
	strictCase?: boolean;
}
export type UseForOfOptions = {};
export type UseFragmentSyntaxOptions = {};
export type UseGlobalThisOptions = {};
export type UseGraphqlNamingConventionOptions = {};
export type UseGroupedAccessorPairsOptions = {};
export interface UseImportTypeOptions {
	/**
	 * The style to apply when importing types. Default to "auto".
	 */
	style?: UseImportTypeStyle;
}
export type UseImportsFirstOptions = {};
export interface UseInputNameOptions {
	/**
	 * Check that the input type name follows the convention <mutationName>Input
	 */
	checkInputType?: CheckInputType;
}
export type UseLiteralEnumMembersOptions = {};
export type UseLoneExecutableDefinitionOptions = {};
export type UseNamedCaptureGroupOptions = {};
/**
 * Rule's options.
 */
export interface UseNamingConventionOptions {
	/**
	 * Custom conventions.
	 */
	conventions?: Convention[];
	/**
	 * If `false`, then non-ASCII characters are allowed.
	 */
	requireAscii?: boolean;
	/**
	 * If `false`, then consecutive uppercase are allowed in _camel_ and _pascal_ cases.
	 * This does not affect other [Case].
	 */
	strictCase?: boolean;
}
export type UseNodeAssertStrictOptions = {};
export type UseNodejsImportProtocolOptions = {};
export type UseNumberNamespaceOptions = {};
export interface UseNumericSeparatorsOptions {
	/**
	 * Options for binary literals (e.g., `0b1010_0001`).
	 */
	binary?: NumericLiteralSeparatorOptions;
	/**
	 * Options for decimal literals (e.g., `1_234_567`).
	 */
	decimal?: NumericLiteralSeparatorOptions;
	/**
	 * Options for hexadecimal literals (e.g., `0xAB_CD`).
	 */
	hexadecimal?: NumericLiteralSeparatorOptions;
	/**
	 * Options for octal literals (e.g., `0o1234_5670`).
	 */
	octal?: NumericLiteralSeparatorOptions;
}
export type UseObjectSpreadOptions = {};
export type UseReactFunctionComponentsOptions = {};
export interface UseReadonlyClassPropertiesOptions {
	/**
	 * When `true`, the keywords `public`, `protected`, and `private` are analyzed by the rule.
	 */
	checkAllProperties?: boolean;
}
export type UseReduceTypeParameterOptions = {};
export interface UseSelfClosingElementsOptions {
	ignoreHtmlElements?: boolean;
}
export type UseShorthandAssignOptions = {};
export type UseShorthandFunctionTypeOptions = {};
export type UseSingleVarDeclaratorOptions = {};
export type UseSpreadOverApplyOptions = {};
export type UseSymbolDescriptionOptions = {};
export type UseTemplateOptions = {};
export type UseTestHooksInOrderOptions = {};
export type UseTestHooksOnTopOptions = {};
/**
 * Options for the `useThisInClassMethods` rule.
 */
export interface UseThisInClassMethodsOptions {
	/**
	 * Whether members of classes with an `implements` clause should be ignored.
	 *
	 * Defaults to `"none"`, which means implemented classes are checked like any other class.
	 * Use `"all"` to ignore every eligible member in such classes, or `"public-fields"`
	 * to ignore only public members in them.
	 */
	ignoreClassesWithImplements?: IgnoreClassesWithImplements;
	/**
	 * Method names that should be ignored by the rule.
	 *
	 * Defaults to `[]`.
	 */
	ignoreMethods?: string[];
	/**
	 * Whether methods marked with `override` should be ignored.
	 *
	 * Defaults to `false`.
	 */
	ignoreOverrideMethods?: boolean;
}
export type UseThrowNewErrorOptions = {};
export type UseThrowOnlyErrorOptions = {};
export type UseTrimStartEndOptions = {};
export type UseUnicodeRegexOptions = {};
export interface UseUnifiedTypeSignaturesOptions {
	/**
	 * Whether to ignore overloads with different JSDoc comments.
	 */
	ignoreDifferentJsDoc?: boolean;
	/**
	 * Whether to ignore overloads with differently named parameters.
	 */
	ignoreDifferentlyNamedParameters?: boolean;
}
export type UseVarsOnTopOptions = {};
export interface UseVueConsistentDefinePropsDeclarationOptions {
	style?: DeclarationStyle;
}
export interface UseVueConsistentVBindStyleOptions {
	/**
	 * Preferred style for `v-bind` usage: "shorthand" or "longhand".
	 * If omitted, shorthand is preferred.
	 */
	style?: VueDirectiveStyle;
}
export interface UseVueConsistentVOnStyleOptions {
	/**
	 * Preferred style for `v-on` usage: "shorthand" or "longhand".
	 * If omitted, shorthand is preferred.
	 */
	style?: VueDirectiveStyle2;
}
export interface UseVueDefineMacrosOrderOptions {
	/**
	 * The order of the Vue define macros.
	 */
	order?: string[];
}
export interface UseVueHyphenatedAttributesOptions {
	/**
	 * List of attribute names to ignore when checking for uppercase letters.
	 */
	ignore?: string[];
	/**
	 * List of HTML tags whose attributes should not be checked for uppercase letters.
	 */
	ignoreTags?: string[];
}
export interface UseVueMultiWordComponentNamesOptions {
	/**
	 * Component names to ignore (allowed to be single-word).
	 */
	ignores?: string[];
}
export type UseVueNextTickPromiseOptions = {};
export type NoAlertOptions = {};
export type NoApproximativeNumericConstantOptions = {};
export type NoArrayIndexKeyOptions = {};
export type NoAssignInExpressionsOptions = {};
export type NoAsyncPromiseExecutorOptions = {};
export type NoBiomeFirstExceptionOptions = {};
export interface NoBitwiseOperatorsOptions {
	/**
	 * Allows a list of bitwise operators to be used as exceptions.
	 */
	allow?: string[];
}
export type NoCatchAssignOptions = {};
export type NoClassAssignOptions = {};
export type NoCommentTextOptions = {};
export type NoCompareNegZeroOptions = {};
export type NoConditionalExpectOptions = {};
export interface NoConfusingLabelsOptions {
	/**
	 * A list of (non-confusing) labels that should be allowed
	 */
	allowedLabels?: string[];
}
export type NoConfusingVoidTypeOptions = {};
export interface NoConsoleOptions {
	/**
	 * Allowed calls on the console object.
	 */
	allow?: string[];
}
export type NoConstEnumOptions = {};
export type NoConstantBinaryExpressionsOptions = {};
export type NoControlCharactersInRegexOptions = {};
export type NoDebuggerOptions = {};
export type NoDeprecatedImportsOptions = {};
export interface NoDeprecatedMediaTypeOptions {
	/**
	 * Media types to allow (case-insensitive).
	 */
	allow?: string[];
}
export type NoDocumentCookieOptions = {};
export type NoDocumentImportInPageOptions = {};
export interface NoDoubleEqualsOptions {
	/**
	 * If `true`, an exception is made when comparing with `null`, as it's often relied on to check
	 * both for `null` or `undefined`.
	 *
	 * If `false`, no such exception will be made.
	 */
	ignoreNull?: boolean;
}
export interface NoDrizzleDeleteWithoutWhereOptions {
	/**
	 * List of variable names to consider as Drizzle ORM instances.
	 */
	drizzleObjectName?: string[];
}
export interface NoDrizzleUpdateWithoutWhereOptions {
	/**
	 * List of variable names to consider as Drizzle ORM instances.
	 */
	drizzleObjectName?: string[];
}
export type NoDuplicateAtImportRulesOptions = {};
export type NoDuplicateCaseOptions = {};
export type NoDuplicateClassMembersOptions = {};
export type NoDuplicateCustomPropertiesOptions = {};
export type NoDuplicateDependenciesOptions = {};
export type NoDuplicateElseIfOptions = {};
export type NoDuplicateEnumValuesOptions = {};
export type NoDuplicateFieldsOptions = {};
export type NoDuplicateFontNamesOptions = {};
export type NoDuplicateGraphqlOperationNameOptions = {};
export type NoDuplicateJsxPropsOptions = {};
export type NoDuplicateObjectKeysOptions = {};
export type NoDuplicateParametersOptions = {};
export type NoDuplicatePropertiesOptions = {};
export type NoDuplicateSelectorsOptions = {};
export type NoDuplicateSelectorsKeyframeBlockOptions = {};
export type NoDuplicateTestHooksOptions = {};
export type NoDuplicatedSpreadPropsOptions = {};
export type NoEmptyBlockOptions = {};
export type NoEmptyBlockStatementsOptions = {};
export type NoEmptyInterfaceOptions = {};
export type NoEmptyObjectKeysOptions = {};
export interface NoEmptySourceOptions {
	/**
	 * Whether comments are considered meaningful
	 */
	allowComments?: boolean;
}
export type NoEqualsToNullOptions = {};
export type NoEvolvingTypesOptions = {};
export type NoExplicitAnyOptions = {};
export type NoExportsInTestOptions = {};
export type NoExtraNonNullAssertionOptions = {};
export type NoFallthroughSwitchClauseOptions = {};
export type NoFocusedTestsOptions = {};
export type NoForInOptions = {};
export type NoFunctionAssignOptions = {};
export type NoGlobalAssignOptions = {};
export type NoGlobalIsFiniteOptions = {};
export type NoGlobalIsNanOptions = {};
export type NoHeadImportInDocumentOptions = {};
export type NoIdenticalTestTitleOptions = {};
export type NoImplicitAnyLetOptions = {};
export type NoImportAssignOptions = {};
export interface NoImportCyclesOptions {
	/**
	 * Ignores type-only imports when finding an import cycle. A type-only import (`import type`)
	 * will be removed by the compiler, so it cuts an import cycle at runtime. Note that named type
	 * imports (`import { type Foo }`) aren't considered as type-only because it's not removed by
	 * the compiler if the `verbatimModuleSyntax` option is enabled. Enabled by default.
	 */
	ignoreTypes?: boolean;
}
export type NoImportantInKeyframeOptions = {};
export type NoIrregularWhitespaceOptions = {};
export type NoJsxLeakedDollarOptions = {};
export type NoLabelVarOptions = {};
export type NoLeakedRenderOptions = {};
export type NoLoopFuncOptions = {};
export type NoMisleadingCharacterClassOptions = {};
export type NoMisleadingInstantiatorOptions = {};
export type NoMisplacedAssertionOptions = {};
export type NoMisrefactoredShorthandAssignOptions = {};
export type NoNestedPromisesOptions = {};
export type NoNonNullAssertedOptionalChainOptions = {};
export type NoOctalEscapeOptions = {};
export type NoParametersOnlyUsedInRecursionOptions = {};
export type NoPlaywrightForceOptionOptions = {};
export type NoPlaywrightNetworkidleOptions = {};
export type NoPlaywrightPagePauseOptions = {};
export type NoPlaywrightWaitForNavigationOptions = {};
export type NoPlaywrightWaitForTimeoutOptions = {};
export type NoProtoOptions = {};
export type NoPrototypeBuiltinsOptions = {};
export interface NoQuickfixBiomeOptions {
	/**
	 * A list of additional JSON files that should be checked.
	 */
	additionalPaths?: string[];
}
export type NoReactForwardRefOptions = {};
export type NoReactNativeDeepImportsOptions = {};
export type NoReactSpecificPropsOptions = {};
export type NoReactStringRefsOptions = {};
export type NoRedeclareOptions = {};
export type NoRedundantUseStrictOptions = {};
export type NoReturnAssignOptions = {};
export type NoSelfCompareOptions = {};
export interface NoShadowOptions {
	/**
	 * Ignore parameter names in function type annotations.
	 *
	 * Function type parameters (e.g. `(x: string) => void`) only create
	 * bindings within the type scope and rarely cause confusion.
	 *
	 * Defaults to `true`.
	 */
	ignoreFunctionTypeParameterNameValueShadow?: boolean;
	/**
	 * Ignore cases where a type and a value share the same name.
	 *
	 * Types and values live in separate namespaces in TypeScript, so a
	 * variable named `Foo` and a `type Foo` cannot collide at runtime.
	 *
	 * Defaults to `true`.
	 */
	ignoreTypeValueShadow?: boolean;
}
export type NoShadowRestrictedNamesOptions = {};
export type NoShorthandPropertyOverridesOptions = {};
export type NoSkippedTestsOptions = {};
export type NoSparseArrayOptions = {};
export type NoSuspiciousSemicolonInJsxOptions = {};
export type NoTemplateCurlyInStringOptions = {};
export type NoThenPropertyOptions = {};
export type NoTsIgnoreOptions = {};
export type NoUnassignedVariablesOptions = {};
export interface NoUndeclaredEnvVarsOptions {
	/**
	 * Environment variables that should always be allowed.
	 * Use this to specify environment variables that are always available
	 * in your environment, even when not declared in turbo.json.
	 * Supports regular expressions, e.g. `["MY_ENV_.*"]`.
	 */
	allowedEnvVars?: Regex[];
}
export interface NoUnknownAtRulesOptions {
	/**
	 * A list of unknown at-rule names to ignore (case-insensitive).
	 */
	ignore?: string[];
}
export interface NoUnknownAttributeOptions {
	ignore?: string[];
}
export type NoUnnecessaryConditionsOptions = {};
export type NoUnsafeDeclarationMergingOptions = {};
export type NoUnsafeNegationOptions = {};
export interface NoUntrustedLicensesOptions {
	/**
	 * Additional license identifiers to trust, beyond valid SPDX identifiers.
	 *
	 * Useful for custom or proprietary licenses that are not part of the SPDX
	 * standard but are acceptable in your project.
	 */
	allow?: string[];
	/**
	 * License identifiers to explicitly deny, even if they are valid SPDX identifiers.
	 *
	 * Use this to block specific licenses that your project or organization can't use (e.g.,
	 * copyleft licenses in a proprietary project).
	 */
	deny?: string[];
	/**
	 * When `true`, deprecated SPDX license identifiers are accepted.
	 * When `false`, deprecated licenses are flagged as untrusted.
	 * Defaults to `false`.
	 */
	ignoreDeprecated?: boolean;
	/**
	 * When `true`, only licenses recognized as free/libre by the Free Software
	 * Foundation (FSF) are trusted. Licenses in the `allow` list bypass this check.
	 * Defaults to `false`.
	 */
	requireFsfLibre?: boolean;
	/**
	 * When `true`, only licenses approved by the Open Source Initiative (OSI)
	 * are trusted. Licenses in the `allow` list bypass this check.
	 * Defaults to `false`.
	 */
	requireOsiApproved?: boolean;
}
export type NoUnusedExpressionsOptions = {};
export type NoUselessEscapeInStringOptions = {};
export type NoUselessRegexBackrefsOptions = {};
export type NoVarOptions = {};
export type NoVueArrowFuncInWatchOptions = {};
export type NoWithOptions = {};
export type UseAdjacentOverloadSignaturesOptions = {};
export type UseArraySortCompareOptions = {};
export type UseAwaitOptions = {};
/**
 * Options for the `useBaseline` rule.
 */
export interface UseBaselineOptions {
	/**
	 * CSS at-rules to exclude from checking (without `@`, case-insensitive).
	 */
	allowAtRules?: string[];
	/**
	 * CSS value functions to exclude from checking (case-insensitive).
	 */
	allowFunctions?: string[];
	/**
	 * CSS media conditions to exclude from checking (case-insensitive).
	 */
	allowMediaConditions?: string[];
	/**
	 * CSS properties to exclude from checking (case-insensitive).
	 */
	allowProperties?: string[];
	/**
	 * CSS property values to exclude from checking (maps property name to allowed values, case-insensitive).
	 */
	allowPropertyValues?: Record<string, string[]>;
	/**
	 * CSS pseudo-selectors to exclude from checking (without `:` or `::`, case-insensitive).
	 */
	allowSelectors?: string[];
	/**
	 * The availability level to target. Defaults to `"widely"`.
	 */
	available?: AvailabilityTarget;
}
export type UseBiomeIgnoreFolderOptions = {};
export type UseDefaultSwitchClauseLastOptions = {};
export interface UseDeprecatedDateOptions {
	argumentName?: string;
}
export type UseErrorMessageOptions = {};
export type UseExpectOptions = {};
export type UseGetterReturnOptions = {};
export type UseGoogleFontDisplayOptions = {};
export type UseGuardForInOptions = {};
export type UseIsArrayOptions = {};
export interface UseIterableCallbackReturnOptions {
	/**
	 * When `true`, allows callbacks in methods that require a return value
	 * (e.g. `map`, `filter`) to implicitly return `undefined` via `return;`.
	 */
	allowImplicit?: boolean;
	/**
	 * When `true`, the rule reports `forEach` callbacks that return a value (default behaviour).
	 * When `false` or unset, such callbacks are ignored.
	 */
	checkForEach?: boolean;
}
export type UseNamespaceKeywordOptions = {};
export type UseNumberToFixedDigitsArgumentOptions = {};
export interface UseRequiredScriptsOptions {
	/**
	 * List of script names that must be present in package.json
	 */
	requiredScripts?: string[];
}
export type UseScopedStylesOptions = {};
export type UseStaticResponseMethodsOptions = {};
export type UseStrictModeOptions = {};
export type ImportGroup = null | GroupMatcher | GroupMatcher[];
export type Visibility = "public" | "package" | "private";
/**
 * Elements to restrict. Each key is the element name, and the value is the message to show when the element is used.
 */
export type CustomRestrictedElements = Record<string, string>;
export type DependencyAvailability = boolean | string[];
export interface NoUnusedVariablesOptionsIgnore {
	/**
	 * An array of identifiers to ignore. Use "*" to ignore all identifiers.
	 */
	"*"?: string[];
	/**
	 * An array of class names to ignore. Use "*" to ignore all identifiers.
	 */
	class?: string[];
	/**
	 * An array of function names to ignore. Use "*" to ignore all identifiers.
	 */
	function?: string[];
	/**
	 * An array of interface names to ignore. Use "*" to ignore all identifiers.
	 */
	interface?: string[];
	/**
	 * An array of type aliases to ignore. Use "*" to ignore all identifiers.
	 */
	typeAlias?: string[];
	/**
	 * An array of type parameters to ignore. Use "*" to ignore all identifiers.
	 */
	typeParameter?: string[];
	/**
	 * An array of variable names to ignore. Use "*" to ignore all identifiers.
	 */
	variable?: string[];
}
export interface Hook {
	/**
	 * The "position" of the closure function, starting from zero.
	 *
	 * For example, for React's `useEffect()` hook, the closure index is 0.
	 */
	closureIndex?: number;
	/**
	 * The "position" of the array of dependencies, starting from zero.
	 *
	 * For example, for React's `useEffect()` hook, the dependencies index is 1.
	 */
	dependenciesIndex?: number;
	/**
	 * The name of the hook.
	 */
	name?: string;
	/**
	 * Whether the result of the hook is stable.
	 *
	 * Set to `true` to mark the identity of the hook's return value as stable,
	 * or use a number/an array of numbers to mark the "positions" in the
	 * return array as stable.
	 *
	 * For example, for React's `useRef()` hook the value would be `true`,
	 * while for `useState()` it would be `[1]`.
	 */
	stableResult?: StableHookResult;
}
/**
 * An operator that compares an attribute's value in an attribute selector.
 */
export type AttributeMatcherOperator = "=" | "~=" | "|=" | "^=" | "$=" | "*=";
/**
 * A symbol that joins two compound selectors.
 */
export type SelectorCombinator = " " | ">" | "+" | "~" | "||";
export type InstanceofBuiltinsStrategy = "loose" | "strict";
export interface RestrictedPropertyEntry {
	/**
	 * Objects that are allowed when `property` is restricted globally.
	 *
	 * Example:
	 * `{ "property": "__defineGetter__", "allowObjects": ["Object"] }`
	 */
	allowObjects?: string[];
	/**
	 * Properties that are allowed when `object` is restricted globally.
	 *
	 * Example:
	 * `{ "object": "arguments", "allowProperties": ["length"] }`
	 */
	allowProperties?: string[];
	/**
	 * Optional custom note appended to the diagnostic.
	 */
	message?: string;
	/**
	 * Object name to restrict.
	 *
	 * Example: `"require"` or `"Object"`.
	 */
	object?: string;
	/**
	 * Property name to restrict.
	 *
	 * Example: `"ensure"` or `"__defineGetter__"`.
	 */
	property?: string;
}
export type TailwindUtilityCategory =
	| "color"
	| "typography"
	| "spacing"
	| "shape"
	| "effects"
	| "motion"
	| "layout";
/**
 * The message and replacement of a restricted class or variant.
 */
export type TailwindRestriction = string | TailwindRestrictionOptions;
export interface TailwindComponentAllowance {
	/**
	 * Instructions on how to fix the problem, shown in diagnostics for the matching
	 * components in place of the default advice.
	 */
	advice?: string;
	/**
	 * Categories allowed on the matching components. Defaults to an empty list.
	 */
	categories?: TailwindUtilityCategory[];
	/**
	 * Exact classes, including variants and modifiers. Defaults to an empty list.
	 */
	classes?: string[];
	/**
	 * An exact component name, an array of names, or `"*"` for all components.
	 */
	components: TailwindAllowedComponents;
}
export type TripleSlashReferenceUsage = "always" | "never";
export type TripleSlashTypesReferenceUsage =
	"always" | "never" | "preferImport";
export interface RestrictedFunction {
	/**
	 * The message to show in place of the default message.
	 */
	message?: string;
	/**
	 * The module that exports the function, written as it appears in the `import` statement.
	 */
	module: string;
	/**
	 * The name the function is exported as, or a list of names that leads to the function
	 * through the module's exports. Defaults to `"default"`, the module's default export.
	 */
	path?: RestrictedFunctionPath;
}
/**
 * A component option that must not be used: either its path alone, or its
 * path with a custom message.
 */
export type RestrictedComponentOption =
	ComponentOptionPath | RestrictedComponentOptionWithMessage;
export interface RestrictedVOnListener {
	/**
	 * The element or component name the entry applies to, such as `"MyButton"`.
	 * When omitted, the entry applies to all elements.
	 */
	element?: string;
	/**
	 * The event name to restrict, such as `"click"` for `@click` and `v-on:click`.
	 *
	 * When omitted, the entry restricts `v-on` used without an event name, such as
	 * `v-on="handlers"`.
	 */
	event?: string;
	/**
	 * A custom message shown in the diagnostic.
	 */
	message?: string;
	/**
	 * Modifiers that must all be present for the entry to apply, such as `["prevent"]`
	 * for `@click.prevent`.
	 */
	modifiers?: string[];
}
/**
 * The checks for one top-level block.
 */
export interface BlockLangOptions {
	/**
	 * When `true`, the block may also omit the `lang` attribute.
	 *
	 * Only applies when `lang` is set. Defaults to `false`.
	 */
	allowNoLang?: boolean;
	/**
	 * The values allowed for the `lang` attribute of the block, such as `["ts"]`.
	 *
	 * When set, it must contain at least one value. Values must match exactly,
	 * so `"ts"` doesn't allow `lang="TS"`. When omitted, the `lang` attribute
	 * of the block isn't checked.
	 */
	lang?: string[];
	/**
	 * When `true`, every component must contain at least one block with this
	 * tag name.
	 *
	 * Works with or without `lang`. Defaults to `false`.
	 */
	required?: boolean;
}
export type BooleanPropMode = "implicit" | "explicit";
/**
 * Where a default-exported function or class is declared.
 */
export type DefaultExportStyle = "inline" | "separate" | "ignore";
export type FontWeightNotation = "numeric" | "namedWherePossible";
/**
 * The required form for function definitions: `"expression"` or `"declaration"`.
 */
export type FunctionStyle = "expression" | "declaration";
export type GenericConstructorStyle = "constructor" | "typeAnnotation";
export type IndexedObjectStyle = "record" | "indexSignature";
export type JsonFileReadAs = "string" | "buffer";
export type LightnessNotation = "percentage" | "number";
export type NormalizationForm = "NFC" | "NFD" | "NFKC" | "NFKD";
export type UnicodeBom = "always" | "never";
export type UseLogicalPropertiesDirection = "ltr" | "rtl";
export type IgnorePrimitives =
	| boolean
	| { bigint?: boolean; boolean?: boolean; number?: boolean; string?: boolean };
/**
 * Controls which functions React Compiler analyzes.
 */
export type CompilationMode = "infer" | "annotation" | "all";
export type ComponentDefinitionStyle =
	"functionDeclaration" | "functionExpression" | "arrowFunction";
/**
 * One position in the configured block order.
 */
export type BlockOrderEntry = string | string[];
export type BooleanPropStyle = "shorthand" | "longhand";
export type DefineEmitsDeclarationStyle = "type" | "typeLiteral" | "runtime";
export type EventHyphenation = "always" | "never";
export type PropNameCasing = "camelCase" | "snake_case";
export type VueVForDelimiter = "in" | "of";
/**
 * A style of event handler in a `v-on` directive.
 */
export type VueVOnHandlerStyle =
	"methodOrInlineFunction" | "methodOrInline" | "inlineFunction" | "inline";
/**
 * How a default slot is written.
 */
export type VueSlotStyle = "shorthand" | "longhand" | "v-slot";
/**
 * How a named slot is written.
 */
export type VueNamedSlotStyle = "shorthand" | "longhand";
export type RegisteredComponentNameCasing =
	"PascalCase" | "camelCase" | "kebab-case";
export type SlotNameCasing = "camelCase" | "kebab-case" | "singleword";
/**
 * Specifies whether property assignments on function parameters are allowed or denied.
 */
export type PropertyAssignmentMode = "allow" | "deny";
export type Paths = string | PathOptions;
export type Patterns = PatternOptions;
export type CustomRestrictedType = string | CustomRestrictedTypeOptions;
export type ConsistentArrayType = "shorthand" | "generic";
export type UseConsistentArrowReturnStyle = "asNeeded" | "always" | "never";
/**
 * The GraphQL description style to enforce.
 */
export type UseConsistentGraphqlDescriptionsStyle = "block" | "inline";
export type Accessibility = "noPublic" | "explicit" | "none";
export type MethodSignatureStyle = "property" | "method";
export type ObjectPropertySyntax = "explicit" | "shorthand";
/**
 * The function to use for tests
 */
export type TestFunctionKind = "it" | "test";
export type ConsistentTypeDefinition = "interface" | "type";
export interface DestructuringConfig {
	array?: boolean;
	object?: boolean;
}
/**
 * The style to apply when exporting types.
 */
export type UseExportTypeStyle = "auto" | "inlineType" | "separatedType";
export type FilenameCases = FilenameCase[];
export type Regex = string;
/**
 * The style to apply when importing types.
 */
export type UseImportTypeStyle = "auto" | "inlineType" | "separatedType";
export type CheckInputType = "off" | "loose" | "strict";
export interface Convention {
	/**
	 * String cases to enforce
	 */
	formats?: Formats;
	/**
	 * Regular expression to enforce
	 */
	match?: Regex;
	/**
	 * Declarations concerned by this convention
	 */
	selector?: Selector;
}
export interface NumericLiteralSeparatorOptions {
	/**
	 * Number of digits between separators.
	 */
	groupLength?: number;
	/**
	 * Minimum number of digits required before adding separators.
	 */
	minimumDigits?: number;
}
/**
 * Controls how `useThisInClassMethods` treats classes that implement interfaces.
 */
export type IgnoreClassesWithImplements = "none" | "all" | "public-fields";
export type DeclarationStyle = "type" | "runtime";
export type VueDirectiveStyle = "shorthand" | "longhand";
export type VueDirectiveStyle2 = "shorthand" | "longhand";
/**
 * The Baseline availability level to target.
 *
 * - `"widely"` – warn on anything not Baseline widely available.
 * - `"newly"` – warn on anything not at least Baseline newly available.
 * - A year (e.g. `2023`) – warn on anything whose `baseline_low_date` is after
 *   that year (i.e. became newly available after that year).
 */
export type AvailabilityTarget = AvailabilityNamed | number;
export type GroupMatcher = ImportMatcher | SourceMatcher;
export type StableHookResult = boolean | number[] | string[];
export interface TailwindRestrictionOptions {
	/**
	 * The message to show.
	 */
	message?: string;
	/**
	 * The class or variant to use instead. Biome suggests a fix that uses it
	 * when the key has no `*`.
	 */
	use?: string;
}
export type TailwindAllowedComponents = string | string[];
export type RestrictedFunctionPath = string | string[];
/**
 * The name of a component option, or the list of property names that leads
 * to it. The name `*` matches any property.
 */
export type ComponentOptionPath = string | string[];
export interface RestrictedComponentOptionWithMessage {
	/**
	 * The message to show in place of the default message.
	 */
	message?: string;
	/**
	 * The name of the option, or the list of property names that leads to it.
	 */
	name: ComponentOptionPath;
}
export interface PathOptions {
	/**
	 * Names of the exported members that allowed to be not be used.
	 */
	allowImportNames?: string[];
	/**
	 * Names of the exported members that should not be used.
	 */
	importNames?: string[];
	/**
	 * The message to display when this module is imported.
	 */
	message?: string;
}
export interface PatternOptions {
	/**
	 * An array of gitignore-style patterns.
	 */
	group?: SourcesMatcher;
	/**
	 * A regex pattern for import names to forbid within the matched modules.
	 */
	importNamePattern?: Regex;
	/**
	 * If true, the matched patterns in the importNamePattern will be allowed. Defaults to `false`.
	 */
	invertImportNamePattern?: boolean;
	/**
	 * A custom message for diagnostics related to this pattern.
	 */
	message?: string;
}
export interface CustomRestrictedTypeOptions {
	message?: string;
	use?: string;
}
/**
 * Supported cases for file names.
 */
export type FilenameCase =
	"camelCase" | "export" | "kebab-case" | "PascalCase" | "snake_case";
export type Formats = Format[];
export interface Selector {
	/**
	 * Declaration kind
	 */
	kind?: Kind;
	/**
	 * Modifiers used on the declaration
	 */
	modifiers?: Modifiers;
	/**
	 * Scope of the declaration
	 */
	scope?: Scope;
}
/**
 * Named Baseline availability tiers.
 */
export type AvailabilityNamed = "widely" | "newly";
export interface ImportMatcher {
	kind?: NegatableImportKindMatcher;
	source?: SourcesMatcher;
	type?: boolean;
}
export type SourceMatcher = NegatablePredefinedSourceMatcher | ImportSourceGlob;
export type SourcesMatcher = SourceMatcher | SourceMatcher[];
/**
 * Supported cases.
 */
export type Format =
	"camelCase" | "CONSTANT_CASE" | "PascalCase" | "snake_case";
export type Kind =
	| "class"
	| "enum"
	| "interface"
	| "enumMember"
	| "importNamespace"
	| "exportNamespace"
	| "variable"
	| "const"
	| "let"
	| "using"
	| "var"
	| "catchParameter"
	| "indexParameter"
	| "exportAlias"
	| "importAlias"
	| "classGetter"
	| "classSetter"
	| "classMethod"
	| "objectLiteralProperty"
	| "objectLiteralGetter"
	| "objectLiteralSetter"
	| "objectLiteralMethod"
	| "typeAlias"
	| "any"
	| "typeLike"
	| "function"
	| "namespaceLike"
	| "namespace"
	| "functionParameter"
	| "typeParameter"
	| "classMember"
	| "classProperty"
	| "objectLiteralMember"
	| "typeMember"
	| "typeGetter"
	| "typeProperty"
	| "typeSetter"
	| "typeMethod";
export type Modifiers = RestrictedModifier[];
export type Scope = "any" | "global";
export type NegatableImportKindMatcher = "bare" | "!bare";
export type NegatablePredefinedSourceMatcher =
	| ":ALIAS:"
	| ":BUN:"
	| ":NODE:"
	| ":PACKAGE:"
	| ":PACKAGE_WITH_PROTOCOL:"
	| ":PATH:"
	| ":STYLE:"
	| ":URL:"
	| "!:ALIAS:"
	| "!:BUN:"
	| "!:NODE:"
	| "!:PACKAGE:"
	| "!:PACKAGE_WITH_PROTOCOL:"
	| "!:PATH:"
	| "!:STYLE:"
	| "!:URL:";
/**
 * Glob to match against import sources.
 */
export type ImportSourceGlob = Glob;
export type RestrictedModifier =
	"abstract" | "private" | "protected" | "readonly" | "static";
export interface FileFeaturesResult {
	featuresSupported: FeaturesSupported;
}
export type FeaturesSupported = { [K in FeatureKind]?: SupportKind };
export type SupportKind =
	| "supported"
	| "ignored"
	| "protected"
	| "featureNotEnabled"
	| "fileNotSupported"
	| "notRequested";
export interface NotifyFilesChangedParams {
	/**
	 * The files that were created, changed or removed.
	 */
	paths: BiomePath[];
}
export interface NotifyFilesChangedResult {
	/**
	 * Diagnostics reported while the workspace processed the changes, such
	 * as the errors of a configuration that it loaded again.
	 */
	diagnostics: Diagnostic[];
}
/**
 * Serializable representation for a [Diagnostic](super::Diagnostic).
 */
export interface Diagnostic {
	advices: Advices;
	category?: Category;
	description: string;
	location: Location;
	message: MarkupBuf;
	severity: Severity;
	source?: Diagnostic;
	tags: DiagnosticTags;
	verboseAdvices: Advices;
}
/**
 * Implementation of [Visitor] collecting serializable [Advice] into a vector.
 */
export interface Advices {
	advices: Advice[];
}
export type Category =
	| "lint/a11y/noAccessKey"
	| "lint/a11y/noAmbiguousAnchorText"
	| "lint/a11y/noAriaHiddenOnFocusable"
	| "lint/a11y/noAriaUnsupportedElements"
	| "lint/a11y/noAutofocus"
	| "lint/a11y/noDistractingElements"
	| "lint/a11y/noHeaderScope"
	| "lint/a11y/noInteractiveElementToNoninteractiveRole"
	| "lint/a11y/noLabelWithoutControl"
	| "lint/a11y/noNoninteractiveElementInteractions"
	| "lint/a11y/noNoninteractiveElementToInteractiveRole"
	| "lint/a11y/noNoninteractiveTabindex"
	| "lint/a11y/noPositiveTabindex"
	| "lint/a11y/noRedundantAlt"
	| "lint/a11y/noRedundantRoles"
	| "lint/a11y/noStaticElementInteractions"
	| "lint/a11y/noSvgWithoutTitle"
	| "lint/a11y/useAltText"
	| "lint/a11y/useAnchorContent"
	| "lint/a11y/useAriaActivedescendantWithTabindex"
	| "lint/a11y/useAriaPropsForRole"
	| "lint/a11y/useAriaPropsSupportedByRole"
	| "lint/a11y/useButtonType"
	| "lint/a11y/useFocusableInteractive"
	| "lint/a11y/useGenericFontNames"
	| "lint/a11y/useHeadingContent"
	| "lint/a11y/useHtmlLang"
	| "lint/a11y/useIframeTitle"
	| "lint/a11y/useKeyWithClickEvents"
	| "lint/a11y/useKeyWithMouseEvents"
	| "lint/a11y/useMediaCaption"
	| "lint/a11y/useSemanticElements"
	| "lint/a11y/useValidAnchor"
	| "lint/a11y/useValidAriaProps"
	| "lint/a11y/useValidAriaRole"
	| "lint/a11y/useValidAriaValues"
	| "lint/a11y/useValidAutocomplete"
	| "lint/a11y/useValidLang"
	| "lint/complexity/noAdjacentSpacesInRegex"
	| "lint/complexity/noArguments"
	| "lint/complexity/noBannedTypes"
	| "lint/complexity/noCommaOperator"
	| "lint/complexity/noDivRegex"
	| "lint/complexity/noEmptyTypeParameters"
	| "lint/complexity/noExcessiveCognitiveComplexity"
	| "lint/complexity/noExcessiveLinesPerFunction"
	| "lint/complexity/noExcessiveNestedCallbacks"
	| "lint/complexity/noExcessiveNestedTestSuites"
	| "lint/complexity/noExcessiveSelectorClasses"
	| "lint/complexity/noExtraBooleanCast"
	| "lint/complexity/noFlatMapIdentity"
	| "lint/complexity/noForEach"
	| "lint/complexity/noImplicitCoercions"
	| "lint/complexity/noImportantStyles"
	| "lint/complexity/noPlaywrightUselessAwait"
	| "lint/complexity/noRedundantDefaultExport"
	| "lint/complexity/noStaticOnlyClass"
	| "lint/complexity/noThisInStatic"
	| "lint/complexity/noUnnecessaryTemplateExpression"
	| "lint/complexity/noUselessCatch"
	| "lint/complexity/noUselessCatchBinding"
	| "lint/complexity/noUselessConstructor"
	| "lint/complexity/noUselessContinue"
	| "lint/complexity/noUselessEmptyExport"
	| "lint/complexity/noUselessEscapeInRegex"
	| "lint/complexity/noUselessFragments"
	| "lint/complexity/noUselessLabel"
	| "lint/complexity/noUselessLoneBlockStatements"
	| "lint/complexity/noUselessRename"
	| "lint/complexity/noUselessReturn"
	| "lint/complexity/noUselessStringConcat"
	| "lint/complexity/noUselessStringRaw"
	| "lint/complexity/noUselessSwitchCase"
	| "lint/complexity/noUselessTernary"
	| "lint/complexity/noUselessThisAlias"
	| "lint/complexity/noUselessTypeConstraint"
	| "lint/complexity/noUselessUndefined"
	| "lint/complexity/noUselessUndefinedInitialization"
	| "lint/complexity/noVoid"
	| "lint/complexity/useArrayFind"
	| "lint/complexity/useArraySome"
	| "lint/complexity/useArrowFunction"
	| "lint/complexity/useDateNow"
	| "lint/complexity/useFlatMap"
	| "lint/complexity/useIndexOf"
	| "lint/complexity/useLiteralKeys"
	| "lint/complexity/useMathMinMax"
	| "lint/complexity/useMaxParams"
	| "lint/complexity/useNumericLiterals"
	| "lint/complexity/useOptionalChain"
	| "lint/complexity/useRegexLiterals"
	| "lint/complexity/useRegexpTest"
	| "lint/complexity/useSimpleNumberKeys"
	| "lint/complexity/useSimplifiedLogicExpression"
	| "lint/complexity/useWhile"
	| "lint/correctness/noBeforeInteractiveScriptOutsideDocument"
	| "lint/correctness/noChildrenProp"
	| "lint/correctness/noComponentHookFactories"
	| "lint/correctness/noConstAssign"
	| "lint/correctness/noConstantCondition"
	| "lint/correctness/noConstantMathMinMaxClamp"
	| "lint/correctness/noConstructorReturn"
	| "lint/correctness/noDuplicateArgumentNames"
	| "lint/correctness/noDuplicateAttributes"
	| "lint/correctness/noDuplicateEnumValueNames"
	| "lint/correctness/noDuplicateFieldDefinitionNames"
	| "lint/correctness/noDuplicateInputFieldNames"
	| "lint/correctness/noDuplicateVariableNames"
	| "lint/correctness/noEmptyCharacterClassInRegex"
	| "lint/correctness/noEmptyPattern"
	| "lint/correctness/noGlobalDirnameFilename"
	| "lint/correctness/noGlobalObjectCalls"
	| "lint/correctness/noInnerDeclarations"
	| "lint/correctness/noInvalidBuiltinInstantiation"
	| "lint/correctness/noInvalidConstructorSuper"
	| "lint/correctness/noInvalidDirectionInLinearGradient"
	| "lint/correctness/noInvalidGridAreas"
	| "lint/correctness/noInvalidPositionAtImportRule"
	| "lint/correctness/noInvalidUseBeforeDeclaration"
	| "lint/correctness/noJsxNamespace"
	| "lint/correctness/noMissingVarFunction"
	| "lint/correctness/noNestedComponentDefinitions"
	| "lint/correctness/noNextAsyncClientComponent"
	| "lint/correctness/noNodejsModules"
	| "lint/correctness/noNonoctalDecimalEscape"
	| "lint/correctness/noPlaywrightMissingAwait"
	| "lint/correctness/noPrecisionLoss"
	| "lint/correctness/noPrivateImports"
	| "lint/correctness/noProcessGlobal"
	| "lint/correctness/noQwikUseVisibleTask"
	| "lint/correctness/noReactNativeRawText"
	| "lint/correctness/noReactPropAssignments"
	| "lint/correctness/noRenderReturnValue"
	| "lint/correctness/noRestrictedElements"
	| "lint/correctness/noSelfAssign"
	| "lint/correctness/noSetterReturn"
	| "lint/correctness/noSolidDestructuredProps"
	| "lint/correctness/noStringCaseMismatch"
	| "lint/correctness/noSwitchDeclarations"
	| "lint/correctness/noUndeclaredDependencies"
	| "lint/correctness/noUndeclaredVariables"
	| "lint/correctness/noUnknownFunction"
	| "lint/correctness/noUnknownMediaFeatureName"
	| "lint/correctness/noUnknownProperty"
	| "lint/correctness/noUnknownPseudoClass"
	| "lint/correctness/noUnknownPseudoElement"
	| "lint/correctness/noUnknownTypeSelector"
	| "lint/correctness/noUnknownUnit"
	| "lint/correctness/noUnmatchableAnbSelector"
	| "lint/correctness/noUnreachable"
	| "lint/correctness/noUnreachableSuper"
	| "lint/correctness/noUnresolvedImports"
	| "lint/correctness/noUnsafeFinally"
	| "lint/correctness/noUnsafeOptionalChaining"
	| "lint/correctness/noUnusedFunctionParameters"
	| "lint/correctness/noUnusedImports"
	| "lint/correctness/noUnusedInstantiation"
	| "lint/correctness/noUnusedLabels"
	| "lint/correctness/noUnusedPrivateClassMembers"
	| "lint/correctness/noUnusedVariables"
	| "lint/correctness/noVoidElementsWithChildren"
	| "lint/correctness/noVoidTypeReturn"
	| "lint/correctness/noVueDataObjectDeclaration"
	| "lint/correctness/noVueDuplicateKeys"
	| "lint/correctness/noVueImportCompilerMacros"
	| "lint/correctness/noVueRefAsOperand"
	| "lint/correctness/noVueReservedKeys"
	| "lint/correctness/noVueReservedProps"
	| "lint/correctness/noVueSetupPropsReactivityLoss"
	| "lint/correctness/noVueVIfWithVFor"
	| "lint/correctness/noVueVOnNumberValues"
	| "lint/correctness/useExhaustiveDependencies"
	| "lint/correctness/useGraphqlNamedOperations"
	| "lint/correctness/useHookAtTopLevel"
	| "lint/correctness/useImageSize"
	| "lint/correctness/useImportExtensions"
	| "lint/correctness/useInlineScriptId"
	| "lint/correctness/useIsNan"
	| "lint/correctness/useJsonImportAttributes"
	| "lint/correctness/useJsxKeyInIterable"
	| "lint/correctness/useLoneAnonymousOperation"
	| "lint/correctness/useParseIntRadix"
	| "lint/correctness/usePlaywrightValidDescribeCallback"
	| "lint/correctness/useQwikClasslist"
	| "lint/correctness/useQwikLoaderLocation"
	| "lint/correctness/useQwikMethodUsage"
	| "lint/correctness/useQwikValidLexicalScope"
	| "lint/correctness/useReactAsyncServerFunction"
	| "lint/correctness/useReactNativePlatformComponents"
	| "lint/correctness/useSingleJsDocAsterisk"
	| "lint/correctness/useUniqueElementIds"
	| "lint/correctness/useValidForDirection"
	| "lint/correctness/useValidTypeof"
	| "lint/correctness/useVueVForKey"
	| "lint/correctness/useVueValidTemplateRoot"
	| "lint/correctness/useVueValidVBind"
	| "lint/correctness/useVueValidVCloak"
	| "lint/correctness/useVueValidVElse"
	| "lint/correctness/useVueValidVElseIf"
	| "lint/correctness/useVueValidVFor"
	| "lint/correctness/useVueValidVHtml"
	| "lint/correctness/useVueValidVIf"
	| "lint/correctness/useVueValidVOn"
	| "lint/correctness/useVueValidVOnce"
	| "lint/correctness/useVueValidVPre"
	| "lint/correctness/useVueValidVText"
	| "lint/correctness/useYield"
	| "lint/nursery/noAccidentalBitwiseOperators"
	| "lint/nursery/noAmd"
	| "lint/nursery/noArgumentsCallerOrCallee"
	| "lint/nursery/noArrayDelete"
	| "lint/nursery/noArrayMethodsOnArguments"
	| "lint/nursery/noArrayReduce"
	| "lint/nursery/noArrayReverse"
	| "lint/nursery/noArraySortForMinMax"
	| "lint/nursery/noAstroComponentDefaultExport"
	| "lint/nursery/noAstroConflictingSetDirectives"
	| "lint/nursery/noAstroSetHtmlDirective"
	| "lint/nursery/noAsyncPromiseFinally"
	| "lint/nursery/noAwaitInPromiseMethods"
	| "lint/nursery/noBaseToString"
	| "lint/nursery/noBooleanSortComparator"
	| "lint/nursery/noBreakInNestedLoop"
	| "lint/nursery/noBufferConstructor"
	| "lint/nursery/noBunModules"
	| "lint/nursery/noCanvasToImage"
	| "lint/nursery/noChainedComparison"
	| "lint/nursery/noCollectionBracketAccess"
	| "lint/nursery/noColorInvalidHex"
	| "lint/nursery/noComponentHookFactories"
	| "lint/nursery/noConditionalExpect"
	| "lint/nursery/noConfusingArraySplice"
	| "lint/nursery/noConsoleSpaces"
	| "lint/nursery/noConstantComparisons"
	| "lint/nursery/noConvexCollectInQuery"
	| "lint/nursery/noConvexDuplicateIndexes"
	| "lint/nursery/noConvexOldRegisteredFunctionSyntax"
	| "lint/nursery/noConvexProcessEnv"
	| "lint/nursery/noConvexQueryFilter"
	| "lint/nursery/noConvexTimeOrRandomInQueries"
	| "lint/nursery/noConvexTopOfHourCrons"
	| "lint/nursery/noConvexWrongRuntimeImports"
	| "lint/nursery/noDanglingUnderscore"
	| "lint/nursery/noDeclarationsBeforeEarlyExit"
	| "lint/nursery/noDisabledAttribute"
	| "lint/nursery/noDoubleComparison"
	| "lint/nursery/noDrizzleDbObjectInsideTransaction"
	| "lint/nursery/noDrizzleDeleteWithoutWhere"
	| "lint/nursery/noDrizzleUpdateWithoutWhere"
	| "lint/nursery/noDuplicateExports"
	| "lint/nursery/noDuplicateFieldDefinitionNames"
	| "lint/nursery/noDuplicateIfBranches"
	| "lint/nursery/noDuplicateLogicalOperands"
	| "lint/nursery/noDuplicateMapKeys"
	| "lint/nursery/noDuplicateSelectors"
	| "lint/nursery/noDuplicateTypeConstituents"
	| "lint/nursery/noDynamicDelete"
	| "lint/nursery/noDynamicRequire"
	| "lint/nursery/noEagerArrayMethodsInLoops"
	| "lint/nursery/noEmptyObjectKeys"
	| "lint/nursery/noErasingOperation"
	| "lint/nursery/noExcessiveNestedBlocks"
	| "lint/nursery/noExcessiveNestedCallbacks"
	| "lint/nursery/noExcessiveNestedCalls"
	| "lint/nursery/noExcessiveSelectorClasses"
	| "lint/nursery/noExcessiveSelectorComplexity"
	| "lint/nursery/noExcessiveStatementsPerFunction"
	| "lint/nursery/noExpectToHaveBeenCalledOnce"
	| "lint/nursery/noExtendNative"
	| "lint/nursery/noFloatingPromises"
	| "lint/nursery/noGithubActionsWorkflowWildcardPermissions"
	| "lint/nursery/noImmediateMutation"
	| "lint/nursery/noImplicitCoercion"
	| "lint/nursery/noImpliedEval"
	| "lint/nursery/noInstanceofBuiltins"
	| "lint/nursery/noInvalidFetchOptions"
	| "lint/nursery/noInvalidFileInputAccept"
	| "lint/nursery/noInvalidPropertyInitValue"
	| "lint/nursery/noInvalidRemoveEventListener"
	| "lint/nursery/noInvalidThis"
	| "lint/nursery/noIteratorProperty"
	| "lint/nursery/noJasmineGlobals"
	| "lint/nursery/noJsRestrictedProperties"
	| "lint/nursery/noJsonUnsafeValues"
	| "lint/nursery/noLateCurrentTargetAccess"
	| "lint/nursery/noLateEventControl"
	| "lint/nursery/noMagicArrayFlatDepth"
	| "lint/nursery/noMapSpread"
	| "lint/nursery/noMeaninglessVoidOperator"
	| "lint/nursery/noMisleadingLineBreaks"
	| "lint/nursery/noMisleadingReturnType"
	| "lint/nursery/noMismatchedAccessorTypes"
	| "lint/nursery/noMismatchedArraySpreadFallback"
	| "lint/nursery/noMismatchedMapKey"
	| "lint/nursery/noMisplacedListElements"
	| "lint/nursery/noMissingGenericFamilyKeyword"
	| "lint/nursery/noMissingScssInterpolation"
	| "lint/nursery/noMissingThrow"
	| "lint/nursery/noMisusedPromises"
	| "lint/nursery/noMisusedSpread"
	| "lint/nursery/noMixedReturns"
	| "lint/nursery/noMutableExports"
	| "lint/nursery/noNegatedArrayPredicate"
	| "lint/nursery/noNegatedComparison"
	| "lint/nursery/noNegationInEqualityCheck"
	| "lint/nursery/noNestedSwitch"
	| "lint/nursery/noNestedTemplateLiterals"
	| "lint/nursery/noNewArray"
	| "lint/nursery/noNewRequire"
	| "lint/nursery/noNonScalableViewport"
	| "lint/nursery/noNull"
	| "lint/nursery/noNumberArgumentOutOfRange"
	| "lint/nursery/noObjectConstructor"
	| "lint/nursery/noObjectLiteralComparison"
	| "lint/nursery/noObsoleteAttributes"
	| "lint/nursery/noObsoleteTags"
	| "lint/nursery/noOctal"
	| "lint/nursery/noOuterScopeInIsolatedFunctions"
	| "lint/nursery/noPathConcat"
	| "lint/nursery/noPlaywrightElementHandle"
	| "lint/nursery/noPlaywrightEval"
	| "lint/nursery/noPlaywrightForceOption"
	| "lint/nursery/noPlaywrightMissingAwait"
	| "lint/nursery/noPlaywrightNetworkidle"
	| "lint/nursery/noPlaywrightNthMethods"
	| "lint/nursery/noPlaywrightPagePause"
	| "lint/nursery/noPlaywrightUnsafeReferences"
	| "lint/nursery/noPlaywrightUselessAwait"
	| "lint/nursery/noPlaywrightWaitForNavigation"
	| "lint/nursery/noPlaywrightWaitForSelector"
	| "lint/nursery/noPlaywrightWaitForTimeout"
	| "lint/nursery/noProcessExit"
	| "lint/nursery/noPromiseExecutorReturn"
	| "lint/nursery/noPseudoElementInFunctionalPseudoClass"
	| "lint/nursery/noReactDirectStateMutation"
	| "lint/nursery/noReactNativeDeepImports"
	| "lint/nursery/noReactNativeLiteralColors"
	| "lint/nursery/noReactNativeRawText"
	| "lint/nursery/noReactObjectTypeAsDefaultProp"
	| "lint/nursery/noRedundantTypeConstituents"
	| "lint/nursery/noRestrictedDependencies"
	| "lint/nursery/noReturnArrayPush"
	| "lint/nursery/noReturnInFinally"
	| "lint/nursery/noReturnInTest"
	| "lint/nursery/noScssDeprecatedColorFunctions"
	| "lint/nursery/noScssNullComparison"
	| "lint/nursery/noSelfImport"
	| "lint/nursery/noSelfNestedLayer"
	| "lint/nursery/noSharedBranchCode"
	| "lint/nursery/noShortTimeValues"
	| "lint/nursery/noSinglePromiseInPromiseMethods"
	| "lint/nursery/noSolidEarlyReturn"
	| "lint/nursery/noSubtractionComparison"
	| "lint/nursery/noSvelteAddEventListener"
	| "lint/nursery/noSvelteAsyncStore"
	| "lint/nursery/noSvelteAtDebugTags"
	| "lint/nursery/noSvelteAtHtmlTags"
	| "lint/nursery/noSvelteBindValueOnCheckableInputs"
	| "lint/nursery/noSvelteClassDirective"
	| "lint/nursery/noSvelteExportLet"
	| "lint/nursery/noSvelteIgnoredUnsubscribe"
	| "lint/nursery/noSvelteInspect"
	| "lint/nursery/noSvelteInternal"
	| "lint/nursery/noSvelteLegacyConst"
	| "lint/nursery/noSvelteObjectInTextMustaches"
	| "lint/nursery/noSvelteUnnecessaryStateWrap"
	| "lint/nursery/noSvelteUselessDerivedBy"
	| "lint/nursery/noSyncMethods"
	| "lint/nursery/noTailwindArbitraryValue"
	| "lint/nursery/noTailwindConflictingClasses"
	| "lint/nursery/noTailwindLegacyImportant"
	| "lint/nursery/noTailwindLegacyUtilities"
	| "lint/nursery/noTailwindRawColors"
	| "lint/nursery/noTailwindRestrictedClasses"
	| "lint/nursery/noTailwindRestyledComponents"
	| "lint/nursery/noTanstackQueryRestDestructuring"
	| "lint/nursery/noTanstackQueryUnstableDeps"
	| "lint/nursery/noTanstackQueryVoidQueryFn"
	| "lint/nursery/noTestGlobals"
	| "lint/nursery/noTestHooks"
	| "lint/nursery/noThisOutsideOfClass"
	| "lint/nursery/noTripleSlashReference"
	| "lint/nursery/noUndeclaredClasses"
	| "lint/nursery/noUndeclaredCustomProperties"
	| "lint/nursery/noUninvokedArrayCallback"
	| "lint/nursery/noUnknownAtRuleDescriptor"
	| "lint/nursery/noUnknownMediaFeatureValue"
	| "lint/nursery/noUnmodifiedLoopCondition"
	| "lint/nursery/noUnnecessaryStringTrim"
	| "lint/nursery/noUnreadableForOfExpression"
	| "lint/nursery/noUnreadableIife"
	| "lint/nursery/noUnresolvedDefaultImport"
	| "lint/nursery/noUnsafeIframeSandbox"
	| "lint/nursery/noUnsafeMemberAccess"
	| "lint/nursery/noUnsafePlusOperands"
	| "lint/nursery/noUnsafeReturn"
	| "lint/nursery/noUnsafeSqliteInterpolation"
	| "lint/nursery/noUnsafeTypeAssertion"
	| "lint/nursery/noUnsafeUnaryMinus"
	| "lint/nursery/noUnusedClasses"
	| "lint/nursery/noUnwantedPolyfillio"
	| "lint/nursery/noUselessAssignment"
	| "lint/nursery/noUselessAwait"
	| "lint/nursery/noUselessBackrefInRegex"
	| "lint/nursery/noUselessBind"
	| "lint/nursery/noUselessCall"
	| "lint/nursery/noUselessDateGetTime"
	| "lint/nursery/noUselessDefaultAssignment"
	| "lint/nursery/noUselessFallbackInSpread"
	| "lint/nursery/noUselessLengthCheck"
	| "lint/nursery/noUselessNestedTernary"
	| "lint/nursery/noUselessParameterPropertyAssignment"
	| "lint/nursery/noUselessQualifier"
	| "lint/nursery/noUselessReExportAll"
	| "lint/nursery/noUselessRecursion"
	| "lint/nursery/noUselessSetConstruction"
	| "lint/nursery/noUselessSplice"
	| "lint/nursery/noUselessSpread"
	| "lint/nursery/noUselessTypeAssertion"
	| "lint/nursery/noUselessTypeConversion"
	| "lint/nursery/noVueAsyncComputed"
	| "lint/nursery/noVueBooleanDefault"
	| "lint/nursery/noVueChildContent"
	| "lint/nursery/noVueComputedPropertiesInData"
	| "lint/nursery/noVueComputedPropertyCall"
	| "lint/nursery/noVueContentOutsideBlock"
	| "lint/nursery/noVueDefineModelDefault"
	| "lint/nursery/noVueDeprecatedConfigKeyCodes"
	| "lint/nursery/noVueDeprecatedDeleteSet"
	| "lint/nursery/noVueDeprecatedDestroyedLifecycle"
	| "lint/nursery/noVueDeprecatedEventsApi"
	| "lint/nursery/noVueDeprecatedFilter"
	| "lint/nursery/noVueDeprecatedFunctionalTemplate"
	| "lint/nursery/noVueDeprecatedHtmlElementIs"
	| "lint/nursery/noVueDeprecatedInlineTemplate"
	| "lint/nursery/noVueDeprecatedListeners"
	| "lint/nursery/noVueDeprecatedModelDefinition"
	| "lint/nursery/noVueDeprecatedPropsDefaultThis"
	| "lint/nursery/noVueDeprecatedRouterLinkTagProp"
	| "lint/nursery/noVueDeprecatedScopeAttribute"
	| "lint/nursery/noVueDeprecatedScopedSlots"
	| "lint/nursery/noVueDeprecatedSlotAttribute"
	| "lint/nursery/noVueDeprecatedSlotScope"
	| "lint/nursery/noVueDeprecatedVBindSync"
	| "lint/nursery/noVueDeprecatedVIs"
	| "lint/nursery/noVueDeprecatedVOnNativeModifier"
	| "lint/nursery/noVueDuplicateVElseIf"
	| "lint/nursery/noVueExcessiveProps"
	| "lint/nursery/noVueExportInScriptSetup"
	| "lint/nursery/noVueExposeAfterAwait"
	| "lint/nursery/noVueImportCompilerMacros"
	| "lint/nursery/noVueLifecycleAfterAwait"
	| "lint/nursery/noVueLoneTemplate"
	| "lint/nursery/noVueMixin"
	| "lint/nursery/noVueMultipleObjectsInClass"
	| "lint/nursery/noVueMultipleSlotArgs"
	| "lint/nursery/noVueMutatingProps"
	| "lint/nursery/noVueNegationElse"
	| "lint/nursery/noVueRefAsOperand"
	| "lint/nursery/noVueRefObjectReactivityLoss"
	| "lint/nursery/noVueRequiredPropWithDefault"
	| "lint/nursery/noVueRestrictedCallAfterAwait"
	| "lint/nursery/noVueRestrictedComponentOptions"
	| "lint/nursery/noVueRestrictedVOn"
	| "lint/nursery/noVueRootVIf"
	| "lint/nursery/noVueShadowNativeEvents"
	| "lint/nursery/noVueSideEffectsInComputed"
	| "lint/nursery/noVueTemplateKey"
	| "lint/nursery/noVueTemplateShadow"
	| "lint/nursery/noVueTextareaMustache"
	| "lint/nursery/noVueThisInBeforeRouteEnter"
	| "lint/nursery/noVueThisInTemplate"
	| "lint/nursery/noVueUndeclaredDirectives"
	| "lint/nursery/noVueUndeclaredEmits"
	| "lint/nursery/noVueUndeclaredProperties"
	| "lint/nursery/noVueUndeclaredSlots"
	| "lint/nursery/noVueUnusedEmitDeclarations"
	| "lint/nursery/noVueUnusedRefs"
	| "lint/nursery/noVueUselessTemplateAttributes"
	| "lint/nursery/noVueUselessVBind"
	| "lint/nursery/noVueVForTemplateKeyOnChild"
	| "lint/nursery/noVueVHtml"
	| "lint/nursery/noVueVOnNumberValues"
	| "lint/nursery/noVueVText"
	| "lint/nursery/noVueVTextVHtmlOnComponent"
	| "lint/nursery/noVueWatchAfterAwait"
	| "lint/nursery/noXorAsExponentiation"
	| "lint/nursery/noYamlBooleanKeys"
	| "lint/nursery/noYamlEmptyMapKeys"
	| "lint/nursery/noYamlEmptyMapValues"
	| "lint/nursery/noYamlEmptySequenceEntries"
	| "lint/nursery/noZeroFractions"
	| "lint/nursery/noZeroLengthUnit"
	| "lint/nursery/useAccessorPairs"
	| "lint/nursery/useAstroClientOnlyDirectiveValue"
	| "lint/nursery/useAsyncPromiseFunction"
	| "lint/nursery/useAtomicUpdates"
	| "lint/nursery/useAwaitInsteadOfThen"
	| "lint/nursery/useAwaitThenable"
	| "lint/nursery/useBetterDomTraversing"
	| "lint/nursery/useBigintLiterals"
	| "lint/nursery/useBiomeKindSets"
	| "lint/nursery/useBiomeSuppressionComment"
	| "lint/nursery/useBiomeTopLevelTypes"
	| "lint/nursery/useBlockStatementOverIife"
	| "lint/nursery/useCalledWith"
	| "lint/nursery/useCapitalizedConstructors"
	| "lint/nursery/useCatchErrorName"
	| "lint/nursery/useConsistentBlockLang"
	| "lint/nursery/useConsistentBooleanName"
	| "lint/nursery/useConsistentBooleanProps"
	| "lint/nursery/useConsistentDefaultExportStyle"
	| "lint/nursery/useConsistentExistenceIndexCheck"
	| "lint/nursery/useConsistentFontWeightNotation"
	| "lint/nursery/useConsistentFunctionStyle"
	| "lint/nursery/useConsistentGenericConstructors"
	| "lint/nursery/useConsistentHeadingLevel"
	| "lint/nursery/useConsistentIndexedObjectStyle"
	| "lint/nursery/useConsistentJsonFileRead"
	| "lint/nursery/useConsistentLightnessNotation"
	| "lint/nursery/useConsistentObjectDefinition"
	| "lint/nursery/useConsistentObjectKeys"
	| "lint/nursery/useConsistentTupleLabels"
	| "lint/nursery/useConsistentUnicodeBom"
	| "lint/nursery/useControlLabel"
	| "lint/nursery/useConvexAccessControl"
	| "lint/nursery/useConvexArgsValidator"
	| "lint/nursery/useConvexExplicitTableIds"
	| "lint/nursery/useCustomErrorDefinition"
	| "lint/nursery/useDescribeFunctionTitle"
	| "lint/nursery/useDisposables"
	| "lint/nursery/useEarlyContinue"
	| "lint/nursery/useElseIf"
	| "lint/nursery/useExhaustiveSwitchCases"
	| "lint/nursery/useExpectEqualityMatcher"
	| "lint/nursery/useExpectToContain"
	| "lint/nursery/useExpectToHaveBeenCalled"
	| "lint/nursery/useExpectToHaveBeenCalledTimes"
	| "lint/nursery/useExpectToHaveLength"
	| "lint/nursery/useExpectToStrictEqual"
	| "lint/nursery/useExplicitFunctionReturnType"
	| "lint/nursery/useExplicitReturnType"
	| "lint/nursery/useExplicitType"
	| "lint/nursery/useFencedCodeLanguage"
	| "lint/nursery/useFind"
	| "lint/nursery/useFlatMathMinMax"
	| "lint/nursery/useFormMethod"
	| "lint/nursery/useGithubActionsWorkflowJobName"
	| "lint/nursery/useGithubActionsWorkflowName"
	| "lint/nursery/useGithubActionsWorkflowStepName"
	| "lint/nursery/useGlobalRegexInMatchAll"
	| "lint/nursery/useGlobalRegexInReplaceAll"
	| "lint/nursery/useImportRestrictions"
	| "lint/nursery/useIncludes"
	| "lint/nursery/useIteratorZip"
	| "lint/nursery/useJsxCurlyBraceConvention"
	| "lint/nursery/useLayeredStyles"
	| "lint/nursery/useLogicalProperties"
	| "lint/nursery/useLowercaseTestTitle"
	| "lint/nursery/useMatchingFunctionName"
	| "lint/nursery/useMathAbs"
	| "lint/nursery/useMathMinMax"
	| "lint/nursery/useMathTrunc"
	| "lint/nursery/useMaxParams"
	| "lint/nursery/useModernMathApis"
	| "lint/nursery/useNamedCaptureGroup"
	| "lint/nursery/useNamedFunction"
	| "lint/nursery/useNamedLayer"
	| "lint/nursery/useNegativeIndex"
	| "lint/nursery/useNextScriptForGoogleAnalytics"
	| "lint/nursery/useNullishCoalescing"
	| "lint/nursery/useObjectFromEntries"
	| "lint/nursery/usePackageJsonCpu"
	| "lint/nursery/usePackageJsonEngines"
	| "lint/nursery/usePackageJsonValidCpu"
	| "lint/nursery/usePackageJsonValidEngines"
	| "lint/nursery/usePackageJsonValidLicense"
	| "lint/nursery/usePackageJsonValidOs"
	| "lint/nursery/usePlaywrightWebFirstAssertions"
	| "lint/nursery/usePromiseParamNames"
	| "lint/nursery/usePromiseRejectErrors"
	| "lint/nursery/useReactCompiler"
	| "lint/nursery/useReactFunctionComponentDefinition"
	| "lint/nursery/useReactNamingConvention"
	| "lint/nursery/useReactNativeValidPlatformColors"
	| "lint/nursery/useRegexIgnoreCase"
	| "lint/nursery/useRegexpExec"
	| "lint/nursery/useRegexpTest"
	| "lint/nursery/useScopedStyles"
	| "lint/nursery/useSetHas"
	| "lint/nursery/useSetMethods"
	| "lint/nursery/useSetSize"
	| "lint/nursery/useSimplifiedBooleanReturn"
	| "lint/nursery/useSingleTopLevelHeading"
	| "lint/nursery/useSpyOn"
	| "lint/nursery/useStrictBooleanExpressions"
	| "lint/nursery/useStringStartsEndsWith"
	| "lint/nursery/useSvelteEventDispatcherTypes"
	| "lint/nursery/useSvelteKitResolve"
	| "lint/nursery/useSvelteKitRuneImports"
	| "lint/nursery/useSvelteReactiveClasses"
	| "lint/nursery/useSvelteRequireEachKey"
	| "lint/nursery/useSvelteShorthandDirective"
	| "lint/nursery/useSvelteStoreInitialValue"
	| "lint/nursery/useSvgViewBox"
	| "lint/nursery/useTailwindShorthandClasses"
	| "lint/nursery/useTailwindSortedClasses"
	| "lint/nursery/useTailwindStaticClassStrings"
	| "lint/nursery/useTailwindVariablesShorthand"
	| "lint/nursery/useTanstackQueryExhaustiveDependencies"
	| "lint/nursery/useTanstackQueryInfiniteQueryPropertyOrder"
	| "lint/nursery/useTanstackQueryMutationPropertyOrder"
	| "lint/nursery/useTanstackQueryQueryOptions"
	| "lint/nursery/useTanstackQueryStableQueryClient"
	| "lint/nursery/useTopLevelDescribe"
	| "lint/nursery/useTopLevelHeading"
	| "lint/nursery/useTopLevelRequire"
	| "lint/nursery/useUnaryMinus"
	| "lint/nursery/useUniqueArgumentNames"
	| "lint/nursery/useUniqueFieldDefinitionNames"
	| "lint/nursery/useUniqueGraphqlOperationName"
	| "lint/nursery/useUniqueInputFieldNames"
	| "lint/nursery/useUniqueVariableNames"
	| "lint/nursery/useValidCharacterComparison"
	| "lint/nursery/useValidNamespaceImports"
	| "lint/nursery/useValidTestTitle"
	| "lint/nursery/useVueBaseImport"
	| "lint/nursery/useVueBlockOrder"
	| "lint/nursery/useVueBooleanPropTypeFirst"
	| "lint/nursery/useVueComponentIs"
	| "lint/nursery/useVueComputedPropertyReturn"
	| "lint/nursery/useVueConsistentBooleanPropStyle"
	| "lint/nursery/useVueConsistentDefineEmitsDeclaration"
	| "lint/nursery/useVueConsistentDefinePropsDeclaration"
	| "lint/nursery/useVueConsistentEventHyphenation"
	| "lint/nursery/useVueConsistentPropNameCasing"
	| "lint/nursery/useVueConsistentVForDelimiter"
	| "lint/nursery/useVueConsistentVOnHandlerStyle"
	| "lint/nursery/useVueConsistentVSlotStyle"
	| "lint/nursery/useVueDefaultExport"
	| "lint/nursery/useVueDefaultProp"
	| "lint/nursery/useVueDefineOptions"
	| "lint/nursery/useVueDefinePropsDestructuring"
	| "lint/nursery/useVueEmitValidator"
	| "lint/nursery/useVueEmitsValidatorReturn"
	| "lint/nursery/useVueExpose"
	| "lint/nursery/useVueMacroVariableName"
	| "lint/nursery/useVueMatchingComponentFileName"
	| "lint/nursery/useVueNextTickPromise"
	| "lint/nursery/useVueOneComponentPerFile"
	| "lint/nursery/useVuePropTypeConstructor"
	| "lint/nursery/useVueRegisteredComponentNameCasing"
	| "lint/nursery/useVueRenderReturn"
	| "lint/nursery/useVueSeparateStaticClass"
	| "lint/nursery/useVueSingleEventPayload"
	| "lint/nursery/useVueSlotNameCasing"
	| "lint/nursery/useVueSlotsAsFunctions"
	| "lint/nursery/useVueTemplateRef"
	| "lint/nursery/useVueToggleInsideTransition"
	| "lint/nursery/useVueTypedObjectProps"
	| "lint/nursery/useVueTypedProps"
	| "lint/nursery/useVueTypedRef"
	| "lint/nursery/useVueVModel"
	| "lint/nursery/useVueVOnExact"
	| "lint/nursery/useVueValidAttributeName"
	| "lint/nursery/useVueValidDefaultProp"
	| "lint/nursery/useVueValidDefineEmits"
	| "lint/nursery/useVueValidDefineOptions"
	| "lint/nursery/useVueValidDefineProps"
	| "lint/nursery/useVueValidNextTick"
	| "lint/nursery/useVueValidVFor"
	| "lint/nursery/useVueValidVIs"
	| "lint/nursery/useVueValidVMemo"
	| "lint/nursery/useVueValidVModel"
	| "lint/nursery/useVueValidVShow"
	| "lint/nursery/useVueValidVSlot"
	| "lint/nursery/useWhileLoopCondition"
	| "lint/performance/noAccumulatingSpread"
	| "lint/performance/noAwaitInLoops"
	| "lint/performance/noBarrelFile"
	| "lint/performance/noDelete"
	| "lint/performance/noDynamicNamespaceImportAccess"
	| "lint/performance/noImgElement"
	| "lint/performance/noJsxPropsBind"
	| "lint/performance/noNamespaceImport"
	| "lint/performance/noReExportAll"
	| "lint/performance/noSyncScripts"
	| "lint/performance/noUnwantedPolyfillio"
	| "lint/performance/useDomNodeTextContent"
	| "lint/performance/useGoogleFontPreconnect"
	| "lint/performance/useSolidForComponent"
	| "lint/performance/useTopLevelRegex"
	| "lint/performance/useVueVapor"
	| "lint/security/noBlankTarget"
	| "lint/security/noDangerouslySetInnerHtml"
	| "lint/security/noDangerouslySetInnerHtmlWithChildren"
	| "lint/security/noGlobalEval"
	| "lint/security/noScriptUrl"
	| "lint/security/noSecrets"
	| "lint/security/useIframeSandbox"
	| "lint/style/noCommonJs"
	| "lint/style/noContinue"
	| "lint/style/noDefaultExport"
	| "lint/style/noDescendingSpecificity"
	| "lint/style/noDoneCallback"
	| "lint/style/noEnum"
	| "lint/style/noExcessiveClassesPerFile"
	| "lint/style/noExcessiveLinesPerFile"
	| "lint/style/noExportedImports"
	| "lint/style/noHeadElement"
	| "lint/style/noHexColors"
	| "lint/style/noImplicitBoolean"
	| "lint/style/noIncrementDecrement"
	| "lint/style/noInferrableTypes"
	| "lint/style/noInlineStyles"
	| "lint/style/noJsxLiterals"
	| "lint/style/noMagicNumbers"
	| "lint/style/noMultiAssign"
	| "lint/style/noMultilineString"
	| "lint/style/noNamespace"
	| "lint/style/noNegationElse"
	| "lint/style/noNestedTernary"
	| "lint/style/noNonNullAssertion"
	| "lint/style/noParameterAssign"
	| "lint/style/noParameterProperties"
	| "lint/style/noPlaywrightElementHandle"
	| "lint/style/noPlaywrightEval"
	| "lint/style/noPlaywrightWaitForSelector"
	| "lint/style/noProcessEnv"
	| "lint/style/noReactNativeLiteralColors"
	| "lint/style/noRestrictedGlobals"
	| "lint/style/noRestrictedImports"
	| "lint/style/noRestrictedTypes"
	| "lint/style/noRootType"
	| "lint/style/noShoutyConstants"
	| "lint/style/noSubstr"
	| "lint/style/noTernary"
	| "lint/style/noTopLevelLiterals"
	| "lint/style/noUnusedTemplateLiteral"
	| "lint/style/noUselessElse"
	| "lint/style/noValueAtRule"
	| "lint/style/noVueOptionsApi"
	| "lint/style/noYodaExpression"
	| "lint/style/useArrayLiterals"
	| "lint/style/useAsConstAssertion"
	| "lint/style/useAtIndex"
	| "lint/style/useBlockStatements"
	| "lint/style/useCollapsedElseIf"
	| "lint/style/useCollapsedIf"
	| "lint/style/useComponentExportOnlyModules"
	| "lint/style/useConsistentArrayType"
	| "lint/style/useConsistentArrowReturn"
	| "lint/style/useConsistentBuiltinInstantiation"
	| "lint/style/useConsistentCurlyBraces"
	| "lint/style/useConsistentEnumValueType"
	| "lint/style/useConsistentGraphqlDescriptions"
	| "lint/style/useConsistentMemberAccessibility"
	| "lint/style/useConsistentMethodSignatures"
	| "lint/style/useConsistentObjectDefinitions"
	| "lint/style/useConsistentTestIt"
	| "lint/style/useConsistentTypeDefinitions"
	| "lint/style/useConst"
	| "lint/style/useDefaultParameterLast"
	| "lint/style/useDefaultSwitchClause"
	| "lint/style/useDeprecatedReason"
	| "lint/style/useDestructuring"
	| "lint/style/useDomQuerySelector"
	| "lint/style/useEnumInitializers"
	| "lint/style/useErrorCause"
	| "lint/style/useExplicitLengthCheck"
	| "lint/style/useExponentiationOperator"
	| "lint/style/useExportType"
	| "lint/style/useExportsLast"
	| "lint/style/useFilenamingConvention"
	| "lint/style/useForOf"
	| "lint/style/useFragmentSyntax"
	| "lint/style/useGlobalThis"
	| "lint/style/useGraphqlNamingConvention"
	| "lint/style/useGroupedAccessorPairs"
	| "lint/style/useImportType"
	| "lint/style/useImportsFirst"
	| "lint/style/useInputName"
	| "lint/style/useLiteralEnumMembers"
	| "lint/style/useLoneExecutableDefinition"
	| "lint/style/useNamedCaptureGroup"
	| "lint/style/useNamingConvention"
	| "lint/style/useNodeAssertStrict"
	| "lint/style/useNodejsImportProtocol"
	| "lint/style/useNumberNamespace"
	| "lint/style/useNumericSeparators"
	| "lint/style/useObjectSpread"
	| "lint/style/useReactFunctionComponents"
	| "lint/style/useReadonlyClassProperties"
	| "lint/style/useReduceTypeParameter"
	| "lint/style/useSelfClosingElements"
	| "lint/style/useShorthandAssign"
	| "lint/style/useShorthandFunctionType"
	| "lint/style/useSingleCaseStatement"
	| "lint/style/useSingleVarDeclarator"
	| "lint/style/useSpreadOverApply"
	| "lint/style/useSymbolDescription"
	| "lint/style/useTemplate"
	| "lint/style/useTestHooksInOrder"
	| "lint/style/useTestHooksOnTop"
	| "lint/style/useThisInClassMethods"
	| "lint/style/useThrowNewError"
	| "lint/style/useThrowOnlyError"
	| "lint/style/useTrimStartEnd"
	| "lint/style/useUnicodeRegex"
	| "lint/style/useUnifiedTypeSignatures"
	| "lint/style/useVarsOnTop"
	| "lint/style/useVueConsistentDefinePropsDeclaration"
	| "lint/style/useVueConsistentVBindStyle"
	| "lint/style/useVueConsistentVOnStyle"
	| "lint/style/useVueDefineMacrosOrder"
	| "lint/style/useVueHyphenatedAttributes"
	| "lint/style/useVueMultiWordComponentNames"
	| "lint/style/useVueNextTickPromise"
	| "lint/suspicious/noAlert"
	| "lint/suspicious/noApproximativeNumericConstant"
	| "lint/suspicious/noArrayIndexKey"
	| "lint/suspicious/noAssignInExpressions"
	| "lint/suspicious/noAsyncPromiseExecutor"
	| "lint/suspicious/noBiomeFirstException"
	| "lint/suspicious/noBitwiseOperators"
	| "lint/suspicious/noCatchAssign"
	| "lint/suspicious/noClassAssign"
	| "lint/suspicious/noCommentText"
	| "lint/suspicious/noCompareNegZero"
	| "lint/suspicious/noConditionalExpect"
	| "lint/suspicious/noConfusingLabels"
	| "lint/suspicious/noConfusingVoidType"
	| "lint/suspicious/noConsole"
	| "lint/suspicious/noConstEnum"
	| "lint/suspicious/noConstantBinaryExpressions"
	| "lint/suspicious/noControlCharactersInRegex"
	| "lint/suspicious/noDebugger"
	| "lint/suspicious/noDeprecatedImports"
	| "lint/suspicious/noDeprecatedMediaType"
	| "lint/suspicious/noDocumentCookie"
	| "lint/suspicious/noDocumentImportInPage"
	| "lint/suspicious/noDoubleEquals"
	| "lint/suspicious/noDrizzleDeleteWithoutWhere"
	| "lint/suspicious/noDrizzleUpdateWithoutWhere"
	| "lint/suspicious/noDuplicateAtImportRules"
	| "lint/suspicious/noDuplicateCase"
	| "lint/suspicious/noDuplicateClassMembers"
	| "lint/suspicious/noDuplicateCustomProperties"
	| "lint/suspicious/noDuplicateDependencies"
	| "lint/suspicious/noDuplicateElseIf"
	| "lint/suspicious/noDuplicateEnumValues"
	| "lint/suspicious/noDuplicateFields"
	| "lint/suspicious/noDuplicateFontNames"
	| "lint/suspicious/noDuplicateGraphqlOperationName"
	| "lint/suspicious/noDuplicateJsxProps"
	| "lint/suspicious/noDuplicateObjectKeys"
	| "lint/suspicious/noDuplicateParameters"
	| "lint/suspicious/noDuplicateProperties"
	| "lint/suspicious/noDuplicateSelectors"
	| "lint/suspicious/noDuplicateSelectorsKeyframeBlock"
	| "lint/suspicious/noDuplicateTestHooks"
	| "lint/suspicious/noDuplicatedSpreadProps"
	| "lint/suspicious/noEmptyBlock"
	| "lint/suspicious/noEmptyBlockStatements"
	| "lint/suspicious/noEmptyInterface"
	| "lint/suspicious/noEmptyObjectKeys"
	| "lint/suspicious/noEmptySource"
	| "lint/suspicious/noEqualsToNull"
	| "lint/suspicious/noEvolvingTypes"
	| "lint/suspicious/noExplicitAny"
	| "lint/suspicious/noExportsInTest"
	| "lint/suspicious/noExtraNonNullAssertion"
	| "lint/suspicious/noFallthroughSwitchClause"
	| "lint/suspicious/noFocusedTests"
	| "lint/suspicious/noForIn"
	| "lint/suspicious/noFunctionAssign"
	| "lint/suspicious/noGlobalAssign"
	| "lint/suspicious/noGlobalIsFinite"
	| "lint/suspicious/noGlobalIsNan"
	| "lint/suspicious/noHeadImportInDocument"
	| "lint/suspicious/noIdenticalTestTitle"
	| "lint/suspicious/noImplicitAnyLet"
	| "lint/suspicious/noImportAssign"
	| "lint/suspicious/noImportCycles"
	| "lint/suspicious/noImportantInKeyframe"
	| "lint/suspicious/noIrregularWhitespace"
	| "lint/suspicious/noJsxLeakedDollar"
	| "lint/suspicious/noLabelVar"
	| "lint/suspicious/noLeakedRender"
	| "lint/suspicious/noLoopFunc"
	| "lint/suspicious/noMisleadingCharacterClass"
	| "lint/suspicious/noMisleadingInstantiator"
	| "lint/suspicious/noMisplacedAssertion"
	| "lint/suspicious/noMisrefactoredShorthandAssign"
	| "lint/suspicious/noNestedPromises"
	| "lint/suspicious/noNonNullAssertedOptionalChain"
	| "lint/suspicious/noOctalEscape"
	| "lint/suspicious/noParametersOnlyUsedInRecursion"
	| "lint/suspicious/noPlaywrightForceOption"
	| "lint/suspicious/noPlaywrightNetworkidle"
	| "lint/suspicious/noPlaywrightPagePause"
	| "lint/suspicious/noPlaywrightWaitForNavigation"
	| "lint/suspicious/noPlaywrightWaitForTimeout"
	| "lint/suspicious/noProto"
	| "lint/suspicious/noPrototypeBuiltins"
	| "lint/suspicious/noQuickfixBiome"
	| "lint/suspicious/noReactForwardRef"
	| "lint/suspicious/noReactNativeDeepImports"
	| "lint/suspicious/noReactSpecificProps"
	| "lint/suspicious/noReactStringRefs"
	| "lint/suspicious/noRedeclare"
	| "lint/suspicious/noRedundantUseStrict"
	| "lint/suspicious/noReturnAssign"
	| "lint/suspicious/noSelfCompare"
	| "lint/suspicious/noShadow"
	| "lint/suspicious/noShadowRestrictedNames"
	| "lint/suspicious/noShorthandPropertyOverrides"
	| "lint/suspicious/noSkippedTests"
	| "lint/suspicious/noSparseArray"
	| "lint/suspicious/noSuspiciousSemicolonInJsx"
	| "lint/suspicious/noTemplateCurlyInString"
	| "lint/suspicious/noThenProperty"
	| "lint/suspicious/noTsIgnore"
	| "lint/suspicious/noUnassignedVariables"
	| "lint/suspicious/noUndeclaredEnvVars"
	| "lint/suspicious/noUnknownAtRules"
	| "lint/suspicious/noUnknownAttribute"
	| "lint/suspicious/noUnnecessaryConditions"
	| "lint/suspicious/noUnsafeDeclarationMerging"
	| "lint/suspicious/noUnsafeNegation"
	| "lint/suspicious/noUntrustedLicenses"
	| "lint/suspicious/noUnusedExpressions"
	| "lint/suspicious/noUselessEscapeInString"
	| "lint/suspicious/noUselessRegexBackrefs"
	| "lint/suspicious/noVar"
	| "lint/suspicious/noVueArrowFuncInWatch"
	| "lint/suspicious/noWith"
	| "lint/suspicious/useAdjacentOverloadSignatures"
	| "lint/suspicious/useArraySortCompare"
	| "lint/suspicious/useAwait"
	| "lint/suspicious/useBaseline"
	| "lint/suspicious/useBiomeIgnoreFolder"
	| "lint/suspicious/useDefaultSwitchClauseLast"
	| "lint/suspicious/useDeprecatedDate"
	| "lint/suspicious/useErrorMessage"
	| "lint/suspicious/useExpect"
	| "lint/suspicious/useGetterReturn"
	| "lint/suspicious/useGoogleFontDisplay"
	| "lint/suspicious/useGuardForIn"
	| "lint/suspicious/useIsArray"
	| "lint/suspicious/useIterableCallbackReturn"
	| "lint/suspicious/useNamespaceKeyword"
	| "lint/suspicious/useNumberToFixedDigitsArgument"
	| "lint/suspicious/useRequiredScripts"
	| "lint/suspicious/useScopedStyles"
	| "lint/suspicious/useStaticResponseMethods"
	| "lint/suspicious/useStrictMode"
	| "assist/source/noDuplicateClasses"
	| "assist/source/organizeImports"
	| "assist/source/useGraphqlSortedArguments"
	| "assist/source/useGraphqlSortedDefinitions"
	| "assist/source/useGraphqlSortedVariables"
	| "assist/source/useSortedAttributes"
	| "assist/source/useSortedEnumMembers"
	| "assist/source/useSortedInterfaceMembers"
	| "assist/source/useSortedKeys"
	| "assist/source/useSortedPackageJson"
	| "assist/source/useSortedProperties"
	| "assist/source/useSortedSelectionSet"
	| "assist/source/useSortedTypeFields"
	| "syntax/correctness/noInvalidPropertySyntax"
	| "syntax/correctness/noTypeOnlyImportAttributes"
	| "syntax/correctness/noSuperWithoutExtends"
	| "syntax/correctness/noInitializerWithDefinite"
	| "syntax/correctness/noDuplicatePrivateClassMembers"
	| "transformations/stripTypes"
	| "fs/missingHandler"
	| "fs/cantRead"
	| "fs/deeplyNestedSymlinkExpansion"
	| "fs/dereferencedSymlink"
	| "fs/io"
	| "fs/nonUtf8Path"
	| "fs/unknownFileType"
	| "format"
	| "check"
	| "ci"
	| "stdin"
	| "init"
	| "configuration"
	| "assist"
	| "migrate"
	| "upgrade"
	| "deserialize"
	| "plugin"
	| "project"
	| "search"
	| "inspect"
	| "internalError/io"
	| "internalError/fs"
	| "internalError/panic"
	| "internalError/db"
	| "reporter/parse"
	| "reporter/format"
	| "reporter/violations"
	| "reporter/profiler"
	| "parse"
	| "lint"
	| "lint/a11y"
	| "lint/complexity"
	| "lint/correctness"
	| "lint/nursery"
	| "lint/performance"
	| "lint/security"
	| "lint/style"
	| "lint/suspicious"
	| "lint/plugin"
	| "suppressions/parse"
	| "suppressions/unknownGroup"
	| "suppressions/unknownRule"
	| "suppressions/unknownAction"
	| "suppressions/unused"
	| "suppressions/incorrect"
	| "args/fileNotFound"
	| "flags/invalid"
	| "semanticTests";
export interface Location {
	path?: Resource;
	sourceCode?: string;
	span?: TextRange;
}
export type MarkupBuf = MarkupNodeBuf[];
/**
 * The severity to associate to a diagnostic.
 */
export type Severity = "hint" | "information" | "warning" | "error" | "fatal";
export type DiagnosticTags = DiagnosticTag[];
/**
 * Serializable representation of a [Diagnostic](super::Diagnostic) advice
 *
 * See the [Visitor] trait for additional documentation on all the supported
 * advice types.
 */
export type Advice =
	| { log: [LogCategory, MarkupBuf] }
	| { list: MarkupBuf[] }
	| { frame: Location }
	| { diff: TextEdit }
	| { codeSuggestion: [Location, TextEdit] }
	| { backtrace: [MarkupBuf, Backtrace] }
	| { command: string }
	| { group: [MarkupBuf, Advices] };
/**
 * Represents the resource a diagnostic is associated with.
 */
export type Resource = "argv" | "memory" | { file: string };
export type TextRange = [TextSize, TextSize];
export interface MarkupNodeBuf {
	content: string;
	elements: MarkupElement[];
}
/**
 * Internal enum used to automatically generate bit offsets for [DiagnosticTags]
 * and help with the implementation of `serde` and `schemars` for tags.
 */
export type DiagnosticTag =
	"fixable" | "internal" | "unnecessaryCode" | "deprecatedCode" | "verbose";
/**
 * The category for a log advice, defines how the message should be presented
 * to the user.
 */
export type LogCategory = "none" | "info" | "warn" | "error";
export interface TextEdit {
	dictionary: string;
	ops: CompressedOp[];
}
export type Backtrace = BacktraceFrame[];
export type TextSize = number;
/**
 * Enumeration of all the supported markup elements
 */
export type MarkupElement =
	| "Emphasis"
	| "Dim"
	| "Italic"
	| "Underline"
	| "Error"
	| "Success"
	| "Warn"
	| "Info"
	| "Debug"
	| "Trace"
	| "Inverse"
	| { Hyperlink: { href: string } };
export type CompressedOp =
	{ diffOp: DiffOp } | { equalLines: { line_count: number } };
/**
 * Serializable representation of a backtrace frame.
 */
export interface BacktraceFrame {
	ip: number;
	symbols: BacktraceSymbol[];
}
export type DiffOp =
	| { equal: { range: TextRange } }
	| { insert: { range: TextRange } }
	| { delete: { range: TextRange } };
/**
 * Serializable representation of a backtrace frame symbol.
 */
export interface BacktraceSymbol {
	colno?: number;
	filename?: string;
	lineno?: number;
	name?: string;
}
export interface OpenProjectParams {
	/**
	 * Whether the folder should be opened as a project, even if no
	 * `biome.json` can be found.
	 */
	openUninitialized: boolean;
	/**
	 * The path to open
	 */
	path: BiomePath;
}
export interface OpenProjectResult {
	/**
	 * A unique identifier for this project
	 */
	projectKey: ProjectKey;
}
export interface ScanProjectParams {
	/**
	 * Where the workspace loads the configuration of the project from before
	 * the scan: the configuration files on disk, or a configuration that the
	 * client sends.
	 *
	 * When omitted, the project keeps its current configuration. The
	 * workspace loads the configuration again when one of its files changes.
	 */
	configuration?: ProjectConfiguration;
	/**
	 * Forces scanning of the folder, even if it is already being watched.
	 */
	force: boolean;
	/**
	 * Settings that take precedence over the configuration files of the
	 * project, such as the options of a CLI command or the settings of an
	 * editor.
	 *
	 * The project keeps these settings, and they also apply when the
	 * workspace loads the configuration again after one of its files
	 * changes. A later call that includes this field replaces them. When
	 * omitted, the project keeps the settings it has.
	 */
	inlineConfiguration?: Configuration;
	/**
	 * Reads the configuration and returns it with its diagnostics, without
	 * applying it to the project and without scanning. The next call that
	 * doesn't set this field applies it, unless the diagnostics contain an
	 * error. Defaults to `false`.
	 *
	 * A client uses this when the other fields of its next call depend on
	 * the configuration, such as the scan kind.
	 */
	loadConfigurationOnly?: boolean;
	projectKey: ProjectKey;
	/**
	 * How to scan the project
	 */
	scanKind: ScanKind;
	verbose?: boolean;
	/**
	 * Whether the scan should watch every folder it traverses.
	 *
	 * Referenced-files scans watch only folders containing indexed
	 * dependencies.
	 */
	watch: boolean;
}
/**
 * Where the workspace loads the configuration of a project from: either the
 * configuration files that it finds on its file system from a hint, or a
 * configuration that the client sends.
 *
 * The workspace loads configuration files again when they change. It uses a
 * configuration that the client sends as is, for clients that don't have a
 * file system.
 */
export type ProjectConfiguration =
	| { fileSystem: ConfigurationPathHint }
	| {
			fileSystemWithBase: {
				hint: ConfigurationPathHint;
				projectDirectory: BiomePath;
			};
	  }
	| { inline: Configuration };
export type ScanKind =
	| "noScanner"
	| "knownFiles"
	| {
			targetedKnownFiles: {
				/**
				 * Determines whether the file scanner should descend into
				 * subdirectories of the target paths.
				 */
				descendFromTargets: boolean;
				/**
				 * The paths to target by the scanner.
				 *
				 * If a target path indicates a folder, all files within are scanned as well.
				 *
				 * Target paths must be absolute.
				 */
				targetPaths: BiomePath[];
			};
	  }
	| "referencedFiles"
	| {
			targetedReferencedFiles: {
				/**
				 * Determines whether the file scanner should descend into
				 * subdirectories of the target paths.
				 */
				descendFromTargets: boolean;
				/**
				 * The paths to target by the scanner.
				 *
				 * If a target path indicates a folder, all files within are scanned as well.
				 *
				 * Target paths must be absolute.
				 */
				targetPaths: BiomePath[];
			};
	  }
	| "project"
	| "typeAware";
export type ConfigurationPathHint =
	| "none"
	| { fromWorkspace: string }
	| { fromLsp: string }
	| { fromUser: string }
	| { fromUserExternal: string };
export interface ScanProjectResult {
	/**
	 * The configuration of the project after this call, overrides included.
	 *
	 * If the configuration that this call loaded has errors, this is the
	 * configuration that was in effect before the call.
	 */
	configuration?: Configuration;
	/**
	 * Whether the configuration that the project loaded last is in effect.
	 * When it isn't, an error in `diagnostics` blocked it, and the project
	 * kept its previous settings. One of the diagnostics can be an error even
	 * when the configuration is in effect.
	 */
	configurationApplied: boolean;
	/**
	 * A list of child configuration files found inside the project
	 */
	configurationFiles: BiomePath[];
	/**
	 * The path of the configuration file that the project loaded, if any.
	 */
	configurationPath?: BiomePath;
	/**
	 * Diagnostics reported while scanning the project.
	 */
	diagnostics: Diagnostic[];
	/**
	 * Duration of the scan.
	 */
	duration: Duration;
	/**
	 * Where the configuration file was found.
	 */
	loadedLocation?: LoadedLocation;
}
export interface Duration {
	nanos: number;
	secs: number;
}
export type LoadedLocation = "inProject" | "parentFolder" | "userConfigFolder";
/**
 * Processes the selected paths in an open, configured project. Diagnostic
 * filters and limits apply to per-file failures. Writes take effect immediately
 * and are not rolled back on failure. Do not retry the entire request.
 */
export interface TraverseParams {
	diagnostics: TraversalDiagnosticOptions;
	/**
	 * Files and directories resolved against the caller's working directory.
	 */
	paths: BiomePath[];
	plan: TraversalPlan;
	projectKey: ProjectKey;
	/**
	 * Refresh the documents of a persistent workspace after all workers finish.
	 */
	synchronizeWorkspace: boolean;
}
export interface TraversalDiagnosticOptions {
	diagnosticLevel: Severity;
	/**
	 * Limits diagnostic details across files without reducing the totals.
	 * CI passes the limit to each file but keeps all diagnostics returned
	 * for that file. They still count toward the limit for diffs and errors
	 * reported separately.
	 */
	maxDiagnostics: number;
	verbose: boolean;
}
export type TraversalPlan =
	| { process: TraversalOptions }
	| { search: { language: SearchLanguage; pattern: PatternId } };
export interface TraversalOptions {
	enforceAssist: boolean;
	fixFileMode?: FixFileMode;
	mode: TraversalMode;
	only: AnalyzerSelector[];
	skip: AnalyzerSelector[];
	skipParseErrors: boolean;
	suppressionReason?: string;
	write: boolean;
}
export type SearchLanguage = "css" | "js" | "json";
export type PatternId = string;
/**
 * Which fixes should be applied during the analyzing phase
 */
export type FixFileMode =
	"safeFixes" | "safeAndUnsafeFixes" | "applySuppressions";
export type TraversalMode = "check" | "ci" | "lint" | "format";
export type AnalyzerSelector = string;
export interface TraverseResult {
	duration: Duration;
	evaluatedPaths: EvaluatedPath[];
	/**
	 * Diagnostic details in arrival order after filtering and limiting.
	 */
	messages: TraversalMessage[];
	/**
	 * Totals for all processed files, including diagnostics omitted by the limit.
	 */
	stats: TraversalStats;
}
/**
 * Records a processed path and whether the command wrote new content to it.
 */
export interface EvaluatedPath {
	/**
	 * The logical filesystem path that was processed.
	 */
	path: BiomePath;
	/**
	 * Whether processing wrote new content to the path.
	 */
	wasWritten: boolean;
}
export type TraversalMessage =
	| { error: { diagnostic: Diagnostic; useRelativePath: boolean } }
	| {
			diagnostics: {
				diagnostics: Diagnostic[];
				filePath: string;
				sourceCode: string;
			};
	  }
	| { diff: { fileName: string; new: string; old: string; severity: Severity } }
	| {
			searchMatches: {
				filePath: string;
				matches: TextRange[];
				sourceCode: string;
			};
	  };
export interface TraversalStats {
	changed: number;
	/**
	 * Counts diagnostics skipped during file processing plus those over the
	 * shared limit, including file diagnostics that CI keeps.
	 */
	diagnosticsNotPrinted: number;
	errors: number;
	infos: number;
	matches: number;
	skipped: number;
	suggestedFixesSkipped: number;
	/**
	 * Errors encountered while traversing paths, also included in `errors`.
	 */
	traversalErrors: number;
	unchanged: number;
	warnings: number;
}
export interface OpenFileParams {
	content: FileContent;
	documentFileSource?: DocumentFileSource;
	/**
	 * Used to enable further document services e.g. semantic model
	 */
	editorFeatures?: EditorFeatures;
	inlineConfig?: Configuration;
	path: BiomePath;
	/**
	 * Set to `true` to persist the node cache used during parsing, in order to
	 * speed up subsequent reparsing if the document has been edited.
	 *
	 * This should only be enabled if reparsing is to be expected, such as when
	 * the file is opened through the LSP Proxy.
	 */
	persistNodeCache?: boolean;
	projectKey: ProjectKey;
}
export type FileContent =
	| { content: string; type: "fromClient"; version: number }
	| { type: "fromServer" };
export type DocumentFileSource =
	| "Ignore"
	| "Unknown"
	| { Js: JsFileSource }
	| { Json: JsonFileSource }
	| { Css: CssFileSource }
	| { Graphql: GraphqlFileSource }
	| { Html: HtmlFileSource }
	| { Grit: GritFileSource }
	| { Markdown: MdFileSource }
	| { Yaml: YamlFileSource };
export type EditorFeatures = EditorFeature[];
export interface JsFileSource {
	/**
	 * Used to mark if the JavaScript is embedded inside some particular files. This affects the parsing.
	 * For example, if inside an Astro file, a top-level return statement is allowed.
	 */
	embedding_kind: JsEmbeddingKind;
	/**
	 * Marks a Google Apps Script file (detected via the `.gs` extension).
	 * Apps Script is plain JavaScript running in Google's runtime, so it
	 * exposes extra service globals (e.g. `SpreadsheetApp`).
	 */
	is_google_apps_script: boolean;
	language: Language;
	module_kind: ModuleKind;
	variant: LanguageVariant;
	version: LanguageVersion;
}
export interface JsonFileSource {
	allowComments: boolean;
	allowTrailingCommas: boolean;
	kind: JsonSourceKind;
	variant: JsonFileVariant;
}
export interface CssFileSource {
	/**
	 * Used to mark if the CSS is embedded inside some particular files. This affects the parsing.
	 * For example, if inside a styled`` literal, a top-level declaration is allowed.
	 */
	embeddingKind: CssEmbeddingKind;
	language: CssFileLanguage;
	variant: CssVariant;
}
export interface GraphqlFileSource {
	variant: GraphqlVariant;
}
export interface HtmlFileSource {
	/**
	 * Marks HTML embedded inside another language. This affects the formatting.
	 */
	embedding_kind: HtmlEmbeddingKind;
	variant: HtmlVariant;
}
export interface GritFileSource {
	variant: GritVariant;
}
export interface MdFileSource {
	/**
	 * Whether bold, italic, and strikethrough markers follow the
	 * [CommonMark CJK-friendly amendments](https://github.com/tats-u/markdown-cjk-friendly/blob/main/specification.md).
	 * Biome sets it from the `markdown.parser.cjkFriendlyEmphasis` configuration when it opens
	 * the file, replacing any value sent by the client.
	 */
	cjkFriendlyEmphasis?: boolean;
	variant: MarkdownVariant;
}
export type YamlFileSource = {};
export type EditorFeature = "gotoDefinition";
export type JsEmbeddingKind =
	| "None"
	| {
			Astro: {
				/**
				 * Whether the script is inside Astro frontmatter
				 */
				frontmatter: boolean;
				/**
				 * Whether this snippet is from a class-related attribute
				 * (e.g., `class:list={...}` or `class={...}`)
				 */
				is_class_attribute: boolean;
			};
	  }
	| {
			Vue: {
				/**
				 * Whether this embed should be parsed as statements (module/script).
				 * When `false`, the content is parsed as an expression via `parse_template_expression`.
				 * Source-level embeds (`<script>`) use `true`; directives and text expressions use `false`.
				 */
				allow_statements: boolean;
				/**
				 * Whether this is a v-on event handler (e.g., @click="handler")
				 */
				event_handler: boolean;
				/**
				 * Whether this is the value of the `generic` attribute of `<script setup>`
				 * (e.g. `generic="T extends Item"`), which is parsed as a list of type parameters.
				 */
				generics_list: boolean;
				/**
				 * Whether this snippet is from a class-related attribute
				 * (e.g. :class="...")
				 */
				is_class_attribute: boolean;
				/**
				 * Where the bindings are defined
				 */
				is_source: boolean;
				/**
				 * Whether the script is inside script tag with setup attribute
				 */
				setup: boolean;
				/**
				 * Whether this is the value of a slot directive (e.g. `v-slot="{ item }: Props"`),
				 * which is parsed as the parameters of an arrow function.
				 */
				slot_props: boolean;
			};
	  }
	| {
			Svelte: {
				embedding_kind: SvelteEmbeddingKind;
				/**
				 * `file_kind` models whether the Svelte file is a component document or a
				 * source module. That distinction controls whether downstream code
				 * extracts `<script>` content or treats the file as a standalone JS/TS
				 * module.
				 */
				file_kind: SvelteFileKind;
				/**
				 * Whether this snippet is from a class attribute
				 * (e.g. class={...})
				 */
				is_class_attribute: boolean;
				/**
				 * Whether this snippet is from a `<script module>` block, or the legacy
				 * `<script context="module">` block.
				 */
				is_module_script: boolean;
			};
	  }
	| { Mdx: { kind: MdxEmbeddingKind } };
export type Language =
	"javaScript" | { typeScript: { definition_file: boolean } };
/**
 * Is the source file an ECMAScript Module or Script.
 * Changes the parsing semantic.
 */
export type ModuleKind = "script" | "module";
export type LanguageVariant = "standard" | "standardRestricted" | "jsx";
/**
 * Enum of the different ECMAScript standard versions.
 * The versions are ordered in increasing order; The newest version comes last.
 *
 * Defaults to the latest stable ECMAScript standard.
 */
export type LanguageVersion = "eS2022" | "eSNext";
export type JsonSourceKind = "regular" | "biomeJson" | "packageJson";
/**
 * It represents the extension of the file
 */
export type JsonFileVariant = "standard" | "jsonc";
export type CssEmbeddingKind =
	"None" | "Styled" | { Html: EmbeddingHtmlKind } | "HtmlStyleAttribute";
/**
 * The language of the stylesheet.
 */
export type CssFileLanguage = "css" | "scss";
/**
 * Extra CSS features enabled for the file.
 *
 * Currently, Biome aims to be compatible with
 * the latest Recommendation level standards.
 *
 * It also supports Tailwind CSS syntax additions, when the parser option is enabled.
 */
export type CssVariant = "standard" | "cssModules" | "tailwindCss";
/**
 * The style of GraphQL contained in the file.
 */
export type GraphqlVariant = "standard";
/**
 * The language that embeds an HTML source.
 */
export type HtmlEmbeddingKind = "None" | "MarkdownBlock";
export type HtmlVariant =
	{ Standard: HtmlTextExpressions } | "Astro" | "Vue" | "Svelte" | "Angular";
export type GritVariant = "Standard";
export type MarkdownVariant = "Standard";
/**
 * Identifies the parser contract for JavaScript embedded in a Svelte file.
 *
 * Each mode selects the root syntax expected by the parser and records how
 * bindings and references from the snippet participate in the host document.
 */
export type SvelteEmbeddingKind =
	| "Source"
	| "Expression"
	| "TextInterpolation"
	| "SnippetSignature"
	| "EachBinding"
	| "AwaitBinding"
	| "LegacyConst"
	| "Declaration"
	| "Generics";
export type SvelteFileKind = "Component" | "SourceModule";
/**
 * Identifies the JavaScript construct an MDX snippet comes from.
 *
 * MDX keeps the Markdown between an opening and a closing JSX tag outside
 * JavaScript, so each construct is a separate snippet with its own root.
 */
export type MdxEmbeddingKind = "Esm" | "Expression" | "Tag";
export type EmbeddingHtmlKind =
	| "None"
	| "Html"
	| { Vue: { applicability: EmbeddingStyleApplicability } }
	| { Astro: { applicability: EmbeddingStyleApplicability } }
	| { Svelte: { applicability: EmbeddingStyleApplicability } };
export type HtmlTextExpressions = "None" | "Single" | "Double";
/**
 * How the CSS is applied inside a snippet
 */
export type EmbeddingStyleApplicability = "Local" | "Global" | "Unknown";
export interface OpenFileResult {
	diagnostics: Diagnostic[];
}
export interface ChangeFileParams {
	content: string;
	/**
	 * Used to enable further document services e.g. semantic model
	 */
	editorFeatures?: EditorFeatures;
	inlineConfig?: Configuration;
	path: BiomePath;
	projectKey: ProjectKey;
	version: number;
}
export interface ChangeFileResult {
	/**
	 * Problems found while updating dependency and module data.
	 * This does not include lint or parse results for the changed file.
	 */
	diagnostics: Diagnostic[];
}
export interface CloseFileParams {
	path: BiomePath;
	projectKey: ProjectKey;
}
export interface FileExistsParams {
	filePath: BiomePath;
}
export interface PathIsIgnoredParams {
	/**
	 * Whether the path is ignored for specific features e.g. `formatter.includes`.
	 * When this field is empty, Biome checks only `files.includes`.
	 */
	features: FeatureName;
	/**
	 * Controls whether the ignore checks also cover the directories that contain the path.
	 */
	ignoreKind: IgnoreKind;
	/**
	 * Whether the path is a directory. Used to skip stat calls when the caller
	 * already knows the file type from the filesystem traversal.
	 */
	isDir?: boolean;
	/**
	 * The path to inspect
	 */
	path: BiomePath;
	projectKey: ProjectKey;
}
export interface UpdateModuleGraphParams {
	path: BiomePath;
	projectKey: ProjectKey;
	/**
	 * The kind of update to apply to the module graph
	 */
	updateKind: UpdateKind;
}
export type UpdateKind = "addOrUpdate" | "remove";
export interface GetSyntaxTreeParams {
	path: BiomePath;
	projectKey: ProjectKey;
}
export interface GetSyntaxTreeResult {
	ast: string;
	cst: string;
}
export interface CheckFileSizeParams {
	path: BiomePath;
	projectKey: ProjectKey;
}
export interface CheckFileSizeResult {
	fileSize: number;
	limit: number;
}
export interface GetFileContentParams {
	path: BiomePath;
	projectKey: ProjectKey;
}
export interface GetControlFlowGraphParams {
	cursor: TextSize;
	path: BiomePath;
	projectKey: ProjectKey;
}
export interface GetFormatterIRParams {
	path: BiomePath;
	projectKey: ProjectKey;
}
export interface GetTypeInfoParams {
	path: BiomePath;
	projectKey: ProjectKey;
}
export interface GetRegisteredTypesParams {
	path: BiomePath;
	projectKey: ProjectKey;
}
export interface GetSemanticModelParams {
	path: BiomePath;
	projectKey: ProjectKey;
}
export type GetModuleGraphParams = {};
export interface GetModuleGraphResult {
	data: Record<string, SerializedModuleInfo>;
}
export type SerializedModuleInfo =
	| { js: SerializedJsModuleInfo }
	| { css: SerializedCssModuleInfo }
	| { html: SerializedHtmlModuleInfo };
export interface SerializedJsModuleInfo {
	/**
	 * Dynamic imports.
	 */
	dynamicImports: string[];
	/**
	 * Exported symbols.
	 */
	exports: string[];
	/**
	 * CSS class names referenced in JSX `className` or `class` attributes.
	 */
	referencedClasses: string[];
	/**
	 * Map of all the paths from static imports in the module.
	 *
	 * Maps from the source specifier name to the absolute path it resolves to.
	 * Specifiers that could not be resolved to an absolute will map to the
	 * specifier itself.
	 *
	 * ## Example
	 *
	 * ```json
	 * {
	 *   "./foo": "/absolute/path/to/foo.js",
	 *   "react": "react"
	 * }
	 * ```
	 */
	staticImportPaths: Record<string, string>;
	/**
	 * Map of all static imports found in the module.
	 *
	 * Maps each local imported name to its source module specifier.
	 */
	staticImports: Record<string, string>;
}
export interface SerializedCssModuleInfo {
	/**
	 * Set of all CSS class names defined in this file.
	 */
	classes: string[];
	/**
	 * Map of all static imports found in the module.
	 *
	 * Contains the import specifiers as they appeared in source text.
	 */
	imports: string[];
}
export interface SerializedHtmlModuleInfo {
	/**
	 * CSS class names referenced in `class` attributes.
	 */
	referencedClasses: string[];
	/**
	 * CSS class names defined in `<style>` blocks.
	 */
	styleClasses: string[];
}
export interface PullDiagnosticsParams {
	categories: RuleCategories;
	/**
	 * Minimum severity for a diagnostic to be included. Diagnostics with a
	 * severity below this threshold are ignored entirely (not counted, not
	 * serialized). Defaults to [`Severity::Hint`] (include everything).
	 */
	diagnosticLevel?: Severity;
	/**
	 * Rules to apply on top of the configuration
	 */
	enabledRules?: AnalyzerSelector[];
	/**
	 * When true, promote assist diagnostics (`assist/*`) to error severity
	 * before applying the diagnostic_level filter.
	 */
	enforceAssist?: boolean;
	/**
	 * When `true`, diagnostics include code suggestions for rule fixes.
	 */
	includeCodeFix?: boolean;
	inlineConfig?: Configuration;
	/**
	 * Max limit of diagnostics types to pull. This limit is meant to cap the number of [Diagnostic] to pull.
	 * However, the workspace still processes ALL diagnostics coming from the analyzer to compute their severity.
	 * If no value is provided, the workspace will pull all diagnostics.
	 */
	maxDiagnostics?: number;
	only?: AnalyzerSelector[];
	path: BiomePath;
	projectKey: ProjectKey;
	skip?: AnalyzerSelector[];
}
export type RuleCategories = RuleCategory[];
export type RuleCategory = "syntax" | "lint" | "action" | "transformation";
export interface PullDiagnosticsResult {
	diagnostics: Diagnostic[];
	errors: number;
	infos: number;
	/**
	 * Number of parse errors (subset of `errors`). Used by `--skip-parse-errors`
	 * to distinguish parse errors from analyzer errors.
	 */
	parseErrors: number;
	skippedDiagnostics: number;
	warnings: number;
}
export interface ProcessFileParams {
	categories: RuleCategories;
	content: FileContent;
	diagnosticLevel: Severity;
	enabledRules?: AnalyzerSelector[];
	enforceAssist: boolean;
	fixFileMode?: FixFileMode;
	format: boolean;
	includeCodeFix: boolean;
	maxDiagnostics?: number;
	only?: AnalyzerSelector[];
	path: BiomePath;
	projectKey: ProjectKey;
	skip?: AnalyzerSelector[];
	skipParseErrors: boolean;
	suppressionReason?: string;
	write: boolean;
}
export interface ProcessFileResult {
	appliedFixes: number;
	diagnostics: Diagnostic[];
	errors: number;
	formatWithErrorsDisabled: boolean;
	infos: number;
	output?: string;
	parseErrors: number;
	skippedDiagnostics: number;
	skippedSuggestedFixes: number;
	warnings: number;
}
export interface PullActionsParams {
	categories?: RuleCategories;
	/**
	 * When `false`, returned actions have `suggestion: None` (no `BatchMutation`
	 * computed). Used by `codeAction/resolve` to defer edit computation.
	 */
	computeActions?: boolean;
	enabledRules?: AnalyzerSelector[];
	inlineConfig?: Configuration;
	only?: AnalyzerSelector[];
	path: BiomePath;
	projectKey: ProjectKey;
	range?: TextRange;
	skip?: AnalyzerSelector[];
	suppressionReason?: string;
}
export interface PullActionsResult {
	actions: CodeAction[];
}
export interface CodeAction {
	applicability?: Applicability;
	category: ActionCategory;
	offset?: TextSize;
	ruleName?: [string, string];
	/**
	 * The computed code suggestion with text edit. `None` when the action was
	 * returned without computing edits (deferred for `codeAction/resolve`).
	 */
	suggestion?: CodeSuggestion;
}
/**
 * Indicates how a tool should manage this suggestion.
 */
export type Applicability = "always" | "maybeIncorrect";
/**
 * The category of a code action, this type maps directly to the
 * [CodeActionKind] type in the Language Server Protocol specification
 *
 * [CodeActionKind]: https://microsoft.github.io/language-server-protocol/specifications/lsp/3.17/specification/#codeActionKind
 */
export type ActionCategory =
	| { quickFix: string }
	| { refactor: RefactorKind }
	| { source: SourceActionKind }
	| { other: OtherActionCategory };
/**
 * A Suggestion that is provided by Biome's linter, and
 * can be reported to the user, and can be automatically
 * applied if it has the right [`Applicability`].
 */
export interface CodeSuggestion {
	applicability: Applicability;
	labels: TextRange[];
	msg: MarkupBuf;
	span: TextRange;
	suggestion: TextEdit;
}
/**
 * The sub-category of a refactor code action.
 *
 * [Check the LSP spec](https://microsoft.github.io/language-server-protocol/specifications/lsp/3.17/specification/#codeActionKind) for more information:
 */
export type RefactorKind =
	"none" | "extract" | "inline" | "rewrite" | { other: string };
/**
 * The sub-category of a source code action
 */
export type SourceActionKind =
	"fixAll" | "none" | "organizeImports" | { other: string };
export type OtherActionCategory =
	"inlineSuppression" | "toplevelSuppression" | { generic: string };
export interface PullDiagnosticsAndActionsParams {
	categories?: RuleCategories;
	enabledRules?: AnalyzerSelector[];
	inlineConfig?: Configuration;
	only?: AnalyzerSelector[];
	path: BiomePath;
	projectKey: ProjectKey;
	skip?: AnalyzerSelector[];
}
export interface PullDiagnosticsAndActionsResult {
	diagnostics: [Diagnostic, CodeAction[]][];
}
export interface FormatFileParams {
	inlineConfig?: Configuration;
	path: BiomePath;
	projectKey: ProjectKey;
}
/**
 * The code printed for a document of source `S`.
 *
 * Positions and ranges use the types of `S`, including the positions in the
 * printed code.
 */
export interface Printed {
	code: string;
	range?: TextRange;
	sourcemap: SourceMarker[];
	verbatimRanges: TextRange[];
}
/**
 * Lightweight sourcemap marker between source and output tokens
 */
export interface SourceMarker {
	/**
	 * Position of the marker in the output code
	 */
	dest: TextSize;
	/**
	 * Position of the marker in the original source
	 */
	source: TextSize;
}
export interface FormatRangeParams {
	inlineConfig?: Configuration;
	path: BiomePath;
	projectKey: ProjectKey;
	range: TextRange;
}
export interface FormatOnTypeParams {
	inlineConfig?: Configuration;
	offset: TextSize;
	path: BiomePath;
	projectKey: ProjectKey;
}
export interface FixFileParams {
	/**
	 * Rules to apply to the file
	 */
	enabledRules?: AnalyzerSelector[];
	fixFileMode: FixFileMode;
	inlineConfig?: Configuration;
	only?: AnalyzerSelector[];
	path: BiomePath;
	projectKey: ProjectKey;
	ruleCategories: RuleCategories;
	shouldFormat: boolean;
	skip?: AnalyzerSelector[];
	suppressionReason?: string;
}
export interface FixFileResult {
	/**
	 * List of all the code actions applied to the file
	 */
	actions: FixAction[];
	/**
	 * New source code for the file with all fixes applied
	 */
	code: string;
	/**
	 * Number of errors
	 */
	errors: number;
	/**
	 * number of skipped suggested fixes
	 */
	skippedSuggestedFixes: number;
}
export interface FixAction {
	/**
	 * Source range at which this action was applied
	 */
	range: TextRange;
	/**
	 * Name of the rule group and rule that emitted this code action
	 */
	rule_name?: [string, string];
}
export interface RenameParams {
	newName: string;
	path: BiomePath;
	projectKey: ProjectKey;
	symbolAt: TextSize;
}
export interface RenameResult {
	/**
	 * List of text edit operations to apply on the source code
	 */
	indels: TextEdit;
	/**
	 * Range of source code modified by this rename operation
	 */
	range: TextRange;
}
export interface ParsePatternParams {
	defaultLanguage: SearchLanguage;
	pattern: string;
}
export interface ParsePatternResult {
	patternId: PatternId;
}
export interface SearchPatternParams {
	path: BiomePath;
	pattern: PatternId;
	projectKey: ProjectKey;
}
export interface SearchResults {
	matches: TextRange[];
	path: BiomePath;
}
export interface DropPatternParams {
	pattern: PatternId;
}
export interface Workspace {
	fileFeatures(params: SupportsFeatureParams): Promise<FileFeaturesResult>;
	notifyFilesChanged(
		params: NotifyFilesChangedParams,
	): Promise<NotifyFilesChangedResult>;
	openProject(params: OpenProjectParams): Promise<OpenProjectResult>;
	scanProject(params: ScanProjectParams): Promise<ScanProjectResult>;
	traverse(params: TraverseParams): Promise<TraverseResult>;
	openFile(params: OpenFileParams): Promise<OpenFileResult>;
	changeFile(params: ChangeFileParams): Promise<ChangeFileResult>;
	closeFile(params: CloseFileParams): Promise<null>;
	fileExists(params: FileExistsParams): Promise<boolean>;
	isPathIgnored(params: PathIsIgnoredParams): Promise<boolean>;
	updateModuleGraph(params: UpdateModuleGraphParams): Promise<null>;
	getSyntaxTree(params: GetSyntaxTreeParams): Promise<GetSyntaxTreeResult>;
	checkFileSize(params: CheckFileSizeParams): Promise<CheckFileSizeResult>;
	getFileContent(params: GetFileContentParams): Promise<string>;
	getControlFlowGraph(params: GetControlFlowGraphParams): Promise<string>;
	getFormatterIr(params: GetFormatterIRParams): Promise<string>;
	getTypeInfo(params: GetTypeInfoParams): Promise<string>;
	getRegisteredTypes(params: GetRegisteredTypesParams): Promise<string>;
	getSemanticModel(params: GetSemanticModelParams): Promise<string>;
	getModuleGraph(params: GetModuleGraphParams): Promise<GetModuleGraphResult>;
	pullDiagnostics(
		params: PullDiagnosticsParams,
	): Promise<PullDiagnosticsResult>;
	processFile(params: ProcessFileParams): Promise<ProcessFileResult>;
	pullActions(params: PullActionsParams): Promise<PullActionsResult>;
	pullDiagnosticsAndActions(
		params: PullDiagnosticsAndActionsParams,
	): Promise<PullDiagnosticsAndActionsResult>;
	formatFile(params: FormatFileParams): Promise<Printed>;
	formatRange(params: FormatRangeParams): Promise<Printed>;
	formatOnType(params: FormatOnTypeParams): Promise<Printed>;
	fixFile(params: FixFileParams): Promise<FixFileResult>;
	rename(params: RenameParams): Promise<RenameResult>;
	parsePattern(params: ParsePatternParams): Promise<ParsePatternResult>;
	searchPattern(params: SearchPatternParams): Promise<SearchResults>;
	dropPattern(params: DropPatternParams): Promise<null>;
	destroy(): void;
}
export function createWorkspace(transport: Transport): Workspace {
	return {
		fileFeatures(params) {
			return transport.request("biome/file_features", params);
		},
		notifyFilesChanged(params) {
			return transport.request("biome/notify_files_changed", params);
		},
		openProject(params) {
			return transport.request("biome/open_project", params);
		},
		scanProject(params) {
			return transport.request("biome/scan_project", params);
		},
		traverse(params) {
			return transport.request("biome/traverse", params);
		},
		openFile(params) {
			return transport.request("biome/open_file", params);
		},
		changeFile(params) {
			return transport.request("biome/change_file", params);
		},
		closeFile(params) {
			return transport.request("biome/close_file", params);
		},
		fileExists(params) {
			return transport.request("biome/file_exists", params);
		},
		isPathIgnored(params) {
			return transport.request("biome/is_path_ignored", params);
		},
		updateModuleGraph(params) {
			return transport.request("biome/update_module_graph", params);
		},
		getSyntaxTree(params) {
			return transport.request("biome/get_syntax_tree", params);
		},
		checkFileSize(params) {
			return transport.request("biome/check_file_size", params);
		},
		getFileContent(params) {
			return transport.request("biome/get_file_content", params);
		},
		getControlFlowGraph(params) {
			return transport.request("biome/get_control_flow_graph", params);
		},
		getFormatterIr(params) {
			return transport.request("biome/get_formatter_ir", params);
		},
		getTypeInfo(params) {
			return transport.request("biome/get_type_info", params);
		},
		getRegisteredTypes(params) {
			return transport.request("biome/get_registered_types", params);
		},
		getSemanticModel(params) {
			return transport.request("biome/get_semantic_model", params);
		},
		getModuleGraph(params) {
			return transport.request("biome/get_module_graph", params);
		},
		pullDiagnostics(params) {
			return transport.request("biome/pull_diagnostics", params);
		},
		processFile(params) {
			return transport.request("biome/process_file", params);
		},
		pullActions(params) {
			return transport.request("biome/pull_actions", params);
		},
		pullDiagnosticsAndActions(params) {
			return transport.request("biome/pull_diagnostics_and_actions", params);
		},
		formatFile(params) {
			return transport.request("biome/format_file", params);
		},
		formatRange(params) {
			return transport.request("biome/format_range", params);
		},
		formatOnType(params) {
			return transport.request("biome/format_on_type", params);
		},
		fixFile(params) {
			return transport.request("biome/fix_file", params);
		},
		rename(params) {
			return transport.request("biome/rename", params);
		},
		parsePattern(params) {
			return transport.request("biome/parse_pattern", params);
		},
		searchPattern(params) {
			return transport.request("biome/search_pattern", params);
		},
		dropPattern(params) {
			return transport.request("biome/drop_pattern", params);
		},
		destroy() {
			transport.destroy();
		},
	};
}
