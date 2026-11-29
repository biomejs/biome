// Extract the value forms of utilities that generate the same CSS, so that a
// linter can suggest the canonical form of a class.
//
// Every form is checked by compiling both classes with Tailwind and comparing
// the CSS, apart from the selector:
//
//   - Theme values: `rounded-lg` generates the CSS of `rounded-[var(--radius-lg)]`,
//     and the CSS of `rounded-[0.5rem]` with `var(--radius-lg)` in place of
//     `0.5rem`. Checked with a probe key and with every default key.
//   - The spacing scale: `w-4` generates the CSS of
//     `w-[calc(var(--spacing)*4)]`, and the CSS of `w-[1rem]` with
//     `calc(var(--spacing) * 4)` in place of `1rem`.
//   - Bare values: `z-10` generates the CSS of `z-[10]`.
//   - Arbitrary properties: `w-[10px]` generates the CSS of `[width:10px]`, and
//     `flex` the CSS of `[display:flex]`.
//
// The forms are extracted from every release listed in `RELEASES`, and each
// form records the oldest release from which every later release has it, so
// that a project that can install an older release isn't told to use a
// utility that release doesn't have.

import fs from "node:fs/promises";
import path from "node:path";

import { tailwindRootOf } from "./css-helpers.js";
import {
	extractThemeKeys,
	type ThemeKeysByPrefix,
} from "./extract-theme-keys.js";
import {
	type DesignSystem,
	type ExtractedUtilities,
	loadProbeDesignSystem,
	type PropertySort,
} from "./extract-utilities.js";
import {
	ARBITRARY_PROBES,
	NAMESPACE_PROBE_VALUE,
	NONSENSE_PROBE,
	probeToken,
} from "./probe-samples.js";
import {
	prefixOf,
	type ThemeNamespacePrefix,
	type ThemeNamespaceVariant,
} from "./theme-namespaces.js";
import type { NamedValueType } from "./value-types.js";

// The Tailwind releases the forms are checked against, oldest first: the
// first release of each minor version, and the installed `tailwindcss` last.
// `name` is the variant of the Rust `TailwindVersion` enum.
const RELEASES = [
	{ name: "V4_0", pkg: "tailwindcss-4.0" },
	{ name: "V4_1", pkg: "tailwindcss-4.1" },
	{ name: "V4_2", pkg: "tailwindcss-4.2" },
	{ name: "V4_3", pkg: "tailwindcss" },
] as const;

export type TailwindVersionName = (typeof RELEASES)[number]["name"];

// The oldest release from which every later release has a form.
type Since = { since: TailwindVersionName };

// A theme namespace a functional utility takes keys of, and the arbitrary
// values that generate the same CSS as a key.
export type ThemeValueForm = {
	namespace: ThemeNamespaceVariant;
	// Since when `R-K` generates the CSS of `R-[var(--N-K)]` and of
	// `R-(--N-K)`, or `null` when it doesn't.
	variable: TailwindVersionName | null;
	// Since when `R-[V]` generates the CSS of `R-K` with `V` in place of
	// `var(--N-K)`, where `V` is the value of `--N-K`, or `null`.
	value: TailwindVersionName | null;
};

// A functional utility whose arbitrary value `R-[V]` generates the single
// declaration `P: V`, and the placement of the branch that takes it.
export type PropertyUtility = Since & {
	basename: string;
	sort: PropertySort;
	// Tells the branch apart from the other branches of the utility.
	branch: string;
};

export type ExtractedValueForms = {
	themeValues: Map<string, ThemeValueForm[]>;
	spacing: Map<string, Since>;
	bareValues: Map<string, (Since & { type: NamedValueType })[]>;
	// The unit a functional utility adds to a bare number, as `border-2`
	// generates the CSS of `border-[2px]`.
	bareUnits: Map<string, Since & { unit: string }>;
	propertyUtilities: Map<string, PropertyUtility[]>;
	// `P:V` to the static utility that generates only `P: V`.
	staticDeclarations: Map<string, Since & { name: string }>;
	// `R:V` to the static utility that generates the CSS of `R-[V]`, such as
	// `size-px` for `size:1px`.
	staticValues: Map<string, Since & { name: string }>;
	// The default theme values, by namespace prefix and key.
	themeKeys: Map<ThemeNamespacePrefix, Map<string, Since & { value: string }>>;
	// The default value of `--spacing`.
	defaultSpacing: string;
};

// The values a bare value branch is probed with.
const BARE_VALUE_PROBES: Partial<Record<NamedValueType, string>> = {
	Integer: "7",
	Number: "1.5",
	Percentage: "25%",
	Ratio: "1/2",
};

// Utilities that `noTailwindLegacyUtilities` replaces, so they're never
// suggested. A name ending in `-` stands for every name it starts.
const LEGACY_UTILITIES = [
	"bg-gradient-to",
	"bg-gradient-to-",
	"bg-left-bottom",
	"bg-left-top",
	"bg-right-bottom",
	"bg-right-top",
	"break-words",
	"decoration-clone",
	"decoration-slice",
	"end",
	"end-",
	"flex-grow",
	"flex-grow-",
	"flex-shrink",
	"flex-shrink-",
	"max-w-screen-",
	"object-left-bottom",
	"object-left-top",
	"object-right-bottom",
	"object-right-top",
	"order-none",
	"overflow-ellipsis",
	"start",
	"start-",
];

function isLegacy(name: string): boolean {
	return LEGACY_UTILITIES.some((legacy) =>
		legacy.endsWith("-") ? name.startsWith(legacy) : name === legacy,
	);
}

// `CSS.escape`, which Tailwind uses to write a class as a selector.
function cssEscape(value: string): string {
	let result = "";
	for (let i = 0; i < value.length; i++) {
		const code = value.charCodeAt(i);
		const isDigit = code >= 48 && code <= 57;
		if (code === 0) {
			result += "\uFFFD";
		} else if (
			(code >= 1 && code <= 31) ||
			code === 127 ||
			(i === 0 && isDigit) ||
			(i === 1 && isDigit && value.charCodeAt(0) === 45)
		) {
			result += `\\${code.toString(16)} `;
		} else if (i === 0 && value.length === 1 && code === 45) {
			result += `\\${value[i]}`;
		} else if (
			code >= 128 ||
			code === 45 ||
			code === 95 ||
			isDigit ||
			(code >= 65 && code <= 90) ||
			(code >= 97 && code <= 122)
		) {
			result += value[i];
		} else {
			result += `\\${value[i]}`;
		}
	}
	return result;
}

// The units a functional utility can add to a bare number.
const BARE_UNITS = ["px", "%"];

// The CSS Tailwind generates for `className`, with `&` in place of the class
// in selectors.
function cssOf(ds: DesignSystem, className: string): string | null {
	const [css] = ds.candidatesToCss([className]);
	if (!css) return null;
	return css.replaceAll(`.${cssEscape(className)}`, "&");
}

// The property and value of CSS that holds a single declaration for the
// class itself, and nothing else.
function singleDeclaration(css: string | null): [string, string] | null {
	const match = css?.match(/^& \{\n {2}([a-z-]+): ([^;\n]+);\n\}\n$/);
	return match ? [match[1], match[2]] : null;
}

// An arbitrary value that Tailwind reads as `value`.
function arbitrary(value: string): string {
	return value.replaceAll(" ", "_");
}

// Extracts the forms of the installed `tailwindcss`, with the release each
// form is available since. `utilities` lists the utilities of the installed
// release, and older releases are checked for the same utilities.
export async function extractValueForms(
	utilities: ExtractedUtilities,
): Promise<ExtractedValueForms> {
	const installed = JSON.parse(
		await fs.readFile(
			path.join(tailwindRootOf("tailwindcss"), "package.json"),
			"utf8",
		),
	).version;
	const newest = RELEASES[RELEASES.length - 1].name;
	if (!installed.startsWith(`${newest.slice(1).replace("_", ".")}.`)) {
		throw new Error(
			`tailwindcss ${installed} isn't ${newest}: add its release to RELEASES and to the Rust \`TailwindVersion\` enum`,
		);
	}
	const releases: ExtractedValueForms[] = [];
	for (const { pkg } of RELEASES) {
		releases.push(await extractReleaseForms(utilities, pkg));
	}
	const latest = releases[releases.length - 1];
	const keySets = releases.map(
		(forms) => new Set([...formKeys(forms)].map(([key]) => key)),
	);
	for (const forms of releases) {
		if (forms.defaultSpacing !== latest.defaultSpacing) {
			throw new Error("the default `--spacing` changed between releases");
		}
	}
	for (const [key, setSince] of formKeys(latest)) {
		let oldest = keySets.length - 1;
		while (oldest > 0 && keySets[oldest - 1].has(key)) oldest--;
		setSince(RELEASES[oldest].name);
	}
	return latest;
}

// Lists the forms of `forms` by a key that is the same for the same form in
// every release, each with a function that sets the release the form is
// available since.
function* formKeys(
	forms: ExtractedValueForms,
): Generator<[string, (since: TailwindVersionName) => void]> {
	for (const [root, list] of forms.themeValues) {
		for (const form of list) {
			if (form.variable !== null) {
				yield [
					`theme|${root}|${form.namespace}|variable`,
					(since) => {
						form.variable = since;
					},
				];
			}
			if (form.value !== null) {
				yield [
					`theme|${root}|${form.namespace}|value`,
					(since) => {
						form.value = since;
					},
				];
			}
		}
	}
	const sinceOf =
		(entry: Since) =>
		(since: TailwindVersionName): void => {
			entry.since = since;
		};
	for (const [root, entry] of forms.spacing) {
		yield [`spacing|${root}`, sinceOf(entry)];
	}
	for (const [root, list] of forms.bareValues) {
		for (const entry of list) {
			yield [`bare|${root}|${entry.type}`, sinceOf(entry)];
		}
	}
	for (const [root, entry] of forms.bareUnits) {
		yield [`unit|${root}|${entry.unit}`, sinceOf(entry)];
	}
	for (const [property, list] of forms.propertyUtilities) {
		for (const entry of list) {
			yield [
				`property|${property}|${entry.basename}|${entry.branch}`,
				sinceOf(entry),
			];
		}
	}
	for (const [declaration, entry] of forms.staticDeclarations) {
		yield [`declaration|${declaration}|${entry.name}`, sinceOf(entry)];
	}
	for (const [value, entry] of forms.staticValues) {
		yield [`static|${value}|${entry.name}`, sinceOf(entry)];
	}
	for (const [prefix, keys] of forms.themeKeys) {
		for (const [key, entry] of keys) {
			yield [`key|${prefix}${key}|${entry.value}`, sinceOf(entry)];
		}
	}
}

// Extracts the forms of the Tailwind package `pkg`, available since its own
// release.
async function extractReleaseForms(
	utilities: ExtractedUtilities,
	pkg: string,
): Promise<ExtractedValueForms> {
	const since = RELEASES.find((release) => release.pkg === pkg)?.name;
	if (!since) throw new Error(`unknown Tailwind package ${pkg}`);
	const ds = await loadProbeDesignSystem(pkg);
	// Some static utilities read the theme, as `rounded` reads the deprecated
	// `--radius`. A stylesheet can change those, so only utilities whose CSS
	// stays the same without any theme are suggested.
	const themeless = await loadProbeDesignSystem(pkg, "@theme { --*: initial; }");
	const readsTheme = (name: string) => cssOf(themeless, name) !== cssOf(ds, name);
	const themeKeys = await extractThemeKeys(pkg);
	const themeCss = await fs.readFile(
		path.join(tailwindRootOf(pkg), "theme.css"),
		"utf8",
	);
	const spacingMatch = themeCss.match(/^\s*--spacing:\s*([^;]+);/m);
	if (!spacingMatch) throw new Error("theme.css doesn't define `--spacing`");
	// Variables such as `--text-lg--line-height`, which pair a value with a
	// theme key.
	const companions = [...themeCss.matchAll(/^\s*(--[a-z0-9-]+?)--[a-z-]+:/gm)];
	const keysWithCompanions = new Set(companions.map((match) => match[1]));
	const staticNames = new Set(utilities.static.map((u) => u.name));

	const themeValues = new Map<string, ThemeValueForm[]>();
	const spacing = new Map<string, Since>();
	const bareValues = new Map<string, (Since & { type: NamedValueType })[]>();
	const bareUnits = new Map<string, Since & { unit: string }>();
	const propertyUtilities = new Map<string, PropertyUtility[]>();

	for (const utility of utilities.functional) {
		const root = utility.basename;
		if (isLegacy(root)) continue;

		const forms: ThemeValueForm[] = [];
		for (const branch of utility.namedBranches) {
			if (branch.kind !== "Theme") continue;
			const form = themeValueForm(ds, root, branch.namespace, {
				themeKeys,
				staticNames,
				keysWithCompanions,
			});
			if (form.variable || form.value) {
				forms.push({
					namespace: branch.namespace,
					variable: form.variable ? since : null,
					value: form.value ? since : null,
				});
			}
		}
		if (forms.length > 0) themeValues.set(root, forms);

		if (
			utility.namedBranches.some(
				(b) => b.kind === "Typed" && b.value_type === "Multiplier",
			) &&
			takesSpacingScale(ds, root)
		) {
			spacing.set(root, { since });
		}

		const types: (Since & { type: NamedValueType })[] = [];
		for (const branch of utility.namedBranches) {
			if (branch.kind !== "Typed") continue;
			const probe = BARE_VALUE_PROBES[branch.value_type];
			if (probe === undefined) continue;
			const css = cssOf(ds, `${root}-${probe}`);
			if (css !== null && css === cssOf(ds, `${root}-[${probe}]`)) {
				types.push({ since, type: branch.value_type });
			}
		}
		if (types.length > 0) bareValues.set(root, types);

		if (
			utility.namedBranches.some(
				(b) =>
					b.kind === "Typed" &&
					(b.value_type === "Integer" || b.value_type === "Multiplier"),
			)
		) {
			const css = cssOf(ds, `${root}-7`);
			const unit = BARE_UNITS.find(
				(unit) => css !== null && css === cssOf(ds, `${root}-[7${unit}]`),
			);
			if (unit !== undefined) bareUnits.set(root, { since, unit });
		}

		for (const branch of utility.arbitraryBranches) {
			const probe =
				branch.kind === "Fallback"
					? { marker: null, value: NONSENSE_PROBE }
					: ARBITRARY_PROBES.find((p) => p.type === branch.value_type);
			if (!probe || probe.value.includes("_")) continue;
			const hint = probe.marker === null ? "" : `${probe.marker}:`;
			const declaration = singleDeclaration(
				cssOf(ds, `${root}-[${hint}${probe.value}]`),
			);
			if (!declaration || declaration[1] !== probe.value) continue;
			const [property] = declaration;
			let list = propertyUtilities.get(property);
			if (!list) {
				list = [];
				propertyUtilities.set(property, list);
			}
			list.push({
				since,
				basename: root,
				sort: branch.sort,
				branch:
					branch.kind === "Fallback" ? "Fallback" : `Typed ${branch.value_type}`,
			});
		}
	}

	const staticDeclarations = new Map<string, Since & { name: string }>();
	const ambiguous = new Set<string>();
	for (const { name } of utilities.static) {
		if (isLegacy(name) || readsTheme(name)) continue;
		const css = cssOf(ds, name);
		const declaration = singleDeclaration(css);
		if (!declaration) continue;
		const [property, value] = declaration;
		if (property.startsWith("--")) continue;
		if (cssOf(ds, `[${property}:${arbitrary(value)}]`) !== css) continue;
		const key = `${property}:${value}`;
		if (staticDeclarations.has(key)) ambiguous.add(key);
		staticDeclarations.set(key, { since, name });
	}
	for (const key of ambiguous) staticDeclarations.delete(key);

	// A static utility often has the name of a functional root followed by a
	// name for one of its values, as `size-px` has. Bare functional roots that
	// compile on their own, such as `shrink`, count too.
	const roots = utilities.functional
		.map((u) => u.basename)
		.filter((root) => !isLegacy(root));
	// Keywords that a functional utility takes, such as `auto` in `z-auto`,
	// count too.
	const staticCandidates = [
		...utilities.static.map((u) => u.name),
		...utilities.functional
			.filter((u) => u.bare !== null)
			.map((u) => u.basename),
		...utilities.functional.flatMap((u) =>
			u.namedBranches.flatMap((b) =>
				b.kind === "Keyword"
					? b.keywords.map((keyword) => `${u.basename}-${keyword}`)
					: [],
			),
		),
	].filter((name) => !isLegacy(name) && !readsTheme(name));
	const staticValues = new Map<string, Since & { name: string }>();
	const ambiguousValues = new Set<string>();
	for (const name of staticCandidates) {
		const css = cssOf(ds, name);
		if (css === null) continue;
		// The value can be a whole declaration value, or a part of one, as
		// `1px` is in the `calc(1px * …)` of `space-x-px`.
		const values = new Set<string>();
		for (const [, value] of css.matchAll(/^ +[a-z-]+: ([^;\n]+);$/gm)) {
			values.add(value);
			for (const [part] of value.matchAll(/-?[0-9.]+[a-z%]*|[a-z][a-z-]*/g)) {
				values.add(part);
			}
		}
		for (const root of roots) {
			if (name !== root && !name.startsWith(`${root}-`)) continue;
			for (const value of values) {
				if (cssOf(ds, `${root}-[${arbitrary(value)}]`) !== css) continue;
				const key = `${root}:${value}`;
				if (staticValues.has(key) && staticValues.get(key)?.name !== name) {
					ambiguousValues.add(key);
				}
				staticValues.set(key, { since, name });
			}
		}
	}
	for (const key of ambiguousValues) staticValues.delete(key);

	return {
		themeValues,
		spacing,
		bareValues,
		bareUnits,
		propertyUtilities,
		staticDeclarations,
		staticValues,
		themeKeys: new Map(
			[...themeKeys].map(([prefix, keys]) => [
				prefix,
				new Map(
					[...keys].map(([key, value]) => [key, { since, value }]),
				),
			]),
		),
		defaultSpacing: spacingMatch[1].trim(),
	};
}

// Checks the value forms of the keys of `namespace` for the functional
// utility `root`, with the probe key and every default key that has no
// companion variable such as `--text-lg--line-height`. A key that is also a
// static utility, such as `rounded-full`, generates the CSS of that utility,
// so it is skipped.
function themeValueForm(
	ds: DesignSystem,
	root: string,
	namespace: ThemeNamespaceVariant,
	ctx: {
		themeKeys: ThemeKeysByPrefix;
		staticNames: Set<string>;
		keysWithCompanions: Set<string>;
	},
): { variable: boolean; value: boolean } {
	const prefix = prefixOf(namespace);
	if (!prefix) throw new Error(`no prefix for namespace ${namespace}`);
	const defaults = ctx.themeKeys.get(prefix) ?? new Map<string, string>();
	const keys: [string, string][] = [
		[probeToken(namespace), NAMESPACE_PROBE_VALUE[namespace]],
	];
	for (const [key, value] of defaults) {
		if (
			!ctx.keysWithCompanions.has(`${prefix}${key}`) &&
			!ctx.staticNames.has(`${root}-${key}`)
		) {
			keys.push([key, value]);
		}
	}
	let variable = true;
	let value = true;
	for (const [key, keyValue] of keys) {
		const named = cssOf(ds, `${root}-${key}`);
		if (named === null) {
			variable = false;
			value = false;
			break;
		}
		const reference = `var(${prefix}${key})`;
		variable &&= cssOf(ds, `${root}-[${reference}]`) === named;
		variable &&= cssOf(ds, `${root}-(${prefix}${key})`) === named;
		value &&=
			!named.includes(`${reference},`) &&
			cssOf(ds, `${root}-[${arbitrary(keyValue)}]`) ===
				named.replaceAll(reference, keyValue);
	}
	return { variable, value };
}

// Whether `root-4` generates the CSS of `root-[calc(var(--spacing)*4)]`, and
// the CSS of `root-[1rem]` with `calc(var(--spacing) * 4)` in place of
// `1rem`.
function takesSpacingScale(ds: DesignSystem, root: string): boolean {
	const named = cssOf(ds, `${root}-4`);
	return (
		named !== null &&
		cssOf(ds, `${root}-[calc(var(--spacing)*4)]`) === named &&
		cssOf(ds, `${root}-[1rem]`) ===
			named.replaceAll("calc(var(--spacing) * 4)", "1rem")
	);
}
