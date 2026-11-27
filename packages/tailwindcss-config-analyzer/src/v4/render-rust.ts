// Render the auto-generated Rust file `tailwind_preset_v4.rs`.
//
// Codegen scope is intentionally narrow — only the long phf maps,
// sets, and arrays are emitted. Structural types (`NamedValueType`,
// `CssDataType`, `ThemeNamespace`, `NamedBranch`, `ArbitraryBranch`,
// `Negative`, `UtilityEntry`, `FunctionalEntry`, `VariantKind`,
// `VariantCompare`, `VariantEntry`) live in the hand-written sibling
// `tailwind_preset_v4_types.rs` and are imported here.

import type {
	ArbitraryBranch,
	ExtractedUtilities,
	FunctionalUtility,
	NamedBranch,
	PropertySort,
} from "./extract-utilities.js";
import type { ExtractedValueForms } from "./extract-value-forms.js";
import type {
	ExtractedVariant,
	ExtractedVariants,
	ThemeValue,
} from "./extract-variants.js";
import { parseThemeColor } from "./parse-theme-color.js";
import {
	THEME_NAMESPACES,
	type ThemeNamespacePrefix,
} from "./theme-namespaces.js";

const HEADER = `//! AUTO-GENERATED. DO NOT EDIT MANUALLY.
//! Run \`pnpm execute:v4\` from \`packages/tailwindcss-config-analyzer\`.
//!
//! Structural types live in the sibling \`tailwind_preset_v4_types\`.
//!
//! Source references (Tailwind v4):
//! - property-order:  https://github.com/tailwindlabs/tailwindcss/blob/main/packages/tailwindcss/src/property-order.ts
//! - utilities:       https://github.com/tailwindlabs/tailwindcss/blob/main/packages/tailwindcss/src/utilities.ts
//! - variants:        https://github.com/tailwindlabs/tailwindcss/blob/main/packages/tailwindcss/src/variants.ts
//! - default theme:   https://github.com/tailwindlabs/tailwindcss/blob/main/packages/tailwindcss/theme.css
//! - infer-data-type: https://github.com/tailwindlabs/tailwindcss/blob/main/packages/tailwindcss/src/utils/infer-data-type.ts

use color::{ColorSpaceTag, DynamicColor, Flags, Missing};
use phf::{phf_map, phf_set};

use super::tailwind_preset_v4_types::{
    ArbitraryBranch, CssDataType, FunctionalEntry, ModifierKind, NamedBranch, NamedValueType,
    Negative::*, TailwindVersion, ThemeNamespace, ThemeValueForm, UtilityEntry, VariantCompare,
    VariantEntry, VariantKind,
};
`;

function rustString(s: string): string {
	return `"${s.replace(/\\/g, "\\\\").replace(/"/g, '\\"')}"`;
}

function camelToSnake(s: string): string {
	return s.replace(/([a-z0-9])([A-Z])/g, "$1_$2").toLowerCase();
}

function camelToScreamingSnake(s: string): string {
	return camelToSnake(s).toUpperCase();
}

function renderPropertyIndex(props: string[]): string {
	const items = props
		.map((p, i) => `    ${rustString(p)} => ${i}u16,`)
		.join("\n");
	return `pub static PROPERTY_INDEX: phf::Map<&'static str, u16> = phf_map! {
${items}
};
`;
}

// Build the signature pool from every placement's property-order list
// (statics, branches, and negative branches). Pool entries are ascending
// index lists, addressed by the stable index stored in each placement.
//
// Placements share an entry only when their `declarations` match too, so
// the index tells whether two candidates override each other. Several
// entries can therefore hold the same list.
function collectSignaturePool(utils: ExtractedUtilities): {
	pool: number[][];
	declarations: string[];
	exact: boolean[];
	idxOf: (sort: PropertySort) => number;
} {
	const pool: number[][] = [];
	const declarations: string[] = [];
	// Whether every placement of an entry has one declaration per property
	// in its `declarations`. `declarations` leaves out `--tw-sort` and
	// repeated properties, which the count includes.
	const exact: boolean[] = [];
	const byKey = new Map<string, number>();
	const intern = (sort: PropertySort): number => {
		const key = `${sort.order.join(".")}|${sort.declarations}`;
		let idx = byKey.get(key);
		if (idx === undefined) {
			idx = pool.length;
			byKey.set(key, idx);
			pool.push(sort.order);
			declarations.push(sort.declarations);
			exact.push(true);
		}
		const properties =
			sort.declarations === "" ? 0 : sort.declarations.split(";").length;
		exact[idx] &&= sort.count === properties;
		return idx;
	};
	const internBranches = (
		named: NamedBranch[],
		arbitrary: ArbitraryBranch[],
	) => {
		for (const b of named) intern(b.sort);
		for (const b of arbitrary) intern(b.sort);
	};
	for (const u of utils.static) intern(u.sort);
	for (const u of utils.functional) {
		internBranches(u.namedBranches, u.arbitraryBranches);
		if (u.bare) intern(u.bare);
		if (u.bareOpacity) intern(u.bareOpacity);
		if (u.bareName) intern(u.bareName);
		if (u.negative?.kind === "Distinct") {
			internBranches(u.negative.namedBranches, u.negative.arbitraryBranches);
		}
	}
	for (const m of utils.modifiers) intern(m.withModifier);
	for (const v of utils.variables) intern(v.sort);
	return { pool, declarations, exact, idxOf: intern };
}

// An arbitrary property such as `[display:grid]` compiles to its one
// declaration, and an `@utility` rule that holds only declarations compiles
// to those, all outside any selector or at-rule. Each sets the same
// properties as the placement whose `declarations` hold exactly those
// top-level properties, one declaration each. A placement with more
// declarations, such as the hidden `--tw-sort` of `size-4`, doesn't match.
function renderPropertySetSignatures(
	declarations: string[],
	exact: boolean[],
): string {
	const bySet = new Map<string, number>();
	declarations.forEach((declaration, idx) => {
		if (declaration === "" || !exact[idx]) return;
		const parts = declaration.split(";");
		if (!parts.every((part) => part.startsWith("|"))) return;
		const key = parts.map((part) => part.slice(1)).join(";");
		const known = bySet.get(key);
		if (known !== undefined) {
			throw new Error(
				`signatures ${known} and ${idx} both set only \`${key}\``,
			);
		}
		bySet.set(key, idx);
	});
	const lines = [...bySet]
		.sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0))
		.map(([key, idx]) => `    ${rustString(key)} => ${idx}u16,`);
	return `/// The \`SIGNATURE_POOL\` index of the placement that sets exactly the given
/// properties, outside any selector or at-rule, keyed by the property names
/// in ascending order joined with \`;\`. \`[display:grid]\` sets the same
/// properties as \`flex\`, and \`@utility tab-4 { tab-size: 4; }\` the same as
/// \`tab-2\`.
pub(super) static PROPERTY_SET_SIGNATURES: phf::Map<&'static str, u16> = phf_map! {
${lines.join("\n")}
};
`;
}

function renderVariableSignatures(
	utils: ExtractedUtilities,
	sigIdx: (sort: PropertySort) => number,
): string {
	const lines = utils.variables.map(
		(v) =>
			`    ${rustString(v.basename)} => ${checked(v.sort, sigIdx(v.sort)).sig}u16,`,
	);
	return `/// The \`SIGNATURE_POOL\` index of each functional utility that doesn't
/// take its \`Fallback\` branch for a \`var()\` value. \`font-[var(--x)]\` sets
/// the font weight, while the fallback of \`font\` sets the font family. A
/// negative utility keeps its sign.
pub(super) static VARIABLE_SIGNATURES: phf::Map<&'static str, u16> = phf_map! {
${lines.join("\n")}
};
`;
}

function renderModifierSignatures(
	utils: ExtractedUtilities,
	sigIdx: (sort: PropertySort) => number,
): string {
	const withModifier = new Map<number, number>();
	for (const m of utils.modifiers) {
		const from = sigIdx(m.sort);
		const to = checked(m.withModifier, sigIdx(m.withModifier)).sig;
		const known = withModifier.get(from);
		if (known !== undefined && known !== to) {
			throw new Error(
				`signature ${from} maps to both ${known} and ${to} with a modifier`,
			);
		}
		withModifier.set(from, to);
	}
	const lines = [...withModifier]
		.sort(([a], [b]) => a - b)
		.map(([from, to]) => `    ${from}u16 => ${to}u16,`);
	return `/// The \`SIGNATURE_POOL\` index of each placement whose declarations change
/// when the candidate takes a modifier, mapped to the index with a modifier.
/// \`text-[14px]/6\` also sets \`line-height\`, and \`shadow-lg/50\` also sets
/// \`--tw-shadow-alpha\`.
pub(super) static MODIFIER_SIGNATURES: phf::Map<u16, u16> = phf_map! {
${lines.join("\n")}
};
`;
}

function checked(
	sort: PropertySort,
	idx: number,
): { sig: number; count: number } {
	if (idx > 0xffff) throw new Error(`signature pool index ${idx} exceeds u16`);
	if (sort.count > 0xff)
		throw new Error(`declaration count ${sort.count} exceeds u8`);
	return { sig: idx, count: sort.count };
}

function renderSignaturePool(pool: number[][]): string {
	const items = pool.map((order) => {
		for (const i of order) {
			if (i > 0xffff) throw new Error(`property-order index ${i} exceeds u16`);
		}
		return `    &[${order.join(", ")}],`;
	});
	return `/// The property-order indices of each placement, addressed by the index a
/// placement stores.
///
/// Two placements share an entry only when their utilities set the same
/// properties under the same selectors and at-rules, so several entries can
/// hold the same list.
pub(super) static SIGNATURE_POOL: &[&[u16]] = &[
${items.join("\n")}
];
`;
}

function renderStaticUtilities(
	utils: ExtractedUtilities,
	sigIdx: (sort: PropertySort) => number,
): string {
	const lines = utils.static.map((u) => {
		const { sig, count } = checked(u.sort, sigIdx(u.sort));
		const hasNegative = u.negative_registration_idx !== null;
		return `    ${rustString(u.name)} => UtilityEntry { sig: ${sig}, count: ${count}, has_negative: ${hasNegative} },`;
	});
	return `pub static STATIC_UTILITIES: phf::Map<&'static str, UtilityEntry> = phf_map! {
${lines.join("\n")}
};
`;
}

// Build the deduplicated keyword pool from every NamedBranch::Keyword branch
// across all utilities. Pool entries are unique sets, addressed by
// stable index used in the generated NamedBranch::Keyword variant.
function collectKeywordPool(utils: ExtractedUtilities): {
	pool: string[][];
	idxOf: Map<string, number>;
} {
	const pool: string[][] = [];
	const idxOf = new Map<string, number>();
	for (const u of utils.functional) {
		for (const b of u.namedBranches) {
			if (b.kind !== "Keyword") continue;
			const key = b.keywords.join("\0");
			if (idxOf.has(key)) continue;
			idxOf.set(key, pool.length);
			pool.push(b.keywords);
		}
	}
	return { pool, idxOf };
}

function renderKeywordPool(pool: string[][]): string {
	if (pool.length === 0) {
		return "pub(super) static KEYWORD_POOL: &[&[&str]] = &[];\n";
	}
	const items = pool.map((kws) => {
		const inner = kws.map(rustString).join(", ");
		return `    &[${inner}],`;
	});
	return `pub(super) static KEYWORD_POOL: &[&[&str]] = &[
${items.join("\n")}
];
`;
}

function renderNamedBranchList(
	indent: string,
	branches: NamedBranch[],
	sigIdx: (sort: PropertySort) => number,
	keywordIdx: Map<string, number>,
): string {
	return branches
		.map((b) => `${indent}${formatNamedBranch(b, sigIdx, keywordIdx)},`)
		.join("\n");
}

function renderArbitraryBranchList(
	indent: string,
	branches: ArbitraryBranch[],
	sigIdx: (sort: PropertySort) => number,
): string {
	return branches
		.map((b) => `${indent}${formatArbitraryBranch(b, sigIdx)},`)
		.join("\n");
}

function renderNegative(
	u: FunctionalUtility,
	sigIdx: (sort: PropertySort) => number,
	keywordIdx: Map<string, number>,
): string {
	if (u.negative === null) {
		return "        negative: None,";
	}
	switch (u.negative.kind) {
		case "SameBranches":
			return "        negative: Some(SameBranches),";
		case "Distinct": {
			const namedItems = renderNamedBranchList(
				"                ",
				u.negative.namedBranches,
				sigIdx,
				keywordIdx,
			);
			const arbitraryItems = renderArbitraryBranchList(
				"                ",
				u.negative.arbitraryBranches,
				sigIdx,
			);
			return `        negative: Some(Distinct {
${renderBranchSlice("            ", "named_branches", namedItems)}
${renderBranchSlice("            ", "arbitrary_branches", arbitraryItems)}
        }),`;
		}
	}
}

function renderFunctionalUtilities(
	utils: ExtractedUtilities,
	sigIdx: (sort: PropertySort) => number,
	keywordIdx: Map<string, number>,
): string {
	const populated = utils.functional.filter(
		(u) =>
			u.namedBranches.length > 0 ||
			u.arbitraryBranches.length > 0 ||
			u.bare !== null ||
			u.bareOpacity !== null ||
			u.bareName !== null ||
			u.negative !== null,
	);
	const entries = populated.map((u) => {
		const namedItems = renderNamedBranchList(
			"            ",
			u.namedBranches,
			sigIdx,
			keywordIdx,
		);
		const arbitraryItems = renderArbitraryBranchList(
			"            ",
			u.arbitraryBranches,
			sigIdx,
		);
		const renderPlacement = (sort: PropertySort | null) => {
			if (!sort) return "None";
			const { sig, count } = checked(sort, sigIdx(sort));
			return `Some((${sig}, ${count}))`;
		};
		const negative = renderNegative(u, sigIdx, keywordIdx);
		return `    ${rustString(u.basename)} => FunctionalEntry {
${renderBranchSlice("        ", "named_branches", namedItems)}
${renderBranchSlice("        ", "arbitrary_branches", arbitraryItems)}
        bare: ${renderPlacement(u.bare)},
        bare_opacity: ${renderPlacement(u.bareOpacity)},
        bare_name: ${renderPlacement(u.bareName)},
${negative}
    },`;
	});
	return `pub static FUNCTIONAL_UTILITIES: phf::Map<&'static str, FunctionalEntry> = phf_map! {
${entries.join("\n")}
};
`;
}

function renderBranchSlice(
	indent: string,
	field: string,
	items: string,
): string {
	if (items.length === 0) {
		return `${indent}${field}: &[],`;
	}
	return `${indent}${field}: &[
${items}
${indent}],`;
}

function formatNamedBranch(
	b: NamedBranch,
	sigIdx: (sort: PropertySort) => number,
	keywordIdx: Map<string, number>,
): string {
	const { sig, count } = checked(b.sort, sigIdx(b.sort));
	const m = `ModifierKind::${b.modifier}`;
	switch (b.kind) {
		case "Theme":
			return `NamedBranch::Theme(ThemeNamespace::${b.namespace}, ${m}, ${sig}, ${count})`;
		case "Keyword": {
			const key = b.keywords.join("\0");
			const pool = keywordIdx.get(key);
			if (pool === undefined) {
				throw new Error(
					`keyword pool missing entry for: ${b.keywords.join(",")}`,
				);
			}
			return `NamedBranch::Keyword(${pool}, ${m}, ${sig}, ${count})`;
		}
		case "Typed":
			return `NamedBranch::Typed(NamedValueType::${b.value_type}, ${m}, ${sig}, ${count})`;
	}
}

function formatArbitraryBranch(
	b: ArbitraryBranch,
	sigIdx: (sort: PropertySort) => number,
): string {
	const { sig, count } = checked(b.sort, sigIdx(b.sort));
	const m = `ModifierKind::${b.modifier}`;
	switch (b.kind) {
		case "Typed":
			return `ArbitraryBranch::Typed(CssDataType::${b.value_type}, ${m}, ${sig}, ${count})`;
		case "Fallback":
			return `ArbitraryBranch::Fallback(${m}, ${sig}, ${count})`;
	}
}

function renderThemeKeys(
	keys: Map<ThemeNamespacePrefix, Map<string, string>>,
): string {
	const blocks: string[] = [];
	for (const ns of THEME_NAMESPACES) {
		const entries = keys.get(ns.cssPrefix);
		const items = entries
			? [...entries.keys()]
					.sort()
					.map((k) => `    ${rustString(k)},`)
					.join("\n")
			: "";
		blocks.push(
			`pub(super) static THEME_KEYS_${camelToScreamingSnake(ns.variant)}: phf::Set<&'static str> = phf_set! {\n${items}${items ? "\n" : ""}};\n`,
		);
	}
	return blocks.join("");
}

function renderVariants(variants: ExtractedVariant[]): string {
	const lines = variants.map(
		(v) =>
			`    ${rustString(v.name)} => VariantEntry { kind: VariantKind::${v.kind}, order: ${v.order}, compare: VariantCompare::${v.compare}, compounds: ${v.compounds}, compounds_with: ${v.compounds_with} },`,
	);
	return `pub(super) static VARIANTS: phf::Map<&'static str, VariantEntry> = phf_map! {
${lines.join("\n")}
};
`;
}

function renderThemeValueMap(mapName: string, values: ThemeValue[]): string {
	const lines = values.map(
		({ name, value }) => `    ${rustString(name)} => ${rustString(value)},`,
	);
	return `pub(super) static ${mapName}: phf::Map<&'static str, &'static str> = phf_map! {
${lines.join("\n")}
};
`;
}

// Rust `f32` literal for `n`, rounded to `f32` as `as f32` does. Emits the
// shortest decimal that rounds back to the same `f32`; nine significant
// digits always suffice.
function rustF32(n: number): string {
	const f = Math.fround(n);
	let s = String(Number(f.toPrecision(9)));
	for (let p = 1; p < 9; p++) {
		const candidate = Number(f.toPrecision(p));
		if (Math.fround(candidate) === f) {
			s = String(candidate);
			break;
		}
	}
	return /[.e]/.test(s) ? s : `${s}.0`;
}

function renderThemeColors(
	keys: Map<ThemeNamespacePrefix, Map<string, string>>,
): string {
	const entries = [...(keys.get("--color-") ?? [])].sort(([a], [b]) =>
		a < b ? -1 : a > b ? 1 : 0,
	);
	const lines = entries.map(([name, value]) => {
		const { space, components } = parseThemeColor(value);
		const missing = components.flatMap((c, i) => (c === null ? [i] : []));
		if (missing.length > 1) {
			// `Missing` has no const constructor for several components.
			throw new Error(`more than one \`none\` component in: ${value}`);
		}
		const flags =
			missing.length === 0
				? "Flags::from_missing(Missing::EMPTY)"
				: `Flags::from_missing(Missing::single(${missing[0]}))`;
		const values = components.map((c) => rustF32(c ?? 0)).join(", ");
		return `    ${rustString(name)} => DynamicColor { cs: ColorSpaceTag::${space}, flags: ${flags}, components: [${values}] },`;
	});
	return `/// Default theme colors, keyed by the name after \`--color-\` (e.g. \`red-500\`).
///
/// Each value has the color space, components, and missing components that
/// [\`color::parse_color\`] returns for the declaration in theme.css. Unlike
/// parsed colors, \`flags.named()\` is false, so compare \`cs\`, \`components\`,
/// and \`flags.missing()\` instead of the whole value.
pub static THEME_COLOR_VALUES: phf::Map<&'static str, DynamicColor> = phf_map! {
${lines.join("\n")}
};
`;
}

function renderValueForms(
	forms: ExtractedValueForms,
	sigIdx: (sort: PropertySort) => number,
): string {
	const byName = <T>(entries: Iterable<[string, T]>) =>
		[...entries].sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0));
	const version = (since: string | null) =>
		since === null ? "None" : `Some(TailwindVersion::${since})`;

	const themeLines = byName(forms.themeValues).map(([root, list]) => {
		const items = list
			.map(
				(f) =>
					`ThemeValueForm { namespace: ThemeNamespace::${f.namespace}, variable: ${version(f.variable)}, value: ${version(f.value)} }`,
			)
			.join(", ");
		return `    ${rustString(root)} => &[${items}],`;
	});
	const spacingLines = byName(forms.spacing).map(
		([root, { since }]) =>
			`    ${rustString(root)} => TailwindVersion::${since},`,
	);
	const bareLines = byName(forms.bareValues).map(
		([root, types]) =>
			`    ${rustString(root)} => &[${types.map((t) => `(NamedValueType::${t.type}, TailwindVersion::${t.since})`).join(", ")}],`,
	);
	const unitLines = byName(forms.bareUnits).map(
		([root, { unit, since }]) =>
			`    ${rustString(root)} => (${rustString(unit)}, TailwindVersion::${since}),`,
	);
	const propertyLines = byName(forms.propertyUtilities)
		.filter(([property]) => !property.startsWith("--"))
		.map(([property, list]) => {
			// A utility can reach the same placement with several branches;
			// the oldest release any of them has decides.
			const items = new Map<string, string>();
			for (const { basename, sort, since } of list) {
				const key = `(${rustString(basename)}, ${checked(sort, sigIdx(sort)).sig}`;
				const known = items.get(key);
				if (known === undefined || since < known) items.set(key, since);
			}
			const rendered = [...items].map(
				([key, since]) => `${key}, TailwindVersion::${since})`,
			);
			return `    ${rustString(property)} => &[${rendered.join(", ")}],`;
		});
	const staticLines = byName(forms.staticDeclarations).map(
		([declaration, { name, since }]) =>
			`    ${rustString(declaration)} => (${rustString(name)}, TailwindVersion::${since}),`,
	);
	const staticValueLines = byName(forms.staticValues).map(
		([value, { name, since }]) =>
			`    ${rustString(value)} => (${rustString(name)}, TailwindVersion::${since}),`,
	);
	const valueBlocks = THEME_NAMESPACES.map((ns) => {
		const items = byName(forms.themeKeys.get(ns.cssPrefix) ?? [])
			.map(
				([key, { value, since }]) =>
					`    ${rustString(key)} => (${rustString(value)}, TailwindVersion::${since}),`,
			)
			.join("\n");
		return `pub(super) static THEME_VALUES_${camelToScreamingSnake(ns.variant)}: phf::Map<&'static str, (&'static str, TailwindVersion)> = phf_map! {\n${items}${items ? "\n" : ""}};\n`;
	});

	return `// Each form below holds the oldest release from which every later release
// of Tailwind CSS has it.

/// The theme namespaces whose keys each functional utility takes, with the
/// arbitrary values that generate the same CSS as a key. See [ThemeValueForm].
pub(super) static THEME_VALUE_UTILITIES: phf::Map<&'static str, &'static [ThemeValueForm]> = phf_map! {
${themeLines.join("\n")}
};

/// The functional utilities that take the spacing scale: \`w-4\` generates the
/// CSS of \`w-[calc(var(--spacing)*4)]\`, and the CSS of \`w-[1rem]\` with
/// \`calc(var(--spacing) * 4)\` in place of \`1rem\`.
pub(super) static SPACING_UTILITIES: phf::Map<&'static str, TailwindVersion> = phf_map! {
${spacingLines.join("\n")}
};

/// The bare value types of each functional utility that generate the CSS of
/// the same value in square brackets, as \`z-10\` does for \`z-[10]\`.
pub(super) static BARE_VALUE_UTILITIES: phf::Map<&'static str, &'static [(NamedValueType, TailwindVersion)]> = phf_map! {
${bareLines.join("\n")}
};

/// The unit each functional utility adds to a bare number: \`border-2\`
/// generates the CSS of \`border-[2px]\`, and \`opacity-50\` that of
/// \`opacity-[50%]\`.
pub(super) static BARE_UNIT_UTILITIES: phf::Map<&'static str, (&'static str, TailwindVersion)> = phf_map! {
${unitLines.join("\n")}
};

/// The functional utilities whose arbitrary value \`[V]\` generates the single
/// declaration \`P: V\` and nothing else, keyed by \`P\`, with the
/// \`SIGNATURE_POOL\` index of the branch that does. \`w-[10px]\` generates
/// the CSS of \`[width:10px]\`.
pub(super) static PROPERTY_UTILITIES: phf::Map<&'static str, &'static [(&'static str, u16, TailwindVersion)]> = phf_map! {
${propertyLines.join("\n")}
};

/// The static utilities that generate the single declaration \`P: V\` and
/// nothing else, keyed by \`P:V\`. \`flex\` generates the CSS of
/// \`[display:flex]\`. A declaration that several utilities generate is left
/// out.
pub(super) static STATIC_DECLARATIONS: phf::Map<&'static str, (&'static str, TailwindVersion)> = phf_map! {
${staticLines.join("\n")}
};

/// The static utilities that generate the CSS of a functional utility with an
/// arbitrary value, keyed by the root and the value as \`R:V\`. \`size-px\`
/// generates the CSS of \`size-[1px]\`, and \`shrink\` that of \`shrink-[1]\`.
/// A value that several utilities stand for is left out.
pub(super) static STATIC_VALUES: phf::Map<&'static str, (&'static str, TailwindVersion)> = phf_map! {
${staticValueLines.join("\n")}
};

/// The default value of \`--spacing\`.
pub(super) const DEFAULT_SPACING: &str = ${rustString(forms.defaultSpacing)};

// The values of the default theme, by namespace, with the oldest release from
// which every later release has the same value.
${valueBlocks.join("")}`;
}

export function renderRust(input: {
	propertyOrder: string[];
	themeKeys: Map<ThemeNamespacePrefix, Map<string, string>>;
	utilities: ExtractedUtilities;
	variants: ExtractedVariants;
	valueForms: ExtractedValueForms;
}): string {
	const { pool: keywordPool, idxOf: keywordIdx } = collectKeywordPool(
		input.utilities,
	);
	const {
		pool: signaturePool,
		declarations,
		exact,
		idxOf: sigIdx,
	} = collectSignaturePool(input.utilities);

	return [
		HEADER,
		renderPropertyIndex(input.propertyOrder),
		renderKeywordPool(keywordPool),
		renderSignaturePool(signaturePool),
		renderModifierSignatures(input.utilities, sigIdx),
		renderVariableSignatures(input.utilities, sigIdx),
		renderPropertySetSignatures(declarations, exact),
		renderStaticUtilities(input.utilities, sigIdx),
		renderFunctionalUtilities(input.utilities, sigIdx, keywordIdx),
		renderVariants(input.variants.variants),
		renderThemeValueMap("BREAKPOINT_VALUES", input.variants.breakpoints),
		renderThemeValueMap("CONTAINER_VALUES", input.variants.containers),
		renderThemeKeys(input.themeKeys),
		renderThemeColors(input.themeKeys),
		renderValueForms(input.valueForms, sigIdx),
	].join("\n");
}
