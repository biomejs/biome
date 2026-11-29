//! Finds Tailwind CSS classes that have a shorter form generating the same CSS.
//!
//! Each finding rewrites one part of a class:
//!
//! - the square brackets of a `data-*`, `aria-*`, or `supports-*` variant
//!   value that Tailwind also accepts without them, as in `data-[open]`;
//! - an opacity modifier of a color, written in square brackets or set to
//!   100%, as in `bg-red-500/[50%]` and `bg-red-500/100`;
//! - a type hint that Tailwind would infer anyway, as in `bg-[color:red]`.

use biome_rowan::{AstNode, AstNodeList, AstSeparatedList, BatchMutation, TextRange, TextSize};
use biome_tailwind_factory::make;
use biome_tailwind_syntax::{
    AnyCssGenericComponentValue, AnyCssValue, AnyTwCandidate, AnyTwFullCandidate, AnyTwModifier,
    AnyTwValue, AnyTwVariant, AnyTwVariantSegment, TailwindLanguage, TailwindSyntaxKind,
    TailwindSyntaxToken, TwArbitraryValue, TwArbitraryVariantSegment, TwCandidateList,
    TwFullCandidate, TwModifier, TwRoot, TwVariantExpression, TwVariantSegmentList,
};
use biome_unicode_table::{Dispatch, lookup_byte};
use smallvec::SmallVec;

use crate::tailwind_v4::{
    TailwindDesignSystem, TypeHint, modifies_color_opacity, redundant_type_hint,
};

/// A class that has a shorter form generating the same CSS, and the part of
/// it to rewrite.
#[derive(Clone, Debug)]
pub struct CanonicalClass {
    pub candidate: TwFullCandidate,
    pub form: CanonicalForm,
}

/// How a [CanonicalClass] gets shorter, and the node to rewrite.
#[derive(Clone, Debug)]
pub enum CanonicalForm {
    /// The square brackets of a variant value can go, as in `data-[open]` to
    /// `data-open`. Holds the bracketed segment and the length of the text it
    /// keeps: `open` in `data-[open]`, or `checked` in `aria-[checked="true"]`.
    BareVariantValue(TwArbitraryVariantSegment, TextSize),
    /// An opacity modifier in square brackets has a bare number form, as in
    /// `/[50%]` and `/[0.5]` to `/50`. Holds the modifier and that number.
    BareOpacity(TwModifier, f64),
    /// An opacity modifier of 100% can go, as in `/100` and `/[100%]`.
    FullOpacity(TwModifier),
    /// A type hint can go, as `color:` can in `bg-[color:red]`.
    RedundantTypeHint(TypeHint),
}

impl CanonicalClass {
    /// The range of the class within the class string, including its variants.
    pub fn range(&self) -> TextRange {
        self.candidate.syntax().text_trimmed_range()
    }
}

/// Returns a mutation of the class string that writes `class` in its shorter
/// form.
pub fn auto_fix(class: &CanonicalClass) -> Option<BatchMutation<TailwindLanguage>> {
    let mut mutation = BatchMutation::new(class.candidate.syntax().ancestors().last()?);
    match &class.form {
        CanonicalForm::BareVariantValue(segment, len) => {
            // The bracketed segment is the last one. Its value becomes a
            // segment for each part between dashes, as the parser reads
            // `data-foo-bar`.
            let list = TwVariantSegmentList::cast(segment.syntax().parent()?)?;
            let token = segment.value_token().ok()?;
            let value = token.text_trimmed().get(..usize::from(*len))?;
            let mut segments: Vec<_> = list.iter().collect::<Result<_, _>>().ok()?;
            segments.pop();
            let mut separators: Vec<_> = list.separators().collect::<Result<_, _>>().ok()?;
            for (index, part) in value.split('-').enumerate() {
                if index > 0 {
                    separators.push(dash_token());
                }
                segments.push(AnyTwVariantSegment::from(make::tw_named_variant_segment(
                    TailwindSyntaxToken::new_detached(
                        TailwindSyntaxKind::TW_VARIANT_SEGMENT,
                        part,
                        [],
                        [],
                    ),
                )));
            }
            mutation.replace_node(list, make::tw_variant_segment_list(segments, separators));
        }
        CanonicalForm::BareOpacity(modifier, opacity) => {
            let number = make::tw_number_value(TailwindSyntaxToken::new_detached(
                TailwindSyntaxKind::TW_NUMBER,
                &opacity.to_string(),
                [],
                [],
            ));
            mutation.replace_node(modifier.value().ok()?, AnyTwValue::from(number));
        }
        CanonicalForm::FullOpacity(modifier) => mutation.remove_node(modifier.clone()),
        CanonicalForm::RedundantTypeHint(TypeHint::Variable(hint)) => {
            mutation.remove_node(hint.clone());
        }
        CanonicalForm::RedundantTypeHint(TypeHint::Arbitrary(arbitrary)) => {
            // The hint is the first two components, as `color` and `:` are in
            // `[color:red]`.
            let list = arbitrary.value();
            let rest: Vec<_> = list.iter().skip(2).collect();
            mutation.replace_node(list, make::css_generic_component_value_list(rest));
        }
    }
    Some(mutation)
}

fn dash_token() -> TailwindSyntaxToken {
    TailwindSyntaxToken::new_detached(TailwindSyntaxKind::DASH, "-", [], [])
}

/// Returns `class` in its shorter form.
pub fn canonical_candidate(class: &CanonicalClass) -> Option<TwFullCandidate> {
    let start = class.range().start();
    let root = TwRoot::cast(auto_fix(class)?.commit())?;
    root.candidates()
        .iter()
        .filter_map(|candidate| candidate.ok()?.as_tw_full_candidate().cloned())
        .find(|candidate| candidate.syntax().text_trimmed_range().start() == start)
}

/// Returns the classes in `candidates` that have a shorter form generating the
/// same CSS. A class can appear more than once, once for each part that can
/// be shorter, as in `data-[open]:bg-red-500/[50%]`.
pub fn canonical_classes(
    candidates: &TwCandidateList,
    design: &TailwindDesignSystem,
) -> SmallVec<[CanonicalClass; 1]> {
    let mut classes = SmallVec::new();
    for candidate in candidates.iter().flatten() {
        let AnyTwFullCandidate::TwFullCandidate(candidate) = candidate else {
            continue;
        };
        for variant in candidate.variants().iter().flatten() {
            if let AnyTwVariant::TwVariantExpression(variant) = variant
                && let Some((segment, len)) = bare_variant_value(&variant, design)
            {
                classes.push(CanonicalClass {
                    candidate: candidate.clone(),
                    form: CanonicalForm::BareVariantValue(segment, len),
                });
            }
        }
        if let Some(modifier) = candidate_modifier(&candidate)
            && let Some(form) = opacity_form(&modifier, design)
            && modifies_color_opacity(&candidate, design)
        {
            classes.push(CanonicalClass {
                candidate: candidate.clone(),
                form,
            });
        }
        if let Some(hint) = redundant_type_hint(&candidate, design) {
            classes.push(CanonicalClass {
                candidate,
                form: CanonicalForm::RedundantTypeHint(hint),
            });
        }
    }
    classes
}

/// Returns the bracketed segment of `variant` and the length of the text it
/// keeps, when `variant` is a `data-*`, `aria-*`, or
/// `supports-*` variant that Tailwind also accepts without the brackets.
///
/// The variant can be nested in `group-*`, `peer-*`, `not-*`, `has-*`, and
/// `in-*` variants, as in `group-data-[open]`.
///
/// Returns `None` when the bare form is the name of a variant declared with
/// `@custom-variant`, such as `data-open`, because Tailwind reads that name as
/// the custom variant.
fn bare_variant_value(
    variant: &TwVariantExpression,
    design: &TailwindDesignSystem,
) -> Option<(TwArbitraryVariantSegment, TextSize)> {
    if variant.glued_value().is_some() {
        return None;
    }
    let segments = variant.segments();
    let mut segments = segments.iter().rev();
    let Ok(AnyTwVariantSegment::TwArbitraryVariantSegment(value)) = segments.next()? else {
        return None;
    };
    let Ok(AnyTwVariantSegment::TwNamedVariantSegment(root)) = segments.next()? else {
        return None;
    };
    let mut compounds = SmallVec::<[_; 2]>::new();
    for segment in segments {
        let Ok(AnyTwVariantSegment::TwNamedVariantSegment(segment)) = segment else {
            return None;
        };
        let segment = segment.value_token().ok()?;
        if !COMPOUND_VARIANTS.contains(&segment.text_trimmed()) {
            return None;
        }
        compounds.push(segment);
    }
    let root = root.value_token().ok()?;
    let token = value.value_token().ok()?;
    let text = token.text_trimmed();
    let kept_len = match root.text_trimmed() {
        // `data-[open]` is `[data-open]`, as `data-open` is. A value with an
        // `=` compares the attribute value, which has no bare form.
        "data" | "supports" => is_bare_name(text).then_some(text.len())?,
        // `aria-checked` is `[aria-checked="true"]`.
        "aria" => {
            let (name, value) = text.split_once('=')?;
            (is_bare_name(name) && matches!(value, "true" | "\"true\"" | "'true'"))
                .then_some(name.len())?
        }
        _ => return None,
    };
    if !design.is_default()
        && is_custom_variant(&compounds, root.text_trimmed(), &text[..kept_len], design)
    {
        return None;
    }
    Some((value, TextSize::try_from(kept_len).ok()?))
}

/// Whether the stylesheet declares a variant named like the bare form of a
/// variant, or like any part of it that starts after a compound variant. For
/// `group-data-[open]`, these are `group-data-open` and `data-open`.
/// `compounds` holds the compound variants in reverse order.
fn is_custom_variant(
    compounds: &[TailwindSyntaxToken],
    root: &str,
    value: &str,
    design: &TailwindDesignSystem,
) -> bool {
    let mut name = String::new();
    for compound in compounds.iter().rev() {
        name.push_str(compound.text_trimmed());
        name.push('-');
    }
    let bare_start = name.len();
    name.push_str(root);
    name.push('-');
    name.push_str(value);
    let mut start = 0;
    while start <= bare_start {
        if design.variant(&name[start..]).is_some() {
            return true;
        }
        start += name[start..].find('-').map_or(name.len(), |dash| dash + 1);
    }
    false
}

/// Whether `text` can be written as a bare variant value: it starts with an
/// ASCII letter, and holds only ASCII letters, digits, and `-`. An `_` is left
/// out, because Tailwind reads it as a space between brackets but not
/// outside them.
fn is_bare_name(text: &str) -> bool {
    let mut bytes = text.bytes();
    bytes
        .next()
        .is_some_and(|byte| byte != b'_' && lookup_byte(byte) == Dispatch::IDT)
        && bytes.all(|byte| {
            byte != b'_'
                && matches!(
                    lookup_byte(byte),
                    Dispatch::IDT | Dispatch::DIG | Dispatch::ZER | Dispatch::MIN
                )
        })
}

/// Returns the modifier of `candidate`, such as `/50` in `bg-red-500/50`.
fn candidate_modifier(candidate: &TwFullCandidate) -> Option<TwModifier> {
    let modifier = match candidate.candidate().ok()? {
        AnyTwCandidate::TwFunctionalCandidate(candidate) => candidate.modifier(),
        AnyTwCandidate::TwArbitraryCandidate(candidate) => candidate.modifier(),
        _ => None,
    };
    match modifier? {
        AnyTwModifier::TwModifier(modifier) => Some(modifier),
        AnyTwModifier::TwBogusModifier(_) => None,
    }
}

/// Returns how the opacity `modifier` of a color gets shorter, if it does.
///
/// Tailwind reads a bare number `N` as `N%` and a number `N` in brackets as
/// `N * 100%`, unless the stylesheet defines `--opacity-N`. An opacity of
/// `100%` leaves the color as it is.
fn opacity_form(modifier: &TwModifier, design: &TailwindDesignSystem) -> Option<CanonicalForm> {
    let percentage = match modifier.value().ok()? {
        AnyTwValue::TwNumberValue(number) => {
            let token = number.value_token().ok()?;
            let text = token.text_trimmed();
            return (text == "100" && !design.has_theme_value("--opacity", text))
                .then(|| CanonicalForm::FullOpacity(modifier.clone()));
        }
        AnyTwValue::TwArbitraryValue(arbitrary) => arbitrary_opacity(&arbitrary)?,
        _ => return None,
    };
    if percentage == 100.0 {
        return Some(CanonicalForm::FullOpacity(modifier.clone()));
    }
    // Tailwind only reads bare opacities in steps of 0.25, and rejects `-0`.
    if !(0.0..100.0).contains(&percentage)
        || percentage.is_sign_negative()
        || (percentage * 4.0).fract() != 0.0
    {
        return None;
    }
    // Tailwind looks up a key with a `.` as written, then with each `.` as an
    // `_`, so `/12.5` also reads `--opacity-12_5`.
    let key = percentage.to_string();
    if design.has_theme_value("--opacity", &key)
        || key.contains('.') && design.has_theme_value("--opacity", &key.replace('.', "_"))
    {
        return None;
    }
    Some(CanonicalForm::BareOpacity(modifier.clone(), percentage))
}

/// Returns the opacity, as a percentage, of an arbitrary opacity modifier
/// that holds a single number or percentage, such as `[0.5]` or `[50%]`.
fn arbitrary_opacity(arbitrary: &TwArbitraryValue) -> Option<f64> {
    let mut components = arbitrary.value().iter();
    let AnyCssGenericComponentValue::AnyCssValue(value) = components.next()? else {
        return None;
    };
    if components.next().is_some() {
        return None;
    }
    match value {
        AnyCssValue::CssPercentage(percentage) => {
            percentage.value_token().ok()?.text_trimmed().parse().ok()
        }
        AnyCssValue::CssNumber(number) => {
            let number: f64 = number.value_token().ok()?.text_trimmed().parse().ok()?;
            Some(number * 100.0)
        }
        _ => None,
    }
}

/// The variants that take another variant after a `-`, as `group` does in
/// `group-data-[open]`.
const COMPOUND_VARIANTS: &[&str] = &["group", "has", "in", "not", "peer"];

#[cfg(test)]
mod tests {
    use super::{auto_fix, canonical_classes};
    use crate::tailwind_v4::TailwindDesignSystem;
    use biome_tailwind_parser::parse_tailwind;

    /// Returns the class string with each finding fixed, and checks that the
    /// fixed tree is the one the parser builds for its text.
    fn fixed(class: &str) -> Vec<String> {
        let parse = parse_tailwind(class);
        assert!(!parse.has_errors(), "{class}: {:?}", parse.diagnostics());
        canonical_classes(
            &parse.tree().candidates(),
            TailwindDesignSystem::default_ref(),
        )
        .iter()
        .map(|found| {
            let fixed = auto_fix(found).unwrap().commit();
            let text = fixed.to_string();
            assert_eq!(
                format!("{fixed:#?}"),
                format!("{:#?}", parse_tailwind(&text).syntax()),
                "{class}"
            );
            text
        })
        .collect()
    }

    #[test]
    fn rewrites_classes() {
        for (class, expected) in [
            ("data-[selected]:flex", "data-selected:flex"),
            ("data-[foo-bar2]:flex", "data-foo-bar2:flex"),
            ("supports-[gap]:flex", "supports-gap:flex"),
            ("group-data-[selected]:flex", "group-data-selected:flex"),
            (
                "group-has-data-[selected]:flex",
                "group-has-data-selected:flex",
            ),
            (
                "peer-data-[selected]/menu:flex",
                "peer-data-selected/menu:flex",
            ),
            ("not-supports-[gap]:flex", "not-supports-gap:flex"),
            (
                "max-lg:hover:data-[selected]:flex",
                "max-lg:hover:data-selected:flex",
            ),
            ("aria-[selected=\"true\"]:flex", "aria-selected:flex"),
            ("aria-[selected='true']:flex", "aria-selected:flex"),
            ("aria-[selected=true]:flex", "aria-selected:flex"),
            (
                "group-aria-[selected=\"true\"]:flex",
                "group-aria-selected:flex",
            ),
            ("bg-red-500/[25%]", "bg-red-500/25"),
            ("bg-red-500/[12.5%]", "bg-red-500/12.5"),
            ("bg-red-500/[10.0%]", "bg-red-500/10"),
            ("bg-red-500/[0%]", "bg-red-500/0"),
            ("bg-[#f00]/[0.16]", "bg-[#f00]/16"),
            ("bg-red-500/[.5]", "bg-red-500/50"),
            ("bg-red-500/[100%]", "bg-red-500"),
            ("bg-red-500/[1]", "bg-red-500"),
            ("bg-red-500/100", "bg-red-500"),
            ("bg-current/[50%]", "bg-current/50"),
            ("hover:text-red-500/[50%]!", "hover:text-red-500/50!"),
            ("shadow-red-500/100", "shadow-red-500"),
            ("[color:red]/[50%]", "[color:red]/50"),
            ("[color:var(--brand)]/100", "[color:var(--brand)]"),
            ("bg-[color:#008cc]", "bg-[#008cc]"),
            ("bg-[color:red]", "bg-[red]"),
            ("text-[color:red]", "text-[red]"),
            ("border-[color:rgb(0_0_0)]", "border-[rgb(0_0_0)]"),
            ("bg-[image:url(/a.png)]", "bg-[url(/a.png)]"),
            ("w-[length:10px]", "w-[10px]"),
            ("border-[length:2px]", "border-[2px]"),
            ("bg-(color:--brand)", "bg-(--brand)"),
        ] {
            assert_eq!(fixed(class), [expected], "{class}");
        }
    }

    #[test]
    fn reports_each_part_of_a_class() {
        assert_eq!(
            fixed("data-[a]:aria-[b=true]:bg-red-500/[50%] p-4 bg-[color:red]"),
            [
                "data-a:aria-[b=true]:bg-red-500/[50%] p-4 bg-[color:red]",
                "data-[a]:aria-b:bg-red-500/[50%] p-4 bg-[color:red]",
                "data-[a]:aria-[b=true]:bg-red-500/50 p-4 bg-[color:red]",
                "data-[a]:aria-[b=true]:bg-red-500/[50%] p-4 bg-[red]",
            ]
        );
    }

    #[test]
    fn ignores_canonical_classes() {
        for class in [
            "data-selected:flex",
            "data-[foo=bar]:flex",
            "data-[foo_bar]:flex",
            "data-[_foo]:flex",
            "data-[1]:flex",
            "data-[a.b]:flex",
            "supports-[display:grid]:flex",
            "aria-[selected]:flex",
            "aria-[selected*=\"true\"]:flex",
            "aria-[selected=\"false\"]:flex",
            "group-aria-[selected]:flex",
            "foo-data-[selected]:flex",
            "[&[data-selected]]:flex",
            "bg-red-500/25",
            "bg-red-500/50",
            "bg-red-500/[12.3%]",
            "bg-red-500/[0.123]",
            "bg-red-500/[var(--opacity)]",
            "bg-red-500/(--opacity)",
            "bg-red-500/[150%]",
            "bg-red-500/[-0%]",
            "bg-red-500/[-0]",
            "bg-(--brand)/[50%]",
            "bg-[var(--brand)]/[50%]",
            "shadow-lg/100",
            "shadow-lg/[50%]",
            "shadow/100",
            "text-lg/[100%]",
            "text-lg/[1]",
            "group/name",
            "bg-[red]",
            "bg-[length:10px]",
            "bg-[position:10px]",
            "text-[length:var(--size)]",
            "text-(length:--size)",
            "bg-(image:--brand)",
            "shadow-(color:--brand)",
            "shadow-[color:var(--brand)]",
            "bg-[size:10px]",
            "foo-[color:red]",
        ] {
            assert_eq!(fixed(class), Vec::<String>::new(), "{class}");
        }
    }

    #[test]
    fn keeps_opacities_the_stylesheet_names() {
        let mut design = TailwindDesignSystem::default();
        design.add_theme_variable("--opacity-50", "0.3");
        design.add_theme_variable("--opacity-100", "0.9");
        for class in ["bg-red-500/[50%]", "bg-red-500/100"] {
            let parse = parse_tailwind(class);
            assert!(
                canonical_classes(&parse.tree().candidates(), &design).is_empty(),
                "{class}"
            );
        }
        let mut design = TailwindDesignSystem::default();
        design.add_theme_variable("--opacity-12_5", "0.9");
        let parse = parse_tailwind("bg-red-500/[12.5%]");
        assert!(canonical_classes(&parse.tree().candidates(), &design).is_empty());
        design.add_theme_variable("--opacity-50", "0.3");
        let parse = parse_tailwind("bg-red-500/[100%]");
        assert_eq!(
            canonical_classes(&parse.tree().candidates(), &design).len(),
            1
        );
    }

    #[test]
    fn keeps_variants_the_stylesheet_declares() {
        let mut design = TailwindDesignSystem::default();
        design.add_variant("data-open");
        design.add_variant("group-aria-checked");
        for class in [
            "data-[open]:flex",
            "group-data-[open]:flex",
            "group-aria-[checked=true]:flex",
        ] {
            let parse = parse_tailwind(class);
            assert!(
                canonical_classes(&parse.tree().candidates(), &design).is_empty(),
                "{class}"
            );
        }
        let parse = parse_tailwind("data-[closed]:flex aria-[checked=true]:flex");
        assert_eq!(
            canonical_classes(&parse.tree().candidates(), &design).len(),
            2
        );
    }
}
