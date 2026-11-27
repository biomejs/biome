// Extract utility metadata from a Tailwind v4 design system.
//
// Strategy:
//   1. Build a custom CSS that imports tailwindcss and adds an `@theme`
//      block injecting a UNIQUE probe token into every theme namespace
//      (e.g. `--color-zzcolorprobe: red`). Unique probes prevent
//      cross-namespace token collisions like `sm` existing in both
//      `--text-*` and `--breakpoint-*`.
//   2. Named-path probes:
//        a. (basename × namespace): `<basename>-<namespace-token>` →
//           emit `NamedBranch::Theme` if compiles.
//        b. (basename × Number/Percentage/Ratio sample): `<basename>-7`,
//           `<basename>-25%`, `<basename>-1/2` → emit `NamedBranch::Typed`.
//   3. Arbitrary-path probes:
//        a. Nonsense `<basename>-[abcxyz]` — establishes the utility's
//           type-blind fallback property, if any.
//        b. (basename × every CssDataType, with explicit dataType marker)
//           `<basename>-[<marker>:<sample>]` — emit `ArbitraryBranch::Typed`
//           only when the resulting placement differs from the nonsense
//           fallback. Equal results are absorbed by the `ArbitraryBranch::Fallback`
//           entry.
//        c. If the utility produced a nonsense result, emit one
//           `ArbitraryBranch::Fallback` entry carrying that fallback property.
//   4. Iterate `getClassList()` for hardcoded keywords on functional
//      utilities. Classes not in `keys('static')`, not numeric, not
//      theme-keyed, and not a probe token are keyword variants baked
//      into the compileFn (e.g. `origin-top`, `accent-current`). Group
//      by (basename, placement) and emit `NamedBranch::Keyword` branches.
//   5. Static utilities (`keys('static')`) get a flat per-name table.

import type { __unstable__loadDesignSystem } from "tailwindcss";
import { makeLoadStylesheet } from "./css-helpers.js";
import { extractThemeKeys } from "./extract-theme-keys.js";
import {
	ARBITRARY_PROBES,
	NAMED_NUMBER_PROBES,
	NAMED_PREDICATE_PROBES,
	NAMESPACE_PROBE_VALUE,
	NONSENSE_PROBE,
	probeToken,
} from "./probe-samples.js";
import {
	THEME_NAMESPACES,
	type ThemeNamespaceVariant,
} from "./theme-namespaces.js";
import type {
	CssDataType,
	ModifierKind,
	NamedValueType,
} from "./value-types.js";

// Tailwind's own per-candidate sort data: the deduplicated, ascending
// property-order indices the compiled declarations touch, and the total
// declaration count. Taken verbatim from `compileAstNodes(...).propertySort`
// so the preset carries the exact numbers Tailwind sorts with (including
// `--tw-sort` hints and nested at-rule declarations).
//
// `declarations` isn't part of Tailwind's sort data. It names the compiled
// declarations apart from their values. Two candidates with the same
// `declarations` set the same properties, so one overrides the other. `order`
// can't tell that on its own, because it leaves out the properties missing
// from Tailwind's property order, and the selectors and at-rules a
// declaration is nested in.
export type PropertySort = {
	order: number[];
	count: number;
	declarations: string;
};

export type StaticUtility = {
	name: string;
	registration_idx: number;
	sort: PropertySort;
	negative_registration_idx: number | null;
};

export type NamedBranch =
	| {
			kind: "Theme";
			namespace: ThemeNamespaceVariant;
			modifier: ModifierKind;
			sort: PropertySort;
	  }
	| {
			kind: "Keyword";
			keywords: string[];
			modifier: ModifierKind;
			sort: PropertySort;
	  }
	| {
			kind: "Typed";
			value_type: NamedValueType;
			modifier: ModifierKind;
			sort: PropertySort;
	  };

export type ArbitraryBranch =
	| {
			kind: "Typed";
			value_type: CssDataType;
			modifier: ModifierKind;
			sort: PropertySort;
	  }
	| {
			kind: "Fallback";
			modifier: ModifierKind;
			sort: PropertySort;
	  };

export type FunctionalBranches = {
	namedBranches: NamedBranch[];
	arbitraryBranches: ArbitraryBranch[];
};

export type FunctionalUtility = {
	basename: string;
	registration_idx: number;
	namedBranches: NamedBranch[];
	arbitraryBranches: ArbitraryBranch[];
	// The placement of the bare basename when the utility compiles
	// without a value (`border`, `ring`, `shadow` have defaults; `w`
	// does not).
	bare: PropertySort | null;
	// The placements of the bare basename with a modifier, probed with a
	// numeric modifier and a bare-word modifier separately because the
	// compiled shape can differ: `shadow/50` sets an extra opacity
	// declaration that `shadow/x` does not, and `@container/sidebar`
	// names the container.
	bareOpacity: PropertySort | null;
	bareName: PropertySort | null;
	negative: Negative | null;
};

export type Negative =
	| { kind: "SameBranches"; registration_idx: number }
	| ({
			kind: "Distinct";
			registration_idx: number;
	  } & FunctionalBranches);

// A placement whose declarations change when the candidate takes a
// modifier: `text-[14px]/6` also sets `line-height`, and `shadow-lg/50` also
// sets `--tw-shadow-alpha`. An opacity modifier on a color only changes the
// value of a declaration, so color placements aren't listed.
export type ModifierPlacement = {
	sort: PropertySort;
	withModifier: PropertySort;
};

// The placement of a functional utility with a `var()` value, when it isn't
// the placement of the `Fallback` branch. Tailwind can't read a type from
// `var()`, so it compiles the utility's default: `font-[var(--x)]` sets the
// font weight. The fallback probe is an identifier, which `font` reads as a
// font family.
export type VariablePlacement = {
	basename: string;
	sort: PropertySort;
};

export type ExtractedUtilities = {
	static: StaticUtility[];
	functional: FunctionalUtility[];
	modifiers: ModifierPlacement[];
	variables: VariablePlacement[];
};

export type DesignSystem = Awaited<ReturnType<typeof __unstable__loadDesignSystem>>;
type CompiledNode = ReturnType<DesignSystem["compileAstNodes"]>[number]["node"];

// The `declarations` of a compiled candidate: every property it sets, each
// with the selectors and at-rules it is nested in, sorted and deduplicated.
// `--tw-sort` only hints at the sort order, and an `at-root` node holds the
// `@property` rules Tailwind hoists out of the utility.
function declarationsOf(compiled: CompiledNode): string {
	const declarations = new Set<string>();
	const walk = (nodes: CompiledNode[], path: string) => {
		for (const node of nodes) {
			if (node.kind === "declaration") {
				if (node.value !== undefined && node.property !== "--tw-sort") {
					declarations.add(`${path}|${node.property}`);
				}
			} else if (node.kind === "rule") {
				walk(node.nodes, `${path}{${node.selector}`);
			} else if (node.kind === "at-rule") {
				walk(node.nodes, `${path}{${node.name} ${node.params}`);
			}
		}
	};
	walk("nodes" in compiled ? compiled.nodes : [], "");
	return [...declarations].sort().join(";");
}

// Mirror of the comparator `compileCandidates` sorts compiled nodes
// with: walk the shared prefix of the ascending order lists, first
// differing index decides, an exhausted list counts as Infinity (so the
// longer list wins a shared prefix), then declaration count descending.
function comparePropertySort(
	a: Omit<PropertySort, "declarations">,
	b: Omit<PropertySort, "declarations">,
): number {
	let i = 0;
	while (i < a.order.length && i < b.order.length && a.order[i] === b.order[i])
		i++;
	return (
		(a.order[i] ?? Number.POSITIVE_INFINITY) -
			(b.order[i] ?? Number.POSITIVE_INFINITY) || b.count - a.count
	);
}

// Tailwind's own sort data for a class: every parse of the candidate is
// compiled, and the node that would sort first supplies the
// (order, count) pair — matching how `getClassOrder` positions a
// candidate by its first node in the sorted sheet. Returns null when
// nothing compiles.
function propertySortOf(
	ds: DesignSystem,
	className: string,
): PropertySort | null {
	const compiled = [...ds.parseCandidate(className)].flatMap((candidate) =>
		ds.compileAstNodes(candidate),
	);
	let best: (typeof compiled)[number] | null = null;
	for (const entry of compiled) {
		if (
			best === null ||
			comparePropertySort(entry.propertySort, best.propertySort) < 0
		) {
			best = entry;
		}
	}
	if (best === null) return null;
	return { ...best.propertySort, declarations: declarationsOf(best.node) };
}

function sortKeyOf(sort: PropertySort): string {
	return `${sort.order.join(".")}|${sort.count}|${sort.declarations}`;
}

// The `/modifier` a branch accepts, probed from a representative candidate
// that matches the branch (`bg-<colortoken>`, `text-<texttoken>`, `w-7`).
// A numeric modifier compiling at all means the branch takes one; a
// font-size utility additionally accepts a leading keyword (`/loose`),
// which distinguishes line-height from opacity.
function modifierKindOf(ds: DesignSystem, base: string): ModifierKind {
	if (!propertySortOf(ds, `${base}/50`)) return "None";
	return propertySortOf(ds, `${base}/loose`) ? "LineHeight" : "Opacity";
}

// Records the placement of `base` with a modifier in `modifiers`, when the
// modifier changes the declarations of `sort`, the placement without one.
function addModifierPlacement(
	ds: DesignSystem,
	modifiers: ModifierPlacement[],
	base: string,
	sort: PropertySort,
): void {
	const withModifier = propertySortOf(ds, `${base}/50`);
	if (withModifier && withModifier.declarations !== sort.declarations) {
		modifiers.push({ sort, withModifier });
	}
}

// Loads the default design system of the Tailwind package `pkg`, with a probe
// token added to every theme namespace, such as `--color-zzprobecolor`, and
// `extraCss` after the theme.
export async function loadProbeDesignSystem(
	pkg = "tailwindcss",
	extraCss = "",
): Promise<DesignSystem> {
	const tailwind: { __unstable__loadDesignSystem: typeof __unstable__loadDesignSystem } =
		await import(pkg);
	const themeLines: string[] = [];
	for (const { variant, cssPrefix } of THEME_NAMESPACES) {
		const token = probeToken(variant);
		const value = NAMESPACE_PROBE_VALUE[variant];
		themeLines.push(`  ${cssPrefix}${token}: ${value};`);
	}
	const css = `@import "tailwindcss";\n@theme {\n${themeLines.join("\n")}\n}\n${extraCss}`;
	return tailwind.__unstable__loadDesignSystem(css, {
		base: process.cwd(),
		loadStylesheet: makeLoadStylesheet(pkg),
	});
}

export async function extractUtilities(): Promise<ExtractedUtilities> {
	const ds = await loadProbeDesignSystem();

	const staticKeys = ds.utilities.keys("static");
	const functionalKeys = ds.utilities.keys("functional");
	const staticKeySet = new Set(staticKeys);

	const themeKeys = await extractThemeKeys();
	const allThemeKeys = new Set<string>();
	for (const ks of themeKeys.values())
		for (const k of ks.keys()) allThemeKeys.add(k);
	const probeTokens = new Set(
		THEME_NAMESPACES.map(({ variant }) => probeToken(variant)),
	);

	const staticUtilities = extractStatic(ds, staticKeys);
	const modifiers: ModifierPlacement[] = [];
	const variables: VariablePlacement[] = [];
	const branchesByBasename = extractFunctionalBranches(
		ds,
		functionalKeys,
		modifiers,
		variables,
	);
	addKeywordBranches(ds, {
		branchesByBasename,
		modifiers,
		staticKeySet,
		allThemeKeys,
		probeTokens,
	});

	type RawNegative = { registration_idx: number } & FunctionalBranches;
	const positives = new Map<string, FunctionalUtility>();
	const negatives = new Map<string, RawNegative>();
	for (let i = 0; i < functionalKeys.length; i++) {
		const key = functionalKeys[i];
		const branches = dedupeFunctionalBranches(
			branchesByBasename.get(key) ?? emptyFunctionalBranches(),
		);
		if (key.startsWith("-")) {
			negatives.set(key.slice(1), { registration_idx: i, ...branches });
		} else {
			positives.set(key, {
				basename: key,
				registration_idx: i,
				...branches,
				bare: propertySortOf(ds, key),
				bareOpacity: propertySortOf(ds, `${key}/50`),
				bareName: propertySortOf(ds, `${key}/x`),
				negative: null,
			});
		}
	}
	for (const [basename, neg] of negatives) {
		const positive = positives.get(basename);
		if (!positive) {
			throw new Error(
				`Negative basename '-${basename}' has no positive counterpart`,
			);
		}
		positive.negative = sameBranches(positive, neg)
			? { kind: "SameBranches", registration_idx: neg.registration_idx }
			: {
					kind: "Distinct",
					registration_idx: neg.registration_idx,
					namedBranches: neg.namedBranches,
					arbitraryBranches: neg.arbitraryBranches,
				};
	}
	// Preserve the original Tailwind registration order of positive entries.
	const functionalUtilities = [...positives.values()].sort(
		(a, b) => a.registration_idx - b.registration_idx,
	);

	return {
		static: staticUtilities,
		functional: functionalUtilities,
		modifiers,
		variables,
	};
}

function extractStatic(
	ds: DesignSystem,
	staticKeys: string[],
): StaticUtility[] {
	type Raw = {
		name: string;
		registration_idx: number;
		sort: PropertySort;
	};
	const positives = new Map<string, Raw>();
	const negativeRegByName = new Map<string, number>();
	for (let i = 0; i < staticKeys.length; i++) {
		const name = staticKeys[i];
		const sort = propertySortOf(ds, name);
		if (!sort) continue;
		if (name.startsWith("-")) {
			negativeRegByName.set(name.slice(1), i);
		} else {
			positives.set(name, { name, registration_idx: i, sort });
		}
	}
	const out: StaticUtility[] = [];
	for (const p of positives.values()) {
		out.push({
			name: p.name,
			registration_idx: p.registration_idx,
			sort: p.sort,
			negative_registration_idx: negativeRegByName.get(p.name) ?? null,
		});
	}
	// Preserve original Tailwind registration order.
	out.sort((a, b) => a.registration_idx - b.registration_idx);
	for (const [name] of negativeRegByName) {
		if (!positives.has(name)) {
			throw new Error(
				`Negative static utility '-${name}' has no positive counterpart`,
			);
		}
	}
	return out;
}

function emptyFunctionalBranches(): FunctionalBranches {
	return {
		namedBranches: [],
		arbitraryBranches: [],
	};
}

function extractFunctionalBranches(
	ds: DesignSystem,
	functionalKeys: string[],
	modifiers: ModifierPlacement[],
	variables: VariablePlacement[],
): Map<string, FunctionalBranches> {
	const branchesByBasename = new Map<string, FunctionalBranches>();
	for (const basename of functionalKeys) {
		const branches = emptyFunctionalBranches();

		for (const { variant } of THEME_NAMESPACES) {
			const probe = `${basename}-${probeToken(variant)}`;
			const sort = propertySortOf(ds, probe);
			if (!sort) continue;
			addModifierPlacement(ds, modifiers, probe, sort);
			branches.namedBranches.push({
				kind: "Theme",
				namespace: variant,
				modifier: modifierKindOf(ds, probe),
				sort,
			});
		}

		// A bare number/Percentage/Ratio value is never a color or a
		// font-size, so a typed branch never carries an opacity or
		// line-height modifier. (Probing would also misread `w-7/50` as
		// the fraction `7/50` on a ratio-capable utility.)
		const numberSort = propertySortOf(
			ds,
			`${basename}-${NAMED_NUMBER_PROBES.integer}`,
		);
		if (numberSort) {
			const accepts = (value: string) =>
				propertySortOf(ds, `${basename}-${value}`) !== null;
			branches.namedBranches.push({
				kind: "Typed",
				value_type: accepts(NAMED_NUMBER_PROBES.number)
					? "Number"
					: accepts(NAMED_NUMBER_PROBES.multiplier)
						? "Multiplier"
						: "Integer",
				modifier: "None",
				sort: numberSort,
			});
		}
		for (const p of NAMED_PREDICATE_PROBES) {
			const sort = p.values
				.map((value) => propertySortOf(ds, `${basename}-${value}`))
				.find((found) => found !== null);
			if (!sort) continue;
			branches.namedBranches.push({
				kind: "Typed",
				value_type: p.type,
				modifier: "None",
				sort,
			});
		}

		const nonsenseProbe = `${basename}-[${NONSENSE_PROBE}]`;
		const nonsense = propertySortOf(ds, nonsenseProbe);
		if (nonsense) {
			addModifierPlacement(ds, modifiers, nonsenseProbe, nonsense);
			branches.arbitraryBranches.push({
				kind: "Fallback",
				modifier: modifierKindOf(ds, nonsenseProbe),
				sort: nonsense,
			});
			const variable = propertySortOf(
				ds,
				`${basename}-[var(--${NONSENSE_PROBE})]`,
			);
			if (variable && variable.declarations !== nonsense.declarations) {
				variables.push({ basename, sort: variable });
			}
		}
		for (const p of ARBITRARY_PROBES) {
			const probe = `${basename}-[${p.marker}:${p.value}]`;
			const sort = propertySortOf(ds, probe);
			if (!sort) continue;
			if (nonsense && sortKeyOf(sort) === sortKeyOf(nonsense)) {
				continue;
			}
			addModifierPlacement(ds, modifiers, probe, sort);
			branches.arbitraryBranches.push({
				kind: "Typed",
				value_type: p.type,
				modifier: modifierKindOf(ds, probe),
				sort,
			});
		}

		branchesByBasename.set(basename, branches);
	}
	return branchesByBasename;
}

function addKeywordBranches(
	ds: DesignSystem,
	ctx: {
		branchesByBasename: Map<string, FunctionalBranches>;
		modifiers: ModifierPlacement[];
		staticKeySet: Set<string>;
		allThemeKeys: Set<string>;
		probeTokens: Set<string>;
	},
): void {
	type KeywordGroup = {
		basename: string;
		sort: PropertySort;
		keywords: Set<string>;
	};
	const groups = new Map<string, KeywordGroup>();
	const classList = ds.getClassList().map(([n]) => n);
	for (const cls of classList) {
		if (ctx.staticKeySet.has(cls)) continue;
		const cands = ds.parseCandidate(cls);
		const cand = cands.find((c) => c.kind === "functional");
		if (cand?.kind !== "functional") continue;
		if (cand.value?.kind !== "named") continue;
		const value = cand.value.value;
		if (/[\d.]/.test(value)) continue;
		if (ctx.allThemeKeys.has(value)) continue;
		if (ctx.probeTokens.has(value)) continue;
		const sort = propertySortOf(ds, cls);
		if (!sort) continue;
		const key = `${cand.root}|${sortKeyOf(sort)}`;
		let group = groups.get(key);
		if (!group) {
			group = { basename: cand.root, sort, keywords: new Set() };
			groups.set(key, group);
		}
		group.keywords.add(value);
	}
	for (const group of groups.values()) {
		const branches =
			ctx.branchesByBasename.get(group.basename) ?? emptyFunctionalBranches();
		const keywords = [...group.keywords].sort();
		addModifierPlacement(
			ds,
			ctx.modifiers,
			`${group.basename}-${keywords[0]}`,
			group.sort,
		);
		branches.namedBranches.push({
			kind: "Keyword",
			keywords,
			// Color keywords (`bg-current`, `border-transparent`) take an
			// opacity modifier; probe a representative keyword to find out.
			modifier: modifierKindOf(ds, `${group.basename}-${keywords[0]}`),
			sort: group.sort,
		});
		ctx.branchesByBasename.set(group.basename, branches);
	}
}

// Branch resolve precedence — most specific match first. Stable sort
// keeps relative order within the same kind (e.g. multiple arbitrary `Typed`
// entries stay in CssDataType-catalog order from the probe matrix).
const NAMED_BRANCH_KIND_ORDER: Record<NamedBranch["kind"], number> = {
	Keyword: 0,
	Theme: 1,
	Typed: 2,
};

const ARBITRARY_BRANCH_KIND_ORDER: Record<ArbitraryBranch["kind"], number> = {
	Typed: 0,
	Fallback: 1,
};

function sameBranches(a: FunctionalBranches, b: FunctionalBranches): boolean {
	return (
		sameBranchList(a.namedBranches, b.namedBranches, namedBranchKey) &&
		sameBranchList(a.arbitraryBranches, b.arbitraryBranches, arbitraryBranchKey)
	);
}

function sameBranchList<T>(
	a: T[],
	b: T[],
	key: (branch: T) => string,
): boolean {
	if (a.length !== b.length) return false;
	for (let i = 0; i < a.length; i++) {
		if (key(a[i]) !== key(b[i])) return false;
	}
	return true;
}

function namedBranchKey(b: NamedBranch): string {
	switch (b.kind) {
		case "Theme":
			return `N|${b.namespace}|${b.modifier}|${sortKeyOf(b.sort)}`;
		case "Keyword":
			return `K|${b.keywords.join(",")}|${b.modifier}|${sortKeyOf(b.sort)}`;
		case "Typed":
			return `NT|${b.value_type}|${b.modifier}|${sortKeyOf(b.sort)}`;
	}
}

function arbitraryBranchKey(b: ArbitraryBranch): string {
	switch (b.kind) {
		case "Typed":
			return `AT|${b.value_type}|${b.modifier}|${sortKeyOf(b.sort)}`;
		case "Fallback":
			return `A|${b.modifier}|${sortKeyOf(b.sort)}`;
	}
}

function dedupeFunctionalBranches(
	branches: FunctionalBranches,
): FunctionalBranches {
	return {
		namedBranches: dedupeBranchList(
			branches.namedBranches,
			namedBranchKey,
			NAMED_BRANCH_KIND_ORDER,
		),
		arbitraryBranches: dedupeBranchList(
			branches.arbitraryBranches,
			arbitraryBranchKey,
			ARBITRARY_BRANCH_KIND_ORDER,
		),
	};
}

function dedupeBranchList<K extends string, T extends { kind: K }>(
	branches: T[],
	key: (branch: T) => string,
	kindOrder: Record<K, number>,
): T[] {
	const seen = new Set<string>();
	const out: T[] = [];
	for (const b of branches) {
		const branchKey = key(b);
		if (seen.has(branchKey)) continue;
		seen.add(branchKey);
		out.push(b);
	}
	out.sort((a, b) => kindOrder[a.kind] - kindOrder[b.kind]);
	return out;
}
