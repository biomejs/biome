use biome_css_syntax::keywords::{
    A_NPLUS_BNOTATION_PSEUDO_CLASSES, A_NPLUS_BOF_SNOTATION_PSEUDO_CLASSES,
    AT_RULE_PAGE_PSEUDO_CLASSES, CSS_MODULE_PSEUDO_CLASSES, HTML_TAGS, KNOWN_CHROME_PROPERTIES,
    KNOWN_EDGE_PROPERTIES, KNOWN_EXPLORER_PROPERTIES, KNOWN_FIREFOX_PROPERTIES, KNOWN_PROPERTIES,
    KNOWN_SAFARI_PROPERTIES, KNOWN_SAMSUNG_INTERNET_PROPERTIES, KNOWN_US_BROWSER_PROPERTIES,
    LEVEL_ONE_AND_TWO_PSEUDO_ELEMENTS, LINGUISTIC_PSEUDO_CLASSES,
    LOGICAL_COMBINATIONS_PSEUDO_CLASSES, LONGHAND_SUB_PROPERTIES_OF_SHORTHAND_PROPERTIES,
    MATH_ML_TAGS, MEDIA_FEATURE_NAMES, OTHER_PSEUDO_CLASSES, OTHER_PSEUDO_ELEMENTS,
    RESET_TO_INITIAL_PROPERTIES_BY_BORDER, RESET_TO_INITIAL_PROPERTIES_BY_FONT,
    RESOURCE_STATE_PSEUDO_CLASSES, SHADOW_TREE_PSEUDO_ELEMENTS, SHORTHAND_PROPERTIES, SVG_TAGS,
    VENDOR_PREFIXES, VENDOR_SPECIFIC_PSEUDO_ELEMENTS,
};
use biome_css_syntax::{
    CssDeclarationOrRuleList, CssDeclarationWithSemicolon, CssFunction, CssSyntaxKind,
    CssSyntaxNode, CssSyntaxToken, ScssFunctionAtRule, ScssNestingDeclaration,
};
use biome_rowan::{AstNode, declare_node_union};
use biome_string_case::{StrLikeExtension, StrOnlyExtension};
use std::cmp::Ordering;
use std::iter::successors;

pub fn is_css_variable(value: &str) -> bool {
    value.to_ascii_lowercase_cow().starts_with("var(")
}

/// Check if the value is a double-dashed custom function.
pub fn is_custom_function(value: &str) -> bool {
    value.starts_with("--")
}

// Returns the vendor prefix extracted from an input string.
pub fn vender_prefix(prop: &str) -> &'static str {
    for prefix in VENDOR_PREFIXES.iter() {
        if prop.starts_with(prefix) {
            return prefix;
        }
    }
    ""
}

/// Returns `prop` without its vendor prefix, matching the prefix case-insensitively for ASCII
/// letters.
pub fn strip_vendor_prefix_ignore_ascii_case(prop: &str) -> &str {
    VENDOR_PREFIXES
        .iter()
        .find_map(|prefix| {
            let head = prop.get(..prefix.len())?;
            head.eq_ignore_ascii_case(prefix)
                .then(|| &prop[prefix.len()..])
        })
        .unwrap_or(prop)
}

pub fn is_pseudo_elements(prop: &str) -> bool {
    LEVEL_ONE_AND_TWO_PSEUDO_ELEMENTS
        .binary_search(&prop)
        .is_ok()
        || VENDOR_SPECIFIC_PSEUDO_ELEMENTS.binary_search(&prop).is_ok()
        || SHADOW_TREE_PSEUDO_ELEMENTS.binary_search(&prop).is_ok()
        || OTHER_PSEUDO_ELEMENTS.binary_search(&prop).is_ok()
}

/// Check if the input string is custom selector
/// See https://drafts.csswg.org/css-extensions/#custom-selectors for more details
pub fn is_custom_selector(prop: &str) -> bool {
    prop.starts_with("--")
}

pub fn is_page_pseudo_class(prop: &str) -> bool {
    AT_RULE_PAGE_PSEUDO_CLASSES.binary_search(&prop).is_ok()
}

pub fn is_known_pseudo_class(prop: &str) -> bool {
    LEVEL_ONE_AND_TWO_PSEUDO_ELEMENTS
        .binary_search(&prop)
        .is_ok()
        || A_NPLUS_BNOTATION_PSEUDO_CLASSES
            .binary_search(&prop)
            .is_ok()
        || A_NPLUS_BOF_SNOTATION_PSEUDO_CLASSES
            .binary_search(&prop)
            .is_ok()
        || LINGUISTIC_PSEUDO_CLASSES.binary_search(&prop).is_ok()
        || LOGICAL_COMBINATIONS_PSEUDO_CLASSES
            .binary_search(&prop)
            .is_ok()
        || RESOURCE_STATE_PSEUDO_CLASSES.binary_search(&prop).is_ok()
        || OTHER_PSEUDO_CLASSES.binary_search(&prop).is_ok()
}

pub fn is_known_properties(prop: &str) -> bool {
    KNOWN_PROPERTIES.binary_search(&prop).is_ok()
        || KNOWN_CHROME_PROPERTIES.binary_search(&prop).is_ok()
        || KNOWN_EDGE_PROPERTIES.binary_search(&prop).is_ok()
        || KNOWN_EXPLORER_PROPERTIES.binary_search(&prop).is_ok()
        || KNOWN_FIREFOX_PROPERTIES.binary_search(&prop).is_ok()
        || KNOWN_SAFARI_PROPERTIES.binary_search(&prop).is_ok()
        || KNOWN_SAMSUNG_INTERNET_PROPERTIES
            .binary_search(&prop)
            .is_ok()
        || KNOWN_US_BROWSER_PROPERTIES.binary_search(&prop).is_ok()
}

pub fn vendor_prefixed(props: &str) -> bool {
    props.starts_with("-webkit-")
        || props.starts_with("-moz-")
        || props.starts_with("-ms-")
        || props.starts_with("-o-")
}

/// Check if the input string is a media feature name.
pub fn is_media_feature_name(prop: &str) -> bool {
    if MEDIA_FEATURE_NAMES
        .binary_search_by(|item| item.cmp_ignore_ascii_case(prop))
        .is_ok()
    {
        return true;
    }
    let has_vendor_prefix = strip_vendor_prefix_ignore_ascii_case(prop).len() != prop.len();
    has_vendor_prefix
        && MEDIA_FEATURE_NAMES.iter().any(|feature_name| {
            prop.len() >= feature_name.len()
                && prop.as_bytes()[prop.len() - feature_name.len()..]
                    .eq_ignore_ascii_case(feature_name.as_bytes())
        })
}

pub fn get_longhand_sub_properties(shorthand_property: &str) -> &'static [&'static str] {
    if let Ok(index) = SHORTHAND_PROPERTIES.binary_search(&shorthand_property) {
        return LONGHAND_SUB_PROPERTIES_OF_SHORTHAND_PROPERTIES[index];
    }

    &[]
}

pub fn get_reset_to_initial_properties(shorthand_property: &str) -> &'static [&'static str] {
    match shorthand_property {
        "border" => &RESET_TO_INITIAL_PROPERTIES_BY_BORDER,
        "font" => &RESET_TO_INITIAL_PROPERTIES_BY_FONT,
        _ => &[],
    }
}

fn is_custom_element(prop: &str) -> bool {
    prop.contains('-') && prop.eq(prop.to_lowercase_cow().as_ref())
}

/// Check if the input string is a known type selector.
pub fn is_known_type_selector(prop: &str) -> bool {
    HTML_TAGS
        .binary_search_by(|item| item.cmp_ignore_ascii_case(prop))
        .is_ok()
        || SVG_TAGS.binary_search(&prop).is_ok()
        || MATH_ML_TAGS
            .binary_search_by(|item| item.cmp_ignore_ascii_case(prop))
            .is_ok()
        || is_custom_element(prop)
}

/// Check if the input string is a CSS module pseudo-class.
///
/// CSS modules support special pseudo-classes like `:global` and `:local` for
/// scoping control.
/// These are only valid when CSS modules are enabled.
///
/// See https://github.com/css-modules/css-modules for more details.
pub fn is_css_module_pseudo_class(prop: &str) -> bool {
    CSS_MODULE_PSEUDO_CLASSES.binary_search(&prop).is_ok()
}

declare_node_union! {
    /// A statement that sets a property: either a declaration, such as
    /// `transition: all 1s;`, or an SCSS group of nested properties, such as
    /// `transition: { duration: 1s; }`.
    ///
    /// Declarations in a condition, such as `@supports (transition: all 1s)`,
    /// aren't statements. They only test for browser support.
    pub AnyPropertyStatement = CssDeclarationWithSemicolon | ScssNestingDeclaration
}

impl AnyPropertyStatement {
    /// Returns the token of the property name, or `None` if the name isn't a
    /// plain identifier.
    pub fn name(&self) -> Option<CssSyntaxToken> {
        let name = match self {
            Self::CssDeclarationWithSemicolon(statement) => statement
                .declaration()
                .ok()?
                .property()
                .ok()?
                .as_css_generic_property()?
                .name(),
            Self::ScssNestingDeclaration(group) => group.name(),
        };
        name.ok()?.declaration().ok()
    }

    /// Returns the SCSS group of nested properties whose block contains this
    /// statement.
    ///
    /// Sass emits the properties in an `@if`, `@else`, `@each`, `@for`,
    /// `@while`, or `@include` block as part of the group around it, so those
    /// blocks are looked through. Returns `None` if the statement isn't in a
    /// group, or if a nested rule or any other at-rule, such as `@media`, is
    /// between them.
    pub fn group(&self) -> Option<Self> {
        Self::from_contained_list(&CssDeclarationOrRuleList::cast(self.syntax().parent()?)?)
    }

    /// Returns the SCSS group of nested properties whose block contains
    /// `list`, looking through the same blocks as [Self::group].
    pub fn from_contained_list(list: &CssDeclarationOrRuleList) -> Option<Self> {
        list.syntax()
            .ancestors()
            .find(|ancestor| {
                !matches!(
                    ancestor.kind(),
                    CssSyntaxKind::CSS_DECLARATION_OR_RULE_LIST
                        | CssSyntaxKind::CSS_DECLARATION_OR_RULE_BLOCK
                        | CssSyntaxKind::CSS_AT_RULE
                        | CssSyntaxKind::SCSS_IF_AT_RULE
                        | CssSyntaxKind::SCSS_ELSE_CLAUSE
                        | CssSyntaxKind::SCSS_EACH_AT_RULE
                        | CssSyntaxKind::SCSS_FOR_AT_RULE
                        | CssSyntaxKind::SCSS_WHILE_AT_RULE
                        | CssSyntaxKind::SCSS_INCLUDE_AT_RULE
                )
            })
            .and_then(ScssNestingDeclaration::cast)
            .map(Self::from)
    }
}

/// Whether the value of `declaration` calls Tailwind's `--value()` or `--modifier()`.
///
/// In a `@utility`, Tailwind leaves out a declaration whose `--value()` or `--modifier()` doesn't
/// resolve, so repeating a property with these calls is how a utility lists fallbacks.
pub fn is_tailwind_utility_fallback(declaration: &CssDeclarationWithSemicolon) -> bool {
    calls_tailwind_value_fn(declaration.syntax())
}

/// Whether `node` contains a call to Tailwind's `--value()` or `--modifier()`.
pub fn calls_tailwind_value_fn(node: &CssSyntaxNode) -> bool {
    node.descendants()
        .filter_map(CssFunction::cast)
        .filter_map(|function| {
            function
                .name()
                .ok()?
                .as_css_identifier()?
                .value_token()
                .ok()
        })
        .any(|name| matches!(name.text_trimmed(), "--value" | "--modifier"))
}

/// Returns the name Sass emits for the property `name` nested in `group`.
///
/// Sass joins the name of a nested property to the names of the groups
/// around it, so `left-radius` in `border: { top: { left-radius: 1px; } }` sets
/// `border-top-left-radius`. Returns `None` if the name of a group isn't a
/// plain identifier, such as an interpolated `#{$side}`.
pub fn nested_property_name(name: &str, group: AnyPropertyStatement) -> Option<String> {
    let mut full_name = String::from(name);
    for group in successors(Some(group), AnyPropertyStatement::group) {
        let group_name = group.name()?;
        full_name.insert(0, '-');
        full_name.insert_str(0, group_name.text_trimmed());
    }
    Some(full_name)
}

const SCSS_BUILT_IN_FUNCTIONS: &[&str] = &[
    "abs",
    "adjust-color",
    "adjust-hue",
    "alpha",
    "append",
    "blue",
    "call",
    "ceil",
    "change-color",
    "color",
    "comparable",
    "complement",
    "content-exists",
    "darken",
    "desaturate",
    "fade-in",
    "fade-out",
    "feature-exists",
    "floor",
    "function-exists",
    "get-function",
    "global-variable-exists",
    "grayscale",
    "green",
    "hsl",
    "hsla",
    "hue",
    "hwb",
    "ie-hex-str",
    "if",
    "index",
    "inspect",
    "invert",
    "is-bracketed",
    "is-superselector",
    "join",
    "keywords",
    "lab",
    "lch",
    "length",
    "lighten",
    "lightness",
    "list-separator",
    "map-get",
    "map-has-key",
    "map-keys",
    "map-merge",
    "map-remove",
    "map-values",
    "max",
    "min",
    "mix",
    "mixin-exists",
    "nth",
    "oklab",
    "oklch",
    "opacify",
    "opacity",
    "percentage",
    "quote",
    "random",
    "red",
    "rgb",
    "rgba",
    "round",
    "saturate",
    "saturation",
    "scale-color",
    "selector-append",
    "selector-extend",
    "selector-nest",
    "selector-parse",
    "selector-replace",
    "selector-unify",
    "set-nth",
    "simple-selectors",
    "str-index",
    "str-insert",
    "str-length",
    "str-slice",
    "to-lower-case",
    "to-upper-case",
    "transparentize",
    "type-of",
    "unique-id",
    "unit",
    "unitless",
    "unquote",
    "variable-exists",
    "zip",
];

/// Whether `name` is a global Sass built-in function, such as `darken` or `map-get`. Sass treats
/// `-` and `_` in function names as the same character.
///
/// The list includes built-ins that share their name with a CSS function, such as `rgb` and
/// `max`.
pub fn is_scss_built_in_function(name: &str) -> bool {
    SCSS_BUILT_IN_FUNCTIONS
        .binary_search_by(|built_in| compare_scss_function_names(built_in, name))
        .is_ok()
}

/// Returns the name tokens of every `@function` under `root`, in source order.
///
/// Functions loaded from other files with `@use` or `@import` aren't included.
pub fn scss_function_declarations(root: &CssSyntaxNode) -> impl Iterator<Item = CssSyntaxToken> {
    root.descendants()
        .filter_map(ScssFunctionAtRule::cast)
        .filter_map(|function| function.name().ok()?.value_token().ok())
}

fn compare_scss_function_names(left: &str, right: &str) -> Ordering {
    left.bytes()
        .map(normalize_scss_function_name_byte)
        .cmp(right.bytes().map(normalize_scss_function_name_byte))
}

fn normalize_scss_function_name_byte(byte: u8) -> u8 {
    if byte == b'_' { b'-' } else { byte }
}

/// Whether two Sass function or mixin names refer to the same member. Sass treats `-` and `_` in
/// these names as the same character.
pub fn scss_function_names_equal(left: &str, right: &str) -> bool {
    compare_scss_function_names(left, right) == Ordering::Equal
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scss_built_in_functions_are_sorted() {
        for pair in SCSS_BUILT_IN_FUNCTIONS.windows(2) {
            assert_eq!(
                compare_scss_function_names(pair[0], pair[1]),
                Ordering::Less,
                "{} should sort before {}",
                pair[0],
                pair[1]
            );
        }
    }
}
