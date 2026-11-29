//! Finds Tailwind CSS classes that have a shorter form generating the same CSS.
//!
//! Each finding rewrites one part of a class:
//!
//! - the square brackets of a `data-*`, `aria-*`, or `supports-*` variant
//!   value that Tailwind also accepts without them, as in `data-[open]`;
//! - an opacity modifier of a color, written in square brackets or set to
//!   100%, as in `bg-red-500/[50%]` and `bg-red-500/100`;
//! - a type hint that Tailwind would infer anyway, as in `bg-[color:red]`;
//! - an arbitrary value or property that a theme key, a bare value, or another
//!   utility stands for, as in `rounded-[var(--radius-lg)]` and
//!   `[display:flex]`.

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
    CanonicalContext, TailwindDesignSystem, TypeHint, UtilityRewriteKind, canonical_utility,
    modifies_color_opacity, redundant_type_hint,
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
    /// The utility has a canonical form, as `rounded-[var(--radius-lg)]` has
    /// `rounded-lg` and `[display:flex]` has `flex`. Holds the utility in that
    /// form.
    Utility(AnyTwCandidate, UtilityRewriteKind),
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
        CanonicalForm::Utility(utility, _) => {
            mutation.replace_node(class.candidate.candidate().ok()?, utility.clone());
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

/// Returns the classes in `candidates` that have a canonical form. A class can
/// appear more than once, once for each part that has one, as in
/// `data-[open]:bg-red-500/[50%]`.
pub fn canonical_classes(
    candidates: &TwCandidateList,
    context: &CanonicalContext,
) -> SmallVec<[CanonicalClass; 1]> {
    let design = context.design;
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
                candidate: candidate.clone(),
                form: CanonicalForm::RedundantTypeHint(hint),
            });
        }
        if let Some(rewrite) = canonical_utility(&candidate, context) {
            classes.push(CanonicalClass {
                candidate,
                form: CanonicalForm::Utility(rewrite.candidate, rewrite.kind),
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
    fn context(design: &TailwindDesignSystem, root_font_size: f64) -> CanonicalContext<'_> {
        CanonicalContext {
            design,
            root_font_size,
            oldest_version: TailwindVersion::NEWEST,
        }
    }

    use super::{CanonicalClass, CanonicalForm, auto_fix, canonical_classes};
    use crate::tailwind_v4::TailwindDesignSystem;
    use crate::tailwind_v4::{CanonicalContext, TailwindVersion, UtilityRewriteKind};
    use biome_rowan::AstNode;
    use biome_tailwind_parser::parse_tailwind;

    /// Returns the class string with `class` fixed, and checks that the fixed
    /// tree is the one the parser builds for its text.
    fn fix(class: &CanonicalClass) -> String {
        let fixed = auto_fix(class).unwrap().commit();
        let text = fixed.to_string();
        assert_eq!(
            format!("{fixed:#?}"),
            format!("{:#?}", parse_tailwind(&text).syntax()),
            "{text}"
        );
        text
    }

    fn fixed(class: &str) -> Vec<String> {
        let parse = parse_tailwind(class);
        assert!(!parse.has_errors(), "{class}: {:?}", parse.diagnostics());
        canonical_classes(
            &parse.tree().candidates(),
            &context(TailwindDesignSystem::default_ref(), 16.0),
        )
        .iter()
        .map(fix)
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
                canonical_classes(&parse.tree().candidates(), &context(&design, 16.0)).is_empty(),
                "{class}"
            );
        }
        let mut design = TailwindDesignSystem::default();
        design.add_theme_variable("--opacity-12_5", "0.9");
        let parse = parse_tailwind("bg-red-500/[12.5%]");
        assert!(canonical_classes(&parse.tree().candidates(), &context(&design, 16.0)).is_empty());
        design.add_theme_variable("--opacity-50", "0.3");
        let parse = parse_tailwind("bg-red-500/[100%]");
        assert_eq!(
            canonical_classes(&parse.tree().candidates(), &context(&design, 16.0)).len(),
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
                canonical_classes(&parse.tree().candidates(), &context(&design, 16.0)).is_empty(),
                "{class}"
            );
        }
        let parse = parse_tailwind("data-[closed]:flex aria-[checked=true]:flex");
        assert_eq!(
            canonical_classes(&parse.tree().candidates(), &context(&design, 16.0)).len(),
            2
        );
    }

    fn utility_forms(
        class: &str,
        design: &TailwindDesignSystem,
    ) -> Vec<(String, UtilityRewriteKind)> {
        let parse = parse_tailwind(class);
        assert!(!parse.has_errors(), "{class}: {:?}", parse.diagnostics());
        let root = parse.tree();
        canonical_classes(&root.candidates(), &context(design, 16.0))
            .iter()
            .filter_map(|found| match &found.form {
                CanonicalForm::Utility(_, kind) => Some((fix(found), *kind)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn rewrites_utilities() {
        use UtilityRewriteKind::*;
        let design = TailwindDesignSystem::default_ref();
        for (class, expected, kind) in [
            ("rounded-(--radius-lg)", "rounded-lg", SameCss),
            ("bg-(--color-red-500)", "bg-red-500", SameCss),
            (
                "hover:bg-(--color-red-500)/50!",
                "hover:bg-red-500/50!",
                SameCss,
            ),
            ("[border-radius:var(--radius-lg)]", "rounded-lg", SameCss),
            // Not the legacy `object-left-top`.
            ("[object-position:left_top]", "object-top-left", SameCss),
            ("max-w-(--container-md)", "max-w-md", SameCss),
            ("w-[calc(var(--spacing)*4)]", "w-4", SameCss),
            ("w-[calc(var(--spacing)_*_2.5)]", "w-2.5", SameCss),
            ("z-[10]", "z-10", SameCss),
            ("aspect-[4/3]", "aspect-4/3", SameCss),
            ("w-[100%]", "w-full", SameCss),
            ("top-[1px]", "top-px", SameCss),
            ("[display:flex]", "flex", SameCss),
            ("md:[position:absolute]!", "md:absolute!", SameCss),
            (
                "[justify-content:space-between]",
                "justify-between",
                SameCss,
            ),
            ("[width:10vw]", "w-[10vw]", SameCss),
            ("[width:var(--x)]", "w-(--x)", SameCss),
            ("size-[1px]", "size-px", SameCss),
            ("shrink-[1]", "shrink", SameCss),
            ("z-[auto]", "z-auto", SameCss),
            ("border-[2px]", "border-2", SameCss),
            ("opacity-[50%]", "opacity-50", SameCss),
            ("opacity-[2.5%]", "opacity-2.5", SameCss),
            ("w-[0]", "w-0", ThemeValue),
            ("w-[0px]", "w-0", ThemeValue),
            ("[width:0]", "w-0", ThemeValue),
            ("[grid-column:1/-1]", "col-[1/-1]", SameCss),
            ("[color:red]", "text-[red]", SameCss),
            ("[z-index:10]", "z-10", SameCss),
            ("rounded-[0.5rem]", "rounded-lg", ThemeValue),
            ("rounded-[.5rem]", "rounded-lg", ThemeValue),
            ("bg-[#000]", "bg-black", ThemeValue),
            ("bg-[#FFF]", "bg-white", ThemeValue),
            ("bg-[oklch(63.7%_0.237_25.331)]", "bg-red-500", ThemeValue),
            ("bg-[theme(--color-red-500)]", "bg-red-500", ThemeValue),
            ("font-[700]", "font-bold", ThemeValue),
            ("tracking-[0.025em]", "tracking-wide", ThemeValue),
            ("leading-[1.5]", "leading-normal", ThemeValue),
            ("w-[1rem]", "w-4", ThemeValue),
            ("w-[0.375rem]", "w-1.5", ThemeValue),
            ("w-[28rem]", "w-md", ThemeValue),
            ("[border-radius:0.5rem]", "rounded-lg", ThemeValue),
            ("w-[16px]", "w-4", RootFontSize),
            ("rounded-[8px]", "rounded-lg", RootFontSize),
            ("[width:16px]", "w-4", RootFontSize),
            ("[width:10px]", "w-2.5", RootFontSize),
        ] {
            assert_eq!(
                utility_forms(class, design),
                [(expected.to_string(), kind)],
                "{class}"
            );
        }
    }

    #[test]
    fn ignores_utilities_without_canonical_form() {
        let design = TailwindDesignSystem::default_ref();
        for class in [
            "rounded-lg",
            "w-4",
            "rounded-[0.4rem]",
            "rounded-(--radius-huge)",
            "rounded-(--color-red-500)",
            // `useTailwindVariablesShorthand` reports these.
            "rounded-[var(--radius-lg)]",
            "bg-[var(--color-red-500)]",
            // `text-lg` also sets the line height.
            "text-[1.125rem]",
            "text-(--text-lg)",
            "font-(--font-weight-bold)",
            "w-[calc(var(--spacing)*1.3)]",
            "w-[calc(var(--spacing)*-4)]",
            "w-[calc(var(--gap)*4)]",
            "w-[-1rem]",
            "w-[1.3rem]",
            "w-[10em]",
            "w-[9999px]",
            "z-[010]",
            "z-[1.5]",
            "border-[0.5px]",
            "border-[02px]",
            "-mt-[4px]",
            "mt-[var(--spacing)]",
            "bg-[#ef4444]",
            "bg-[color:#000]",
            "bg-(color:--color-red-500)",
            "w-[10px]/50",
            "[display:flex]/50",
            "[--brand:red]",
            "[display:inline_flex]",
            "foo-[1rem]",
        ] {
            assert_eq!(utility_forms(class, design), [], "{class}");
        }
    }

    #[test]
    fn utilities_follow_the_stylesheet() {
        let mut design = TailwindDesignSystem::default();
        design.add_theme_variable("--radius-lg", "1rem");
        design.add_theme_variable("--radius-card", "0.5rem");
        design.add_theme_variable("--spacing", "4px");
        design.add_theme_variable("--text-huge", "5rem");
        design.add_theme_variable("--text-tall", "6rem");
        design.add_theme_variable("--text-tall--line-height", "1");
        design.add_theme_variable("--color-twin-a", "#123456");
        design.add_theme_variable("--color-twin-b", "#123456");
        for (class, expected) in [
            ("rounded-[0.5rem]", Some("rounded-card")),
            // The default `--radius-2xl` is `1rem` too.
            ("rounded-[1rem]", None),
            ("w-[16px]", Some("w-4")),
            ("w-[1rem]", Some("w-4")),
            ("text-[5rem]", Some("text-huge")),
            ("text-[6rem]", None),
            ("bg-[#123456]", None),
        ] {
            let found = utility_forms(class, &design);
            assert_eq!(
                found.first().map(|(text, _)| text.as_str()),
                expected,
                "{class}"
            );
        }
        let parse = parse_tailwind("w-[16px] w-[1rem] rounded-[8px]");
        let root = parse.tree();
        let found: Vec<_> = canonical_classes(
            &root.candidates(),
            &context(TailwindDesignSystem::default_ref(), 0.0),
        )
        .iter()
        .map(fix)
        .collect();
        assert_eq!(found, ["w-[16px] w-4 rounded-[8px]"]);

        let mut design = TailwindDesignSystem::default();
        design.reset_theme("--spacing");
        design.add_utility("flex", ["display"], 1, Some(&["display"]));
        design.add_theme_variable("--spacing-4", "3px");
        for class in ["w-[1rem]", "[display:flex]", "w-[calc(var(--spacing)*4)]"] {
            assert_eq!(utility_forms(class, &design), [], "{class}");
        }
    }

    #[test]
    fn utilities_follow_the_oldest_release() {
        let parse = parse_tailwind(
            "[inset-inline-start:auto] [overflow-wrap:break-word] bg-[oklch(63.7%_0.237_25.331)] bg-[#000] w-[1rem]",
        );
        let root = parse.tree();
        let forms = |oldest_version| {
            let context = CanonicalContext {
                design: TailwindDesignSystem::default_ref(),
                root_font_size: 16.0,
                oldest_version,
            };
            canonical_classes(&root.candidates(), &context)
                .into_iter()
                .filter_map(|class| match class.form {
                    CanonicalForm::Utility(utility, _) => {
                        Some(utility.syntax().text_trimmed().to_string())
                    }
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(
            forms(TailwindVersion::NEWEST),
            [
                "inset-s-auto",
                "wrap-break-word",
                "bg-red-500",
                "bg-black",
                "w-4"
            ]
        );
        // `inset-s-*` is new in v4.2.
        assert_eq!(
            forms(TailwindVersion::V4_1),
            ["wrap-break-word", "bg-red-500", "bg-black", "w-4"]
        );
        // `wrap-break-word` is new in v4.1, and v4.0 writes the colors
        // differently.
        assert_eq!(forms(TailwindVersion::V4_0), ["bg-black", "w-4"]);
    }

    #[test]
    fn inline_theme_variables_have_forms() {
        use UtilityRewriteKind::*;
        let mut design = TailwindDesignSystem::default();
        design.add_theme_variable("--color-primary", "var(--primary)");
        design.set_inline_theme_variable("--color-primary", true);
        design.add_theme_variable("--spacing", "4px");
        design.set_inline_theme_variable("--spacing", true);
        assert_eq!(
            utility_forms("bg-(--color-primary)", &design),
            [("bg-primary".to_string(), InlineVariable)]
        );
        assert_eq!(
            utility_forms("w-[calc(var(--spacing)*4)]", &design),
            [("w-4".to_string(), InlineVariable)]
        );
        design.set_inline_theme_variable("--color-primary", false);
        assert_eq!(
            utility_forms("bg-(--color-primary)", &design),
            [("bg-primary".to_string(), SameCss)]
        );
    }

    #[test]
    fn utilities_that_read_the_stylesheet_differently() {
        use UtilityRewriteKind::*;
        // `rounded` reads the deprecated `--radius`, which a stylesheet can
        // change, so `--radius-sm` is suggested instead.
        assert_eq!(
            utility_forms("rounded-[0.25rem]", TailwindDesignSystem::default_ref()),
            [("rounded-sm".to_string(), ThemeValue)]
        );

        // A bare multiple generates nothing without `--spacing`.
        let mut design = TailwindDesignSystem::default();
        design.reset_theme("--spacing");
        assert_eq!(utility_forms("w-[calc(var(--spacing)*4)]", &design), []);

        // `bg-primary` reads `--background-color-primary` first.
        let mut design = TailwindDesignSystem::default();
        design.add_theme_variable("--color-primary", "red");
        design.add_theme_variable("--background-color-primary", "blue");
        assert_eq!(utility_forms("bg-(--color-primary)", &design), []);
        assert_eq!(utility_forms("bg-[red]", &design), []);
    }

    #[test]
    fn theme_values_held_by_several_keys_in_any_release() {
        let mut design = TailwindDesignSystem::default();
        design.add_theme_variable("--color-brand", "oklch(63.7% 0.237 25.331)");
        let parse = parse_tailwind("bg-[oklch(63.7%_0.237_25.331)]");
        let root = parse.tree();
        for oldest_version in [TailwindVersion::V4_0, TailwindVersion::NEWEST] {
            let context = CanonicalContext {
                design: &design,
                root_font_size: 16.0,
                oldest_version,
            };
            assert!(
                canonical_classes(&root.candidates(), &context).is_empty(),
                "{oldest_version:?}"
            );
        }
    }
}
