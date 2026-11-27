//! Hand-written types referenced by the codegen-emitted
//! `tailwind_preset_v4` data. New Tailwind namespaces / value types
//! surface as a compile error against an unknown variant — add it
//! (and its `keys()` arm for `ThemeNamespace`) below.

use biome_package::PackageJson;

use super::tailwind_preset_v4::{
    THEME_KEYS_ANIMATE, THEME_KEYS_ASPECT, THEME_KEYS_BACKGROUND_IMAGE, THEME_KEYS_BLUR,
    THEME_KEYS_BREAKPOINT, THEME_KEYS_COLOR, THEME_KEYS_CONTAINER, THEME_KEYS_DROP_SHADOW,
    THEME_KEYS_EASE, THEME_KEYS_FONT, THEME_KEYS_FONT_WEIGHT, THEME_KEYS_GRID_TEMPLATE_COLUMNS,
    THEME_KEYS_GRID_TEMPLATE_ROWS, THEME_KEYS_INSET_SHADOW, THEME_KEYS_LEADING,
    THEME_KEYS_PERSPECTIVE, THEME_KEYS_RADIUS, THEME_KEYS_SHADOW, THEME_KEYS_SPACING,
    THEME_KEYS_TEXT, THEME_KEYS_TEXT_SHADOW, THEME_KEYS_TRACKING, THEME_VALUES_ANIMATE,
    THEME_VALUES_ASPECT, THEME_VALUES_BACKGROUND_IMAGE, THEME_VALUES_BLUR, THEME_VALUES_BREAKPOINT,
    THEME_VALUES_COLOR, THEME_VALUES_CONTAINER, THEME_VALUES_DROP_SHADOW, THEME_VALUES_EASE,
    THEME_VALUES_FONT, THEME_VALUES_FONT_WEIGHT, THEME_VALUES_GRID_TEMPLATE_COLUMNS,
    THEME_VALUES_GRID_TEMPLATE_ROWS, THEME_VALUES_INSET_SHADOW, THEME_VALUES_LEADING,
    THEME_VALUES_PERSPECTIVE, THEME_VALUES_RADIUS, THEME_VALUES_SHADOW, THEME_VALUES_SPACING,
    THEME_VALUES_TEXT, THEME_VALUES_TEXT_SHADOW, THEME_VALUES_TRACKING,
};

// Named-path typed value categories. Matching is dispatched by the consumer
// on parser node kind (TwNumberValue / TwPercentageValue / TwModifier+number),
// not by CSS data-type predicates. A bare number must also be one the utility
// takes: `Integer` takes whole numbers (`z-10`) and `Multiplier` takes
// multiples of 0.25 (`p-1.5`). No utility takes any number, so the codegen's
// `Number` has no variant here.
#[derive(Copy, Clone, PartialEq, Eq)]
#[repr(u8)]
pub enum NamedValueType {
    Integer,
    Multiplier,
    Percentage,
    Ratio,
}

// CSS data types (from infer-data-type.ts). Bracketed arbitrary values use
// AST predicates — see candidate::resolve_arbitrary_branch.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum CssDataType {
    Color,
    Length,
    Percentage,
    Number,
    Integer,
    Ratio,
    Angle,
    Url,
    Position,
    BgSize,
    LineWidth,
    Image,
    FamilyName,
    GenericName,
    AbsoluteSize,
    RelativeSize,
    Vector,
}

impl CssDataType {
    /// The data type Tailwind names `name`, such as `bg-size`.
    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "color" => Self::Color,
            "length" => Self::Length,
            "percentage" => Self::Percentage,
            "number" => Self::Number,
            "integer" => Self::Integer,
            "ratio" => Self::Ratio,
            "angle" => Self::Angle,
            "url" => Self::Url,
            "position" => Self::Position,
            "bg-size" => Self::BgSize,
            "line-width" => Self::LineWidth,
            "image" => Self::Image,
            "family-name" => Self::FamilyName,
            "generic-name" => Self::GenericName,
            "absolute-size" => Self::AbsoluteSize,
            "relative-size" => Self::RelativeSize,
            "vector" => Self::Vector,
            _ => return None,
        })
    }
}

// Theme namespaces (from default theme.css).
#[derive(Copy, Clone, Debug, Hash, PartialEq, Eq)]
#[repr(u8)]
pub enum ThemeNamespace {
    Color,
    Spacing,
    Text,
    TextShadow,
    Font,
    FontWeight,
    Leading,
    Tracking,
    Breakpoint,
    Container,
    Radius,
    Shadow,
    InsetShadow,
    DropShadow,
    Blur,
    Perspective,
    Aspect,
    Ease,
    Animate,
    BackgroundImage,
    GridTemplateColumns,
    GridTemplateRows,
}

impl ThemeNamespace {
    pub const ALL: [Self; 22] = [
        Self::Color,
        Self::Spacing,
        Self::Text,
        Self::TextShadow,
        Self::Font,
        Self::FontWeight,
        Self::Leading,
        Self::Tracking,
        Self::Breakpoint,
        Self::Container,
        Self::Radius,
        Self::Shadow,
        Self::InsetShadow,
        Self::DropShadow,
        Self::Blur,
        Self::Perspective,
        Self::Aspect,
        Self::Ease,
        Self::Animate,
        Self::BackgroundImage,
        Self::GridTemplateColumns,
        Self::GridTemplateRows,
    ];

    /// The name of the namespace in theme variables: `color` in
    /// `--color-red-500`.
    pub fn css_name(self) -> &'static str {
        match self {
            Self::Color => "color",
            Self::Spacing => "spacing",
            Self::Text => "text",
            Self::TextShadow => "text-shadow",
            Self::Font => "font",
            Self::FontWeight => "font-weight",
            Self::Leading => "leading",
            Self::Tracking => "tracking",
            Self::Breakpoint => "breakpoint",
            Self::Container => "container",
            Self::Radius => "radius",
            Self::Shadow => "shadow",
            Self::InsetShadow => "inset-shadow",
            Self::DropShadow => "drop-shadow",
            Self::Blur => "blur",
            Self::Perspective => "perspective",
            Self::Aspect => "aspect",
            Self::Ease => "ease",
            Self::Animate => "animate",
            Self::BackgroundImage => "background-image",
            Self::GridTemplateColumns => "grid-template-columns",
            Self::GridTemplateRows => "grid-template-rows",
        }
    }

    pub fn from_css_name(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|namespace| namespace.css_name() == name)
    }

    /// The keys of the namespace in the default theme, with their values and
    /// the oldest release from which every later release has the value.
    pub fn values(self) -> &'static phf::Map<&'static str, (&'static str, TailwindVersion)> {
        match self {
            Self::Color => &THEME_VALUES_COLOR,
            Self::Spacing => &THEME_VALUES_SPACING,
            Self::Text => &THEME_VALUES_TEXT,
            Self::TextShadow => &THEME_VALUES_TEXT_SHADOW,
            Self::Font => &THEME_VALUES_FONT,
            Self::FontWeight => &THEME_VALUES_FONT_WEIGHT,
            Self::Leading => &THEME_VALUES_LEADING,
            Self::Tracking => &THEME_VALUES_TRACKING,
            Self::Breakpoint => &THEME_VALUES_BREAKPOINT,
            Self::Container => &THEME_VALUES_CONTAINER,
            Self::Radius => &THEME_VALUES_RADIUS,
            Self::Shadow => &THEME_VALUES_SHADOW,
            Self::InsetShadow => &THEME_VALUES_INSET_SHADOW,
            Self::DropShadow => &THEME_VALUES_DROP_SHADOW,
            Self::Blur => &THEME_VALUES_BLUR,
            Self::Perspective => &THEME_VALUES_PERSPECTIVE,
            Self::Aspect => &THEME_VALUES_ASPECT,
            Self::Ease => &THEME_VALUES_EASE,
            Self::Animate => &THEME_VALUES_ANIMATE,
            Self::BackgroundImage => &THEME_VALUES_BACKGROUND_IMAGE,
            Self::GridTemplateColumns => &THEME_VALUES_GRID_TEMPLATE_COLUMNS,
            Self::GridTemplateRows => &THEME_VALUES_GRID_TEMPLATE_ROWS,
        }
    }

    pub fn keys(self) -> &'static phf::Set<&'static str> {
        match self {
            Self::Color => &THEME_KEYS_COLOR,
            Self::Spacing => &THEME_KEYS_SPACING,
            Self::Text => &THEME_KEYS_TEXT,
            Self::TextShadow => &THEME_KEYS_TEXT_SHADOW,
            Self::Font => &THEME_KEYS_FONT,
            Self::FontWeight => &THEME_KEYS_FONT_WEIGHT,
            Self::Leading => &THEME_KEYS_LEADING,
            Self::Tracking => &THEME_KEYS_TRACKING,
            Self::Breakpoint => &THEME_KEYS_BREAKPOINT,
            Self::Container => &THEME_KEYS_CONTAINER,
            Self::Radius => &THEME_KEYS_RADIUS,
            Self::Shadow => &THEME_KEYS_SHADOW,
            Self::InsetShadow => &THEME_KEYS_INSET_SHADOW,
            Self::DropShadow => &THEME_KEYS_DROP_SHADOW,
            Self::Blur => &THEME_KEYS_BLUR,
            Self::Perspective => &THEME_KEYS_PERSPECTIVE,
            Self::Aspect => &THEME_KEYS_ASPECT,
            Self::Ease => &THEME_KEYS_EASE,
            Self::Animate => &THEME_KEYS_ANIMATE,
            Self::BackgroundImage => &THEME_KEYS_BACKGROUND_IMAGE,
            Self::GridTemplateColumns => &THEME_KEYS_GRID_TEMPLATE_COLUMNS,
            Self::GridTemplateRows => &THEME_KEYS_GRID_TEMPLATE_ROWS,
        }
    }
}

/// A Tailwind CSS release, by its minor version.
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum TailwindVersion {
    V3_0,
    V4_0,
    V4_1,
    V4_2,
    V4_3,
}

impl TailwindVersion {
    /// The release the generated preset describes.
    pub const NEWEST: Self = Self::V4_3;

    /// Returns the range of versions released before this one.
    pub const fn older_versions(self) -> &'static str {
        match self {
            Self::V3_0 => "<3.0.0",
            Self::V4_0 => "<4.0.0",
            Self::V4_1 => "<4.1.0",
            Self::V4_2 => "<4.2.0",
            Self::V4_3 => "<4.3.0",
        }
    }

    /// Returns the oldest v4 release that the `tailwindcss` version range of
    /// `manifest` allows, or [Self::NEWEST] without a manifest.
    pub fn oldest_v4_allowed_by(manifest: Option<&PackageJson>) -> Self {
        let Some(manifest) = manifest else {
            return Self::NEWEST;
        };
        [Self::V4_0, Self::V4_1, Self::V4_2]
            .into_iter()
            .find(|version| {
                manifest.matches_dependency("tailwindcss", version.next().older_versions())
            })
            .unwrap_or(Self::NEWEST)
    }

    const fn next(self) -> Self {
        match self {
            Self::V3_0 => Self::V4_0,
            Self::V4_0 => Self::V4_1,
            Self::V4_1 => Self::V4_2,
            Self::V4_2 | Self::V4_3 => Self::V4_3,
        }
    }
}

/// A theme namespace a functional utility takes keys of, and the arbitrary
/// values that generate the same CSS as a key of it. Each form holds the
/// oldest release from which every later release has it, or `None`.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct ThemeValueForm {
    pub namespace: ThemeNamespace,
    /// A key generates the CSS of its variable as an arbitrary value:
    /// `rounded-lg` generates the CSS of `rounded-[var(--radius-lg)]` and of
    /// `rounded-(--radius-lg)`.
    pub variable: Option<TailwindVersion>,
    /// The value of a key, as an arbitrary value, generates the CSS of the key
    /// with that value in place of the variable: `rounded-[0.5rem]` generates
    /// the CSS of `rounded-lg` with `0.5rem` in place of `var(--radius-lg)`.
    pub value: Option<TailwindVersion>,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum VariantKind {
    Static,
    Functional,
    Compound,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum VariantCompare {
    Default,
    BreakpointAsc,
    BreakpointDesc,
    ContainerAsc,
    ContainerDesc,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct VariantEntry {
    pub kind: VariantKind,
    pub order: u16,
    pub compare: VariantCompare,
    /// Tailwind's `Compounds` bitflags for what this variant emits:
    /// `1` = at-rules (media / container queries), `2` = style rules
    /// (selectors), `0` = neither.
    pub compounds: u8,
    /// The `Compounds` bitflags a compound variant (`group-*`, `has-*`)
    /// accepts as its nested variant; `0` for non-compound variants.
    pub compounds_with: u8,
}

#[derive(Copy, Clone)]
pub struct UtilityEntry {
    /// Index into `SIGNATURE_POOL` — the ascending property-order
    /// indices this utility's declarations touch. Utilities share an
    /// index only when they set the same properties under the same
    /// selectors and at-rules.
    pub sig: u16,
    /// Total declaration count, Tailwind's tie-break after the
    /// signature (wider utilities sort first).
    pub count: u8,
    /// Whether Tailwind registers a negative form (`-m-px` exists,
    /// `-flex` does not).
    pub has_negative: bool,
}

/// The `/modifier` a named branch accepts. A color branch takes an opacity
/// modifier (`bg-red-500/50`); a font-size branch takes a line-height
/// modifier (`text-lg/8`, `text-lg/loose`); every other branch takes none,
/// so a modifier makes the candidate invalid (`w-1/foo`, `p-4/2`).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum ModifierKind {
    None,
    Opacity,
    LineHeight,
}

// Named-path dispatch branches inside a functional utility's compileFn.
// After the branch discriminant each variant carries a `ModifierKind` (the
// `/modifier` it accepts) then the `(u16, u8)` placement: a `SIGNATURE_POOL`
// index and the declaration count.
//
// - Theme:    theme-namespace lookup (`text-lg` ↔ `--text-lg`).
// - Keyword:  hardcoded keyword set baked into the compileFn
//             (`origin-top`, `accent-current`). First field is an index
//             into `KEYWORD_POOL`.
// - Typed:    predicate match for bare value patterns (`p-4` Number,
//             `from-25%` Percentage, `w-1/2` Ratio).
#[derive(Copy, Clone)]
pub enum NamedBranch {
    Theme(ThemeNamespace, ModifierKind, u16, u8),
    Keyword(u16, ModifierKind, u16, u8),
    Typed(NamedValueType, ModifierKind, u16, u8),
}

// Arbitrary-path dispatch branches inside a functional utility's compileFn.
// The trailing `(u16, u8)` payload is the placement, as in `NamedBranch`.
//
// - Typed:     predicate match used for utilities whose property differs by
//              CSS data type (`from-[#fff]` → `--tw-gradient-from`,
//              `from-[10px]` → `--tw-gradient-from-position`).
// - Fallback:  type-blind fallback used when the utility emits the same
//              property regardless of CSS data type (`p-[10px]`, `p-[#fff]`
//              → `padding`). Resolved after every `Typed` branch.
#[derive(Copy, Clone)]
pub enum ArbitraryBranch {
    Typed(CssDataType, ModifierKind, u16, u8),
    Fallback(ModifierKind, u16, u8),
}

#[derive(Copy, Clone)]
pub struct FunctionalEntry {
    pub named_branches: &'static [NamedBranch],
    pub arbitrary_branches: &'static [ArbitraryBranch],
    /// Placement of the bare basename when the utility compiles without
    /// a value (`border`, `ring`, `shadow` have defaults; `w` does
    /// not), as a (`SIGNATURE_POOL` index, declaration count) pair.
    pub bare: Option<(u16, u8)>,
    /// Placements of the bare basename with a modifier, split by
    /// modifier shape because the compiled declarations differ:
    /// a numeric or bracketed modifier (`shadow/50` adds an opacity
    /// declaration) versus a bare-word modifier (`@container/sidebar`
    /// names the container). `None` when the modifier invalidates the
    /// candidate, which is the case for almost every utility.
    pub bare_opacity: Option<(u16, u8)>,
    pub bare_name: Option<(u16, u8)>,
    pub negative: Option<Negative>,
}

#[derive(Copy, Clone)]
pub enum Negative {
    SameBranches,
    Distinct {
        named_branches: &'static [NamedBranch],
        arbitrary_branches: &'static [ArbitraryBranch],
    },
}

#[cfg(test)]
mod tests {
    use color::parse_color;

    use super::super::tailwind_preset_v4::THEME_COLOR_VALUES;
    use super::*;

    #[test]
    fn theme_color_values_match_parse_color() {
        assert_eq!(THEME_COLOR_VALUES.len(), THEME_KEYS_COLOR.len());
        for (key, source) in [
            ("red-500", "oklch(63.7% 0.237 25.331)"),
            ("neutral-950", "oklch(14.5% 0 none)"),
            ("black", "#000"),
        ] {
            let generated = THEME_COLOR_VALUES.get(key).unwrap();
            let parsed = parse_color(source).unwrap();
            // `parse_color` also sets a private "named color space" flag, so
            // compare the observable parts instead of the whole value.
            assert_eq!(generated.cs, parsed.cs, "{key}");
            assert_eq!(generated.flags.missing(), parsed.flags.missing(), "{key}");
            assert_eq!(generated.components, parsed.components, "{key}");
        }
    }
}
