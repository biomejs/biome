//! Additions to the default Tailwind CSS configuration, read from the user's
//! stylesheet (the `tailwind.stylesheet` option).
//!
//! Candidate resolution consults a [TailwindDesignSystem] before the generated
//! defaults: theme values make classes like `bg-brand` known, `@utility` rules
//! add static utilities, `@custom-variant` rules add variants, and breakpoint
//! and container values change how size variants compare. The roots of
//! `@utility` rules that take a value, such as `slide-in-from-top-*`, tell the
//! parser how to split classes like `slide-in-from-top-4`.

use std::sync::{Arc, LazyLock};

use biome_analyze::options::TailwindOptions;
use biome_module_graph::{
    ModuleDb, ModuleInfo, TailwindFunctionalUtility, TailwindStylesheet, TailwindThemeEntry,
    TailwindValueArgument, tailwind_stylesheet,
};
use biome_tailwind_parser::{BaseNameStore, TailwindParserOptions};
use biome_tailwind_syntax::metadata::BASENAMES_WITH_DASHES;
use rustc_hash::{FxHashMap, FxHashSet};

use super::tailwind_preset_v4::{DEFAULT_SPACING, PROPERTY_INDEX};
use super::tailwind_preset_v4_types::{CssDataType, TailwindVersion, ThemeNamespace};

/// The parts of a user's Tailwind CSS configuration that change which classes
/// Tailwind knows and the CSS it generates for them. The default value
/// describes the default configuration.
#[derive(Debug, Default, Eq, PartialEq)]
pub struct TailwindDesignSystem {
    theme: FxHashMap<ThemeNamespace, ThemeValues>,
    /// Every theme variable the stylesheet defines, such as
    /// `--percentage-50`, including those outside the known namespaces.
    theme_variables: FxHashSet<Box<str>>,
    utilities: FxHashMap<Box<str>, CustomUtility>,
    /// Utilities declared with `@utility <name>-*`, by name. A negative
    /// utility's name keeps its sign, as in `-zoom-in`. Tailwind compiles
    /// every definition of a name.
    functional_utilities: FxHashMap<Box<str>, Vec<CustomFunctionalUtility>>,
    /// The names of [Self::functional_utilities] without their sign.
    functional_roots: FxHashSet<Box<str>>,
    /// Custom variant names, mapped to their declaration index. Tailwind
    /// registers them after its own variants, in declaration order.
    variants: FxHashMap<Box<str>, u16>,
    /// The built-in dashed basenames and the roots of the stylesheet's
    /// functional utilities, when it declares any with a dash.
    base_names: Option<BaseNameStore>,
    /// What the stylesheet does with `--spacing`, the step of the spacing
    /// scale.
    spacing: Spacing,
    /// The theme variables declared in `@theme inline` or `@theme reference`,
    /// whose utilities don't write `var(--name)` as is.
    inline_variables: FxHashSet<Box<str>>,
}

/// What a stylesheet does with `--spacing`.
#[derive(Debug, Default, Eq, PartialEq)]
enum Spacing {
    /// The stylesheet leaves the default value.
    #[default]
    Default,
    Defined(Box<str>),
    /// The stylesheet removed the variable, as `--spacing-*: initial` does.
    Removed,
}

#[derive(Debug, Default, Eq, PartialEq)]
struct ThemeValues {
    /// Whether `--<namespace>-*: initial` removed the default values.
    reset: bool,
    /// Keys defined by the stylesheet, mapped to their values.
    values: FxHashMap<Box<str>, Box<str>>,
    /// Keys removed one at a time, as in `--color-red-500: initial`.
    removed: FxHashSet<Box<str>>,
}

/// A static utility declared with `@utility`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct CustomUtility {
    /// Ascending indices into Tailwind's property order of the properties the
    /// utility sets.
    pub(super) signature: Box<[u16]>,
    /// The number of declarations, Tailwind's tie-break after the signature.
    pub(super) count: u8,
    /// See [declared_properties]. `None` as well when the stylesheet declares
    /// the name more than once.
    pub(super) properties: Option<Arc<[Box<str>]>>,
}

/// A utility declared with `@utility <name>-*`.
#[derive(Debug, Eq, PartialEq)]
pub(super) struct CustomFunctionalUtility {
    /// The declarations, including those of nested rules, in source order.
    pub(super) declarations: Box<[CustomDeclaration]>,
    /// Whether the rule holds only plain declarations, with no nested rule or
    /// at-rule such as `@apply`.
    pub(super) has_only_declarations: bool,
}

/// A declaration of a [CustomFunctionalUtility].
#[derive(Debug, Eq, PartialEq)]
pub(super) struct CustomDeclaration {
    /// The property name, such as `tab-size` or `--tw-enter-opacity`.
    pub(super) name: Box<str>,
    /// The index of the property in Tailwind's property order, or `None` for
    /// a custom property or a property outside the order.
    pub(super) property: Option<u16>,
    /// The `--value(…)` and `--modifier(…)` functions of the value, in source
    /// order.
    pub(super) functions: Box<[ValueFunction]>,
}

/// A `--value(…)` or `--modifier(…)` function.
#[derive(Debug, Eq, PartialEq)]
pub(super) struct ValueFunction {
    pub(super) is_modifier: bool,
    pub(super) arguments: Box<[ValueArgument]>,
}

/// An argument of a [ValueFunction] that Tailwind can match a value against.
#[derive(Debug, Eq, PartialEq)]
pub(super) enum ValueArgument {
    /// A bare value of a type, such as `integer` in `--value(integer)`.
    Bare(BareValueType),
    /// Any arbitrary value: `--value([*])`.
    AnyArbitrary,
    /// An arbitrary value of a type, such as `length` in `--value([length])`,
    /// or `None` for a type Tailwind can't infer, such as `duration`.
    Arbitrary(Option<CssDataType>),
    /// A key of a theme namespace, such as `--tab-size` in
    /// `--value(--tab-size-*)`.
    Theme(Box<str>),
    /// A literal value, such as `auto` in `--value("auto")`.
    Literal(Box<str>),
}

/// The bare value types `--value(…)` accepts.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum BareValueType {
    Integer,
    Number,
    Percentage,
    Ratio,
}

/// What the stylesheet says about a theme key.
pub(super) enum ThemeLookup<'a> {
    /// The stylesheet defines the key with this value.
    Defined(&'a str),
    /// The stylesheet removed the key, or the namespace's default values, and
    /// didn't define the key again.
    Removed,
    /// The default configuration decides.
    Default,
}

static DEFAULT: LazyLock<TailwindDesignSystem> = LazyLock::new(TailwindDesignSystem::default);

impl TailwindDesignSystem {
    /// The default configuration, for analyses without a stylesheet.
    pub fn default_ref() -> &'static Self {
        &DEFAULT
    }

    /// Reads the stylesheet configured in `options` from the module graph. The
    /// result describes the default configuration when no stylesheet is
    /// configured or the module graph doesn't know it.
    pub fn from_module_graph(module_db: &dyn ModuleDb, options: &TailwindOptions) -> Arc<Self> {
        options
            .stylesheet()
            .and_then(|path| module_db.module_for_path(path))
            .map_or_default(|module| tailwind_design_system(module_db, module))
    }

    /// Whether the design system has nothing beyond the default configuration.
    pub fn is_default(&self) -> bool {
        self.theme.is_empty()
            && self.utilities.is_empty()
            && self.functional_utilities.is_empty()
            && self.variants.is_empty()
    }

    /// Records a theme variable such as `--color-brand: #00f`. The value
    /// `initial` removes the key, as in `--color-red-500: initial`.
    pub fn add_theme_variable(&mut self, name: &str, value: &str) {
        if value.trim() == "initial" {
            self.theme_variables.remove(name);
        } else {
            self.theme_variables.insert(name.into());
        }
        if name == "--spacing" {
            self.spacing = match value.trim() {
                "initial" => Spacing::Removed,
                value => Spacing::Defined(value.into()),
            };
        }
        let Some((namespace, key)) = theme_key(name) else {
            return;
        };
        let values = self.theme.entry(namespace).or_default();
        let value = value.trim();
        if value == "initial" {
            values.values.remove(key);
            values.removed.insert(key.into());
        } else {
            values.removed.remove(key);
            values.values.insert(key.into(), value.into());
        }
    }

    /// Records a reset such as `--color-*: initial`, where `reference` is the
    /// part before `-*` (`--color`). `--*: initial` (reference `--`) resets
    /// every namespace.
    pub fn reset_theme(&mut self, reference: &str) {
        let Some(name) = reference.strip_prefix("--") else {
            return;
        };
        if name.is_empty() {
            self.theme_variables.clear();
        } else {
            self.theme_variables.retain(|variable| {
                variable
                    .strip_prefix(reference)
                    .is_none_or(|key| !key.starts_with('-'))
            });
        }
        // Tailwind removes every variable that starts with the reference,
        // which includes `--spacing` for `--spacing-*: initial`.
        if name.is_empty() || name == "spacing" {
            self.spacing = Spacing::Removed;
        }
        if name.is_empty() {
            for namespace in ThemeNamespace::ALL {
                self.reset_namespace(namespace);
            }
        } else if let Some(namespace) = ThemeNamespace::from_css_name(name) {
            self.reset_namespace(namespace);
        }
    }

    fn reset_namespace(&mut self, namespace: ThemeNamespace) {
        let values = self.theme.entry(namespace).or_default();
        values.reset = true;
        values.values.clear();
        values.removed.clear();
    }

    /// Records a static utility declared with `@utility`, given the property
    /// names of its declarations and their count. `declared` holds
    /// the property names, custom properties included, of a rule that holds
    /// only plain declarations, and is `None` for any other rule.
    pub fn add_utility<'a>(
        &mut self,
        name: &str,
        properties: impl IntoIterator<Item = &'a str>,
        declaration_count: usize,
        declared: Option<&[&str]>,
    ) {
        let mut signature: Vec<u16> = properties
            .into_iter()
            .filter_map(|property| PROPERTY_INDEX.get(property).copied())
            .collect();
        signature.sort_unstable();
        signature.dedup();
        self.utilities.insert(
            name.into(),
            CustomUtility {
                signature: signature.into_boxed_slice(),
                count: u8::try_from(declaration_count).unwrap_or(u8::MAX),
                // Tailwind compiles every declaration of a name, so the
                // properties of one don't describe the class.
                properties: if self.utilities.contains_key(name) {
                    None
                } else {
                    declared.and_then(|names| declared_properties(names.iter().copied()))
                },
            },
        );
    }

    /// Records a variant declared with `@custom-variant`.
    pub fn add_variant(&mut self, name: &str) {
        let index = u16::try_from(self.variants.len()).unwrap_or(u16::MAX);
        self.variants.entry(name.into()).or_insert(index);
    }

    /// Whether `key` is a value of the theme `namespace`.
    pub(super) fn has_theme_key(&self, namespace: ThemeNamespace, key: &str) -> bool {
        match self.theme_lookup(namespace, key) {
            ThemeLookup::Defined(_) => true,
            ThemeLookup::Removed => false,
            ThemeLookup::Default => namespace.keys().contains(key),
        }
    }

    pub(super) fn theme_lookup(&self, namespace: ThemeNamespace, key: &str) -> ThemeLookup<'_> {
        let Some(values) = self.theme.get(&namespace) else {
            return ThemeLookup::Default;
        };
        match values.values.get(key) {
            Some(value) => ThemeLookup::Defined(value),
            None if values.reset || values.removed.contains(key) => ThemeLookup::Removed,
            None => ThemeLookup::Default,
        }
    }

    /// The oldest release from which every later release has `key` in the
    /// theme `namespace`, or `None` when the stylesheet removed it or no release
    /// has it. A key the stylesheet defines is in every release.
    pub(super) fn theme_key_since(
        &self,
        namespace: ThemeNamespace,
        key: &str,
    ) -> Option<TailwindVersion> {
        match self.theme_lookup(namespace, key) {
            ThemeLookup::Defined(_) => Some(TailwindVersion::V3_0),
            ThemeLookup::Removed => None,
            ThemeLookup::Default => namespace.values().get(key).map(|(_, since)| *since),
        }
    }

    /// Whether the stylesheet defines `key` in a namespace outside the known
    /// ones, as `--background-color-primary` does for `primary`. Tailwind reads
    /// some of those namespaces before a known one, as `bg-primary` reads
    /// `--background-color-primary` before `--color-primary`.
    pub(super) fn has_unknown_namespace_key(&self, key: &str) -> bool {
        let suffix = format!("-{key}");
        self.theme_variables.iter().any(|variable| {
            variable.len() > suffix.len() + 2
                && variable.ends_with(&suffix)
                && theme_key(variable).is_none()
        })
    }

    /// Records whether the theme variable `name` was last declared in
    /// `@theme inline` or `@theme reference`.
    pub fn set_inline_theme_variable(&mut self, name: &str, inline: bool) {
        if inline {
            self.inline_variables.insert(name.into());
        } else {
            self.inline_variables.remove(name);
        }
    }

    /// Whether the stylesheet declares the theme variable `name` in
    /// `@theme inline` or `@theme reference`, where utilities that take it
    /// don't write `var(name)` as is.
    pub(super) fn is_inline_theme_variable(&self, name: &str) -> bool {
        self.inline_variables.contains(name)
    }

    /// The keys of the theme `namespace` with their values, both those of the
    /// default theme and those the stylesheet defines, and the oldest release
    /// from which every later release has a default value. The order is
    /// unspecified.
    pub(super) fn theme_entries(
        &self,
        namespace: ThemeNamespace,
    ) -> impl Iterator<Item = (&str, &str, TailwindVersion)> {
        let stylesheet = self.theme.get(&namespace);
        let defaults = namespace
            .values()
            .entries()
            .filter(move |(key, _)| {
                stylesheet.is_none_or(|values| {
                    !values.reset
                        && !values.removed.contains(**key)
                        && !values.values.contains_key(**key)
                })
            })
            .map(|(key, (value, since))| (*key, *value, *since));
        stylesheet
            .into_iter()
            .flat_map(|values| &values.values)
            .map(|(key, value)| (key.as_ref(), value.as_ref(), TailwindVersion::V3_0))
            .chain(defaults)
    }

    /// Whether the theme pairs `key` of `namespace` with another value, as
    /// `--text-lg--line-height` does. A utility that takes `key` then sets
    /// more than the value of `key`.
    pub(super) fn has_companion(&self, namespace: ThemeNamespace, key: &str) -> bool {
        let prefix = format!("--{}-{key}--", namespace.css_name());
        self.theme_variables
            .iter()
            .any(|variable| variable.starts_with(&prefix))
            // The default theme only pairs its font sizes.
            || self.theme_pairs(namespace, key, "line-height")
    }

    /// The value of `--spacing`, or `None` when the stylesheet removed it.
    pub(super) fn spacing(&self) -> Option<&str> {
        match &self.spacing {
            Spacing::Default => Some(DEFAULT_SPACING),
            Spacing::Defined(value) => Some(value),
            Spacing::Removed => None,
        }
    }

    /// The colors the stylesheet defines, with their values, such as `brand`
    /// and `#00f` for `--color-brand: #00f`. The order is unspecified.
    pub fn stylesheet_colors(&self) -> impl Iterator<Item = (&str, &str)> {
        self.theme
            .get(&ThemeNamespace::Color)
            .into_iter()
            .flat_map(|colors| &colors.values)
            .map(|(name, value)| (name.as_ref(), value.as_ref()))
    }

    /// The value the stylesheet gives the color `name`, such as `#00f` for
    /// `brand` with `--color-brand: #00f`.
    pub fn stylesheet_color(&self, name: &str) -> Option<&str> {
        self.theme
            .get(&ThemeNamespace::Color)?
            .values
            .get(name)
            .map(AsRef::as_ref)
    }

    pub(super) fn utility(&self, name: &str) -> Option<&CustomUtility> {
        self.utilities.get(name)
    }

    /// The definitions of the functional utility `name`, such as `tab` for
    /// `@utility tab-*`.
    pub(super) fn functional_utility(&self, name: &str) -> &[CustomFunctionalUtility] {
        self.functional_utilities
            .get(name)
            .map_or(&[], |definitions| definitions.as_slice())
    }

    pub(super) fn has_functional_utilities(&self) -> bool {
        !self.functional_utilities.is_empty()
    }

    /// Whether a functional utility, negative or not, has the root `name`,
    /// such as `zoom-in` for `@utility -zoom-in-*`.
    pub(super) fn is_functional_root(&self, name: &str) -> bool {
        self.functional_roots.contains(name)
    }

    /// Whether the theme namespace `reference`, such as `--color` or
    /// `--percentage`, has the key `key`.
    pub(crate) fn has_theme_value(&self, reference: &str, key: &str) -> bool {
        if let Some(namespace) = reference
            .strip_prefix("--")
            .and_then(ThemeNamespace::from_css_name)
        {
            return self.has_theme_key(namespace, key);
        }
        let mut name = String::with_capacity(reference.len() + 1 + key.len());
        name.push_str(reference);
        name.push('-');
        name.push_str(key);
        self.theme_variables.contains(name.as_str())
    }

    /// Whether the theme pairs `key` of `namespace` with a value for
    /// `property`, as `--text-lg--line-height` does for `line-height`. A
    /// utility that takes `key` sets `property` too.
    pub(super) fn theme_pairs(&self, namespace: ThemeNamespace, key: &str, property: &str) -> bool {
        if !self.theme_variables.is_empty() {
            let name = format!("--{}-{key}--{property}", namespace.css_name());
            if self.theme_variables.contains(name.as_str()) {
                return true;
            }
        }
        // The default theme only pairs its font sizes, each with a line
        // height.
        namespace == ThemeNamespace::Text
            && property == "line-height"
            && namespace.keys().contains(key)
            && !self
                .theme
                .get(&namespace)
                .is_some_and(|values| values.reset)
    }

    pub(super) fn has_utilities(&self) -> bool {
        !self.utilities.is_empty()
    }

    /// The declaration index of a custom variant.
    pub(crate) fn variant(&self, name: &str) -> Option<u16> {
        self.variants.get(name).copied()
    }

    /// Options for parsing class strings, aware of the stylesheet's utility
    /// roots.
    pub fn parser_options(&self) -> TailwindParserOptions<'_> {
        match &self.base_names {
            Some(base_names) => TailwindParserOptions::with_base_names(base_names),
            None => TailwindParserOptions::default(),
        }
    }
}

impl From<&TailwindStylesheet> for TailwindDesignSystem {
    fn from(stylesheet: &TailwindStylesheet) -> Self {
        let mut design = Self::default();
        for entry in &stylesheet.theme {
            match entry {
                TailwindThemeEntry::Variable {
                    name,
                    value,
                    inline,
                } => {
                    design.add_theme_variable(name.text(), value.text());
                    design.set_inline_theme_variable(name.text(), *inline);
                }
                TailwindThemeEntry::Reset { reference } => design.reset_theme(reference.text()),
            }
        }
        for utility in &stylesheet.utilities {
            let declared: Option<Vec<&str>> = utility
                .declared_properties
                .as_ref()
                .map(|names| names.iter().map(|name| name.text()).collect());
            design.add_utility(
                utility.name.text(),
                utility.properties.iter().map(|property| property.text()),
                utility.declaration_count,
                declared.as_deref(),
            );
        }
        for variant in &stylesheet.custom_variants {
            design.add_variant(variant.text());
        }
        for utility in &stylesheet.functional_utilities {
            // The sign of a negative root such as `-zoom-in` is parsed
            // separately.
            let name = utility.name.text();
            design
                .functional_roots
                .insert(name.strip_prefix('-').unwrap_or(name).into());
            design
                .functional_utilities
                .entry(utility.name.text().into())
                .or_default()
                .push(CustomFunctionalUtility::from(utility));
        }
        // Roots without a dash already parse as a whole.
        let mut base_names: Vec<&str> = design
            .functional_roots
            .iter()
            .map(AsRef::as_ref)
            .filter(|name| name.contains('-'))
            .collect();
        if !base_names.is_empty() {
            // Sorted so that equal stylesheets build equal stores.
            base_names.sort_unstable();
            base_names.extend_from_slice(BASENAMES_WITH_DASHES);
            design.base_names = Some(BaseNameStore::new(&base_names));
        }
        design
    }
}

impl From<&TailwindFunctionalUtility> for CustomFunctionalUtility {
    fn from(utility: &TailwindFunctionalUtility) -> Self {
        let declarations = utility
            .declarations
            .iter()
            .map(|declaration| CustomDeclaration {
                name: declaration.property.text().into(),
                property: PROPERTY_INDEX.get(declaration.property.text()).copied(),
                functions: declaration
                    .functions
                    .iter()
                    .map(|function| ValueFunction {
                        is_modifier: function.is_modifier,
                        arguments: function
                            .arguments
                            .iter()
                            .filter_map(ValueArgument::new)
                            .collect(),
                    })
                    .collect(),
            })
            .collect();
        Self {
            declarations,
            has_only_declarations: utility.has_only_declarations,
        }
    }
}

/// The property names a utility declared with `@utility` sets, in ascending
/// order, given those of its declarations. Tailwind compiles a rule that holds
/// only plain declarations to exactly these, outside any selector or at-rule.
///
/// Returns `None` when the utility sets no property, or sets one more than
/// once: Tailwind-based tools compare the declarations themselves, so a set of
/// names can't stand in for them.
pub(super) fn declared_properties<'a>(
    names: impl IntoIterator<Item = &'a str>,
) -> Option<Arc<[Box<str>]>> {
    let mut names: Vec<Box<str>> = names.into_iter().map(Box::from).collect();
    names.sort_unstable();
    let len = names.len();
    names.dedup();
    (len > 0 && names.len() == len).then(|| names.into())
}

impl ValueArgument {
    /// Tailwind ignores bare value types other than [BareValueType]'s.
    fn new(argument: &TailwindValueArgument) -> Option<Self> {
        Some(match argument {
            TailwindValueArgument::Type(name) => Self::Bare(match name.text() {
                "integer" => BareValueType::Integer,
                "number" => BareValueType::Number,
                "percentage" => BareValueType::Percentage,
                "ratio" => BareValueType::Ratio,
                _ => return None,
            }),
            TailwindValueArgument::ArbitraryType(name) => match name.text() {
                "*" => Self::AnyArbitrary,
                name => Self::Arbitrary(CssDataType::from_name(name)),
            },
            TailwindValueArgument::Theme(reference) => Self::Theme(reference.text().into()),
            TailwindValueArgument::Literal(literal) => Self::Literal(literal.text().into()),
        })
    }
}

/// Returns the design system of the stylesheet `module`.
///
/// Tracked: depends on [tailwind_stylesheet] of `module`.
#[salsa::tracked(returns(clone))]
fn tailwind_design_system(db: &dyn ModuleDb, module: ModuleInfo) -> Arc<TailwindDesignSystem> {
    Arc::new(TailwindDesignSystem::from(tailwind_stylesheet(db, module)))
}

/// Splits a theme variable name into its namespace and key:
/// `--color-brand-500` is key `brand-500` of the color namespace. Returns
/// `None` for variables outside the known namespaces and for sub-properties
/// such as `--text-lg--line-height`.
pub(super) fn theme_key(name: &str) -> Option<(ThemeNamespace, &str)> {
    let name = name.strip_prefix("--")?;
    // Namespaces such as `text` and `text-shadow` share a prefix, so the
    // longest match wins.
    let (namespace, key) = ThemeNamespace::ALL
        .iter()
        .filter_map(|&namespace| {
            let key = name.strip_prefix(namespace.css_name())?.strip_prefix('-')?;
            Some((namespace, key))
        })
        .max_by_key(|(namespace, _)| namespace.css_name().len())?;
    (!key.is_empty() && !key.contains("--")).then_some((namespace, key))
}

#[cfg(test)]
mod tests {
    use biome_module_graph::TailwindFunctionalUtility;
    use biome_rowan::{Direction, NodeCache};
    use biome_tailwind_parser::parse_tailwind_with_options;
    use biome_tailwind_syntax::TailwindSyntaxKind;

    use super::*;

    #[test]
    fn theme_keys_use_the_longest_namespace() {
        assert!(matches!(
            theme_key("--text-shadow-glow"),
            Some((ThemeNamespace::TextShadow, "glow"))
        ));
        assert!(matches!(
            theme_key("--text-huge"),
            Some((ThemeNamespace::Text, "huge"))
        ));
        assert!(theme_key("--text-lg--line-height").is_none());
        assert!(theme_key("--my-variable").is_none());
    }

    #[test]
    fn reset_removes_defaults_but_keeps_later_values() {
        let mut design = TailwindDesignSystem::default();
        design.reset_theme("--color");
        design.add_theme_variable("--color-brand", "#00f");
        assert!(design.has_theme_key(ThemeNamespace::Color, "brand"));
        assert!(!design.has_theme_key(ThemeNamespace::Color, "red-500"));
        assert!(design.has_theme_key(ThemeNamespace::Radius, "lg"));
    }

    #[test]
    fn reset_all_namespaces() {
        let mut design = TailwindDesignSystem::default();
        design.add_theme_variable("--color-brand", "#00f");
        design.reset_theme("--");
        assert!(!design.has_theme_key(ThemeNamespace::Color, "brand"));
        assert!(!design.has_theme_key(ThemeNamespace::Radius, "lg"));
    }

    #[test]
    fn initial_removes_a_single_key() {
        let mut design = TailwindDesignSystem::default();
        design.add_theme_variable("--color-red-500", " initial ");
        assert!(!design.has_theme_key(ThemeNamespace::Color, "red-500"));
        assert!(design.has_theme_key(ThemeNamespace::Color, "red-600"));
        design.add_theme_variable("--color-red-500", "#f00");
        assert!(design.has_theme_key(ThemeNamespace::Color, "red-500"));
    }

    #[test]
    fn theme_values_outside_known_namespaces_follow_resets() {
        let mut design = TailwindDesignSystem::default();
        design.add_theme_variable("--percentage-half", "0.5");
        design.add_theme_variable("--percentages-half", "0.5");
        design.reset_theme("--percentage");
        design.add_theme_variable("--percentage-full", "1");
        assert!(!design.has_theme_value("--percentage", "half"));
        assert!(design.has_theme_value("--percentages", "half"));
        assert!(design.has_theme_value("--percentage", "full"));
        design.add_theme_variable("--percentage-full", "initial");
        assert!(!design.has_theme_value("--percentage", "full"));
        // Known namespaces keep their default keys.
        assert!(design.has_theme_value("--color", "red-500"));
    }

    #[test]
    fn functional_utility_roots_split_classes() {
        let functional_utilities = ["slide-in-from-top", "-zoom-in", "delay"]
            .map(|name| TailwindFunctionalUtility {
                name: name.into(),
                declarations: Box::default(),
                has_only_declarations: true,
            })
            .into();
        let design = TailwindDesignSystem::from(&TailwindStylesheet {
            functional_utilities,
            ..TailwindStylesheet::default()
        });
        for (class, expected_base) in [
            ("slide-in-from-top-[48%]", "slide-in-from-top"),
            ("-zoom-in-50", "zoom-in"),
            ("delay-150", "delay"),
            ("border-t-2", "border-t"),
        ] {
            let parsed = parse_tailwind_with_options(
                class,
                &mut NodeCache::default(),
                design.parser_options(),
            );
            assert!(!parsed.has_errors(), "{class}");
            let base = parsed
                .syntax()
                .descendants_tokens(Direction::Next)
                .find(|token| token.kind() == TailwindSyntaxKind::TW_BASE)
                .map(|token| token.text_trimmed().to_string());
            assert_eq!(base.as_deref(), Some(expected_base), "{class}");
        }
    }

    #[test]
    fn variants_keep_declaration_order() {
        let mut design = TailwindDesignSystem::default();
        design.add_variant("theme-midnight");
        design.add_variant("pointer-fine");
        design.add_variant("theme-midnight");
        assert_eq!(design.variant("theme-midnight"), Some(0));
        assert_eq!(design.variant("pointer-fine"), Some(1));
    }
}
