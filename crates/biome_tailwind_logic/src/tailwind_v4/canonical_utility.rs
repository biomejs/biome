//! Finds the canonical form of a utility written with an arbitrary value or as
//! an arbitrary property, such as `rounded-lg` for `rounded-[var(--radius-lg)]`
//! or `flex` for `[display:flex]`.
//!
//! The forms come from the generated preset, which checks each against the
//! CSS Tailwind generates. At run time, the class the form suggests is parsed
//! and resolved again, and it must take the theme key or bare value the form
//! expects, with the placement of the original class.

use biome_rowan::{AstNode, AstNodeList, AstSeparatedList, Direction, NodeCache};
use biome_tailwind_factory::make;
use biome_tailwind_parser::parse_tailwind_with_options;
use biome_tailwind_syntax::{
    AnyCssFunction, AnyCssGenericComponentValue, AnyCssValue, AnyTwCandidate, AnyTwFullCandidate,
    AnyTwModifier, AnyTwValue, CssGenericComponentValueList, TailwindSyntaxKind,
    TailwindSyntaxNode, TailwindSyntaxToken, TwArbitraryCandidate, TwFullCandidate,
    TwFunctionalCandidate,
};

use super::candidate::{
    arbitrary_type_hint, joined_static_entry, match_arbitrary_branch, match_named_branch,
    utility_branches,
};
use super::candidate_properties::variable_signature;
use super::design_system::{TailwindDesignSystem, theme_key};
use super::tailwind_preset_v4::{
    BARE_UNIT_UTILITIES, BARE_VALUE_UTILITIES, PROPERTY_UTILITIES, SPACING_UTILITIES,
    STATIC_DECLARATIONS, STATIC_VALUES, THEME_VALUE_UTILITIES,
};
use super::tailwind_preset_v4_types::{
    ArbitraryBranch, ModifierKind, NamedBranch, NamedValueType, TailwindVersion, ThemeNamespace,
};

/// The canonical form of a utility.
#[derive(Clone, Debug)]
pub(crate) struct UtilityRewrite {
    /// The utility in its canonical form, with the modifier of the original.
    pub(crate) candidate: AnyTwCandidate,
    pub(crate) kind: UtilityRewriteKind,
}

/// How the CSS of the canonical form of a utility compares to that of the
/// original class.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum UtilityRewriteKind {
    /// The CSS is the same, as for `rounded-(--radius-lg)` and `rounded-lg`.
    SameCss,
    /// The canonical form reads a theme variable that holds the value of the
    /// original class, as `rounded-lg` reads `--radius-lg` for
    /// `rounded-[0.5rem]`. The CSS differs where the variable is set to
    /// another value.
    ThemeValue,
    /// As [Self::ThemeValue], when the values only match at the configured
    /// root font size, as `w-4` with `1rem` for `w-[16px]`.
    RootFontSize,
    /// The original class reads a theme variable that the stylesheet declares
    /// in `@theme inline` or `@theme reference`, as `bg-(--color-primary)` does,
    /// and the canonical form writes the variable's value or a fallback
    /// instead.
    InlineVariable,
}

/// What the canonical form of a utility depends on, apart from the class.
#[derive(Clone, Copy, Debug)]
pub struct CanonicalContext<'a> {
    pub design: &'a TailwindDesignSystem,
    /// The size of `1rem` in pixels, used to compare `px` and `rem` values, or
    /// `0` to never compare them.
    pub root_font_size: f64,
    /// The oldest release the project can install. A form that an older
    /// release doesn't have isn't suggested.
    pub oldest_version: TailwindVersion,
}

impl CanonicalContext<'_> {
    fn allows(&self, since: TailwindVersion) -> bool {
        since <= self.oldest_version
    }
}

/// Returns the canonical form of `candidate` when it's a functional utility
/// with an arbitrary value or a CSS variable, or an arbitrary property.
pub(crate) fn canonical_utility(
    candidate: &TwFullCandidate,
    context: &CanonicalContext,
) -> Option<UtilityRewrite> {
    if candidate.negative_token().is_some()
        || candidate.legacy_important_token().is_some() && candidate.excl_token().is_some()
    {
        return None;
    }
    match candidate.candidate().ok()? {
        AnyTwCandidate::TwFunctionalCandidate(functional) => {
            functional_rewrite(&functional, context)
        }
        AnyTwCandidate::TwArbitraryCandidate(arbitrary) => {
            arbitrary_property_rewrite(&arbitrary, context)
        }
        _ => None,
    }
}

/// The named value a functional utility can take in place of its arbitrary
/// value, and the branch that must take it.
struct NamedForm {
    /// The value, or the whole name of a static utility.
    value: String,
    target: Target,
    kind: UtilityRewriteKind,
}

#[derive(Clone, Copy)]
enum Target {
    Theme(ThemeNamespace),
    Spacing,
    Bare(NamedValueType),
    /// A bare number that the utility adds a unit to, as `border-2` does.
    Unit,
    /// A static utility, as `w-full` is for `w-[100%]`.
    Static,
}

fn functional_rewrite(
    functional: &TwFunctionalCandidate,
    context: &CanonicalContext,
) -> Option<UtilityRewrite> {
    let design = context.design;
    let base = functional.base_token().ok()?;
    let root = base.text_trimmed();
    if design.is_functional_root(root) {
        return None;
    }
    let (_, arbitrary_branches) = utility_branches(root, false)?;
    let value = functional.value().ok()?;
    let modifier = functional.modifier();
    let (written, original) = match &value {
        AnyTwValue::TwArbitraryValue(arbitrary) => {
            // A type hint is checked on its own: see `redundant_type_hint`.
            if arbitrary_type_hint(arbitrary).is_some() {
                return None;
            }
            let list = arbitrary.value();
            let written = WrittenValue::new(&list)?;
            // `useTailwindVariablesShorthand` writes `rounded-[var(--x)]` as
            // `rounded-(--x)`, whose form is then checked.
            if matches!(written, WrittenValue::Variable(_))
                || written.is_variable() && variable_signature(root, false).is_some()
            {
                return None;
            }
            let branch =
                match_arbitrary_branch(arbitrary_branches, &list, modifier.as_ref(), design)?;
            (written, branch)
        }
        AnyTwValue::TwCssVariableValue(variable) => {
            if variable.type_hint().is_some() || variable_signature(root, false).is_some() {
                return None;
            }
            let name = decoded_text(variable.value().syntax())?;
            // `bg-(--brand)` is `bg-[var(--brand)]`, which only the fallback
            // branch takes.
            let branch = arbitrary_branches
                .iter()
                .find(|branch| matches!(branch, ArbitraryBranch::Fallback(..)))?;
            (WrittenValue::Variable(name), *branch)
        }
        _ => return None,
    };
    let (original_modifier, original_signature, original_count) = match original {
        ArbitraryBranch::Typed(_, modifier, signature, count)
        | ArbitraryBranch::Fallback(modifier, signature, count) => (modifier, signature, count),
    };
    named_forms(root, &written, modifier.is_some(), context)
        .into_iter()
        .find_map(|form| {
            let candidate = match form.target {
                Target::Static => {
                    if design.utility(&form.value).is_some() {
                        return None;
                    }
                    parse_candidate(&form.value, design)?.candidate().ok()?
                }
                target => AnyTwCandidate::from(resolve_named_form(
                    root,
                    &form.value,
                    modifier.as_ref(),
                    target,
                    (original_modifier, original_signature, original_count),
                    design,
                )?),
            };
            Some(UtilityRewrite {
                candidate,
                kind: form.kind,
            })
        })
}

/// Returns the named forms of the value of a functional utility, in the order
/// they are tried. Forms that generate the same CSS come first, then the theme
/// key whose value matches, then the spacing scale. A value that matches
/// several theme keys has no form, so neither is suggested.
///
/// A static utility takes no modifier, so `has_modifier` rules it out.
fn named_forms(
    root: &str,
    written: &WrittenValue,
    has_modifier: bool,
    context: &CanonicalContext,
) -> Vec<NamedForm> {
    let design = context.design;
    let root_font_size = context.root_font_size;
    let theme_forms = THEME_VALUE_UTILITIES.get(root).copied().unwrap_or_default();
    let spacing = SPACING_UTILITIES
        .get(root)
        .is_some_and(|since| context.allows(*since));
    let mut forms = Vec::new();
    match written {
        WrittenValue::Variable(name) => {
            if let Some((namespace, key)) = theme_key(name)
                && theme_forms.iter().any(|form| {
                    form.namespace == namespace
                        && form.variable.is_some_and(|since| context.allows(since))
                })
                && takes_key(context, namespace, key)
            {
                forms.push(NamedForm {
                    value: key.to_string(),
                    target: Target::Theme(namespace),
                    // A utility doesn't read an inline variable.
                    kind: if design.is_inline_theme_variable(name) {
                        UtilityRewriteKind::InlineVariable
                    } else {
                        UtilityRewriteKind::SameCss
                    },
                });
            }
        }
        WrittenValue::ThemeFunction(name) => {
            if let Some((namespace, key)) = theme_key(name)
                && theme_forms.iter().any(|form| {
                    form.namespace == namespace
                        && form.value.is_some_and(|since| context.allows(since))
                })
                && takes_key(context, namespace, key)
            {
                forms.push(NamedForm {
                    value: key.to_string(),
                    target: Target::Theme(namespace),
                    kind: UtilityRewriteKind::ThemeValue,
                });
            }
        }
        WrittenValue::SpacingMultiple(multiple) => {
            // A bare multiple generates nothing without `--spacing`.
            if spacing && design.spacing().is_some() {
                forms.push(NamedForm {
                    value: multiple.clone(),
                    target: Target::Spacing,
                    kind: if design.is_inline_theme_variable("--spacing") {
                        UtilityRewriteKind::InlineVariable
                    } else {
                        UtilityRewriteKind::SameCss
                    },
                });
            }
        }
        WrittenValue::Literal {
            decoded,
            normalized,
            bare,
        } => {
            if !has_modifier
                && let Some((name, since)) = STATIC_VALUES.get(format!("{root}:{decoded}").as_str())
                && context.allows(*since)
            {
                forms.push(NamedForm {
                    value: name.to_string(),
                    target: Target::Static,
                    kind: UtilityRewriteKind::SameCss,
                });
            }
            if let Some(value_type) = bare
                && BARE_VALUE_UTILITIES.get(root).is_some_and(|types| {
                    types
                        .iter()
                        .any(|(typed, since)| typed == value_type && context.allows(*since))
                })
            {
                forms.push(NamedForm {
                    value: decoded.clone(),
                    target: Target::Bare(*value_type),
                    kind: UtilityRewriteKind::SameCss,
                });
            }
            if let Some((unit, since)) = BARE_UNIT_UTILITIES.get(root)
                && context.allows(*since)
                && let Some(number) = decoded.strip_suffix(unit)
                && number
                    .bytes()
                    .all(|byte| byte.is_ascii_digit() || byte == b'.')
            {
                forms.push(NamedForm {
                    value: number.to_string(),
                    target: Target::Unit,
                    kind: UtilityRewriteKind::SameCss,
                });
            }
            // Every key that holds the value counts, whatever the release, so
            // that a key isn't suggested when a newer release adds another.
            let newest = CanonicalContext {
                oldest_version: TailwindVersion::NEWEST,
                ..*context
            };
            let mut theme_matches = Vec::new();
            let mut allowed = true;
            for form in theme_forms.iter() {
                let Some(form_since) = form.value else {
                    continue;
                };
                for (key, value, since) in design.theme_entries(form.namespace) {
                    if let Some(kind) = theme_value_matches(value, normalized, root_font_size)
                        && takes_key(&newest, form.namespace, key)
                    {
                        allowed = context.allows(form_since)
                            && context.allows(since)
                            && takes_key(context, form.namespace, key);
                        theme_matches.push(NamedForm {
                            value: key.to_string(),
                            target: Target::Theme(form.namespace),
                            kind,
                        });
                    }
                }
            }
            // The value is a theme value, so it isn't suggested as a spacing
            // multiple either.
            if theme_matches.len() == 1 && !allowed {
                return forms;
            }
            if theme_matches.len() == 1 {
                forms.append(&mut theme_matches);
            } else if theme_matches.is_empty()
                && spacing
                && let Some((multiple, kind)) = spacing_multiple(normalized, design, root_font_size)
            {
                forms.push(NamedForm {
                    value: multiple,
                    target: Target::Spacing,
                    kind,
                });
            }
        }
    }
    forms
}

/// Whether a utility that takes keys of `namespace` sets only the value of
/// `key`, which a key paired with another value, such as
/// `--text-lg--line-height`, doesn't, and whether the oldest release has the
/// key. A key the stylesheet also defines in a namespace outside the known
/// ones is ruled out, as Tailwind can read that namespace first.
fn takes_key(context: &CanonicalContext, namespace: ThemeNamespace, key: &str) -> bool {
    context
        .design
        .theme_key_since(namespace, key)
        .is_some_and(|since| context.allows(since))
        && !context.design.has_companion(namespace, key)
        && !context.design.has_unknown_namespace_key(key)
}

/// Parses `root-value` as Tailwind reads it, adds `modifier`, and returns the
/// utility when Tailwind resolves it with `target`, the modifier kind, and the
/// placement of `original`. A static utility of that name would take
/// precedence, so it makes the form invalid.
fn resolve_named_form(
    root: &str,
    value: &str,
    modifier: Option<&AnyTwModifier>,
    target: Target,
    original: (ModifierKind, u16, u8),
    design: &TailwindDesignSystem,
) -> Option<TwFunctionalCandidate> {
    let name = format!("{root}-{value}");
    if joined_static_entry(root, value).is_some() || design.utility(&name).is_some() {
        return None;
    }
    let AnyTwCandidate::TwFunctionalCandidate(functional) =
        parse_candidate(&name, design)?.candidate().ok()?
    else {
        return None;
    };
    if functional.base_token().ok()?.text_trimmed() != root {
        return None;
    }
    // A ratio such as `4/3` reads as a value and a modifier.
    let functional = match (functional.modifier(), modifier) {
        (Some(_), Some(_)) => return None,
        (None, Some(modifier)) => make::tw_functional_candidate(
            functional.base_token().ok()?,
            functional.minus_token().ok()?,
            functional.value().ok()?,
        )
        .with_modifier(modifier.clone())
        .build(),
        _ => functional,
    };
    let (named_branches, _) = utility_branches(root, false)?;
    let branch = match_named_branch(
        named_branches,
        &functional.value().ok()?,
        functional.modifier().as_ref(),
        design,
    )?;
    let placement =
        match (branch, target) {
            (
                NamedBranch::Theme(namespace, modifier, signature, count),
                Target::Theme(expected),
            ) if namespace == expected => (modifier, signature, count),
            (
                NamedBranch::Typed(NamedValueType::Multiplier, modifier, signature, count),
                Target::Spacing,
            ) => (modifier, signature, count),
            (
                NamedBranch::Typed(value_type, modifier, signature, count),
                Target::Bare(expected),
            ) if value_type == expected => (modifier, signature, count),
            (
                NamedBranch::Typed(
                    NamedValueType::Integer | NamedValueType::Multiplier,
                    modifier,
                    signature,
                    count,
                ),
                Target::Unit,
            ) => (modifier, signature, count),
            _ => return None,
        };
    (placement == original).then_some(functional)
}

/// Parses `text` as the single candidate Tailwind reads it as.
fn parse_candidate(text: &str, design: &TailwindDesignSystem) -> Option<TwFullCandidate> {
    let parse =
        parse_tailwind_with_options(text, &mut NodeCache::default(), design.parser_options());
    if parse.has_errors() {
        return None;
    }
    let mut candidates = parse.tree().candidates().iter();
    let Some(Ok(AnyTwFullCandidate::TwFullCandidate(candidate))) = candidates.next() else {
        return None;
    };
    candidates.next().is_none().then_some(candidate)
}

fn token(kind: TailwindSyntaxKind, text: &str) -> TailwindSyntaxToken {
    TailwindSyntaxToken::new_detached(kind, text, [], [])
}

/// Returns the utility that generates the CSS of an arbitrary property, such as
/// `flex` for `[display:flex]` or `w-[10px]` for `[width:10px]`, in its
/// canonical form.
fn arbitrary_property_rewrite(
    arbitrary: &TwArbitraryCandidate,
    context: &CanonicalContext,
) -> Option<UtilityRewrite> {
    let design = context.design;
    if arbitrary.modifier().is_some() {
        return None;
    }
    let property = arbitrary.property_token().ok()?;
    let property = property.text_trimmed();
    let list = arbitrary.value();
    let decoded = decoded_text(list.syntax())?;
    if let Some((name, since)) = STATIC_DECLARATIONS.get(format!("{property}:{decoded}").as_str())
        && context.allows(*since)
        && design.utility(name).is_none()
    {
        return Some(UtilityRewrite {
            candidate: parse_candidate(name, design)?.candidate().ok()?,
            kind: UtilityRewriteKind::SameCss,
        });
    }
    let is_variable = decoded.contains("var(");
    let mut roots = PROPERTY_UTILITIES
        .get(property)?
        .iter()
        .filter(|(root, signature, since)| {
            context.allows(*since)
                && !design.is_functional_root(root)
                && !(is_variable && variable_signature(root, false).is_some())
                && utility_branches(root, false).is_some_and(|(_, branches)| {
                    matches!(
                        match_arbitrary_branch(branches, &list, None, design),
                        Some(ArbitraryBranch::Typed(_, _, found, 1) | ArbitraryBranch::Fallback(_, found, 1))
                            if found == *signature
                    )
                })
        })
        .map(|(root, ..)| *root);
    let root = roots.next()?;
    if roots.any(|other| other != root) {
        return None;
    }
    // `w-(--x)` is `w-[var(--x)]`.
    let value = if function_argument(&normalize(&decoded), "var(").is_some() {
        let Some(AnyCssGenericComponentValue::AnyCssValue(AnyCssValue::AnyCssFunction(
            AnyCssFunction::CssFunction(function),
        ))) = list.iter().next()
        else {
            return None;
        };
        AnyTwValue::from(
            make::tw_css_variable_value(
                token(TailwindSyntaxKind::L_PAREN, "("),
                function.parameters(),
                token(TailwindSyntaxKind::R_PAREN, ")"),
            )
            .build(),
        )
    } else {
        AnyTwValue::from(make::tw_arbitrary_value(
            token(TailwindSyntaxKind::L_BRACKET, "["),
            list,
            token(TailwindSyntaxKind::R_BRACKET, "]"),
        ))
    };
    let functional = AnyTwCandidate::from(
        make::tw_functional_candidate(
            token(TailwindSyntaxKind::TW_BASE, root),
            token(TailwindSyntaxKind::DASH, "-"),
            value,
        )
        .build(),
    );
    let full = make::tw_full_candidate(make::tw_variant_list([], []), functional.clone()).build();
    Some(canonical_utility(&full, context).unwrap_or(UtilityRewrite {
        candidate: functional,
        kind: UtilityRewriteKind::SameCss,
    }))
}

/// An arbitrary value, sorted by the forms it can take.
enum WrittenValue {
    /// `var(--name)`, or the CSS variable `(--name)`. Holds the name.
    Variable(String),
    /// `theme(--name)`. Holds the name.
    ThemeFunction(String),
    /// `calc(var(--spacing) * N)`. Holds `N`.
    SpacingMultiple(String),
    Literal {
        /// The text of the value, with a space where Tailwind reads one.
        decoded: String,
        /// See [normalize].
        normalized: String,
        /// The bare value type of a single number, percentage, or ratio.
        bare: Option<NamedValueType>,
    },
}

impl WrittenValue {
    fn new(list: &CssGenericComponentValueList) -> Option<Self> {
        let decoded = decoded_text(list.syntax())?;
        let normalized = normalize(&decoded);
        if let Some(name) = function_argument(&normalized, "var(") {
            return Some(Self::Variable(name.to_string()));
        }
        if let Some(name) = function_argument(&normalized, "theme(") {
            return Some(Self::ThemeFunction(name.to_string()));
        }
        if let Some(multiple) = normalized
            .strip_prefix("calc(var(--spacing)*")
            .and_then(|rest| rest.strip_suffix(')'))
        {
            return Some(Self::SpacingMultiple(multiple.to_string()));
        }
        let mut components = list.iter();
        let bare = match (components.next(), components.next()) {
            (Some(AnyCssGenericComponentValue::AnyCssValue(value)), None) => match value {
                // No utility takes any bare number, only integers and
                // multiples of 0.25.
                AnyCssValue::CssNumber(_) if !decoded.contains('.') => {
                    Some(NamedValueType::Integer)
                }
                AnyCssValue::CssPercentage(_) => Some(NamedValueType::Percentage),
                AnyCssValue::CssRatio(_) => Some(NamedValueType::Ratio),
                _ => None,
            },
            _ => None,
        };
        Some(Self::Literal {
            decoded,
            normalized,
            bare,
        })
    }

    fn is_variable(&self) -> bool {
        match self {
            Self::Variable(_) => true,
            Self::Literal { decoded, .. } => decoded.contains("var("),
            Self::ThemeFunction(_) | Self::SpacingMultiple(_) => false,
        }
    }
}

/// Returns `name` when `text` is `function` followed by a CSS variable name and
/// `)`, as in `var(--brand)`.
fn function_argument<'a>(text: &'a str, function: &str) -> Option<&'a str> {
    let name = text.strip_prefix(function)?.strip_suffix(')')?;
    (name.starts_with("--")
        && name.len() > 2
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-'))
    .then_some(name)
}

/// Returns the text of `node` the way Tailwind reads it: a single space where
/// tokens are separated by whitespace or `_`. Returns `None` when a token holds
/// an `_` or a `\`, which Tailwind reads in ways that aren't modeled.
fn decoded_text(node: &TailwindSyntaxNode) -> Option<String> {
    let mut text = String::new();
    let mut space = false;
    for token in node.descendants_tokens(Direction::Next) {
        let token_text = token.text_trimmed();
        if token_text.contains(['_', '\\']) {
            return None;
        }
        if (space
            || token.has_leading_whitespace_or_newline()
            || !token.leading_trivia().is_empty())
            && !text.is_empty()
        {
            text.push(' ');
        }
        text.push_str(token_text);
        space = !token.trailing_trivia().is_empty();
    }
    Some(text)
}

/// Writes a CSS value so that values that only differ in insignificant
/// whitespace or in the case of hex colors compare equal: whitespace becomes a
/// single space, and goes away next to `,`, `/`, `*`, after `(`, and before
/// `)`.
fn normalize(value: &str) -> String {
    let mut normalized = String::with_capacity(value.len());
    let mut pending_space = false;
    let mut in_hex = false;
    for char in value.trim().chars() {
        if char.is_whitespace() {
            pending_space = true;
            in_hex = false;
            continue;
        }
        let tight_before = matches!(char, ',' | '/' | '*' | ')');
        let tight_after = normalized.ends_with([',', '/', '*', '(']);
        if pending_space && !tight_before && !tight_after && !normalized.is_empty() {
            normalized.push(' ');
        }
        pending_space = false;
        if char == '#' {
            in_hex = true;
            normalized.push(char);
        } else if in_hex && char.is_ascii_hexdigit() {
            normalized.push(char.to_ascii_lowercase());
        } else {
            in_hex = false;
            normalized.push(char);
        }
    }
    normalized
}

/// Whether the theme `value` equals the arbitrary value `normalized`, and how.
/// Single lengths in `px` and `rem` compare by their size at `root_font_size`.
fn theme_value_matches(
    value: &str,
    normalized: &str,
    root_font_size: f64,
) -> Option<UtilityRewriteKind> {
    // Tailwind never inlines a variable set to a CSS-wide keyword, which
    // stands for a value set elsewhere.
    if matches!(
        value.trim(),
        "inherit" | "initial" | "revert" | "revert-layer" | "revert-rule" | "unset"
    ) {
        return None;
    }
    let value = normalize(value);
    if value == normalized {
        return Some(UtilityRewriteKind::ThemeValue);
    }
    let (a, a_unit) = dimension(&value)?;
    let (b, b_unit) = dimension(normalized)?;
    if a_unit == b_unit {
        return approx_eq(a, b).then_some(UtilityRewriteKind::ThemeValue);
    }
    let a = to_px(a, a_unit, root_font_size)?;
    let b = to_px(b, b_unit, root_font_size)?;
    approx_eq(a, b).then_some(UtilityRewriteKind::RootFontSize)
}

/// The largest bare spacing value suggested, in pixels: that of the widest
/// default breakpoint, as Tailwind's own canonicalization limits it.
const MAX_SPACING_PX: f64 = 1536.0;

/// Returns the multiple of `--spacing` that `normalized`, a single length, is,
/// written as a bare value such as `4` or `2.5`. Tailwind takes multiples of
/// 0.25 that aren't negative.
fn spacing_multiple(
    normalized: &str,
    design: &TailwindDesignSystem,
    root_font_size: f64,
) -> Option<(String, UtilityRewriteKind)> {
    let step = normalize(design.spacing()?);
    let (step, step_unit) = dimension(&step)?;
    // Tailwind limits the size of a bare spacing value by the unit of the
    // step, whatever the root font size.
    let max = match step_unit {
        "px" => MAX_SPACING_PX,
        "rem" => MAX_SPACING_PX / 16.0,
        _ => return None,
    };
    if step == 0.0 {
        return None;
    }
    // A zero length needs no unit.
    if normalized == "0" {
        return Some(("0".to_string(), UtilityRewriteKind::ThemeValue));
    }
    let (value, unit) = dimension(normalized)?;
    let (multiple, kind) = if unit == step_unit || value == 0.0 {
        (value / step, UtilityRewriteKind::ThemeValue)
    } else {
        (
            to_px(value, unit, root_font_size)? / to_px(step, step_unit, root_font_size)?,
            UtilityRewriteKind::RootFontSize,
        )
    };
    let quarters = (multiple * 4.0).round();
    if !multiple.is_finite()
        || multiple < 0.0
        || !approx_eq(quarters, multiple * 4.0)
        || multiple * step > max
    {
        return None;
    }
    // Adding `0.0` turns `-0` into `0`.
    Some((format!("{}", quarters / 4.0 + 0.0), kind))
}

/// Splits a single CSS dimension, such as `1.5rem`, into its number and unit.
fn dimension(value: &str) -> Option<(f64, &str)> {
    let split = value.find(|char: char| char.is_ascii_alphabetic() || char == '%')?;
    let (number, unit) = value.split_at(split);
    if unit.is_empty() || !unit.bytes().all(|byte| byte.is_ascii_alphabetic()) {
        return None;
    }
    if !number
        .bytes()
        .all(|byte| byte.is_ascii_digit() || matches!(byte, b'.' | b'-' | b'+'))
    {
        return None;
    }
    Some((number.parse().ok()?, unit))
}

fn to_px(value: f64, unit: &str, root_font_size: f64) -> Option<f64> {
    match unit {
        "px" => Some(value),
        // A root font size of `0` turns the comparison off.
        "rem" if root_font_size > 0.0 => Some(value * root_font_size),
        _ => None,
    }
}

fn approx_eq(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(1.0)
}
