//! Finds the classes of a class string that Tailwind CSS doesn't generate any
//! CSS for.
//!
//! A class is known when Tailwind CSS generates CSS for it, with the theme
//! values, utilities, and variants of the user's stylesheet. Classes that
//! don't generate CSS but still have a meaning are known too: `group` and
//! `peer`, which mark an element for the variants of the same name, and the
//! class selectors of the stylesheet and the files it imports.

use biome_rowan::{AstNode, AstSeparatedList, TextRange};
use biome_rule_options::no_tailwind_unknown_classes::NoTailwindUnknownClassesOptions;
use biome_tailwind_syntax::{AnyTwCandidate, AnyTwFullCandidate, TwFullCandidate, TwRoot};

use crate::tailwind_v4::TailwindDesignSystem;
use crate::use_tailwind_sorted_classes::is_known_candidate;

/// Returns the ranges of the classes of `root` that Tailwind CSS doesn't know,
/// in the order they're written.
///
/// Classes for which `should_skip` returns `true` are skipped, such as classes
/// whose rest is outside of the class string, as in `` `bg-${color}` ``, and
/// classes with a parse error.
pub fn unknown_classes(
    root: &TwRoot,
    design: &TailwindDesignSystem,
    options: &NoTailwindUnknownClassesOptions,
    should_skip: impl Fn(TextRange) -> bool,
) -> Box<[TextRange]> {
    let mut text = None;
    let mut found = Vec::new();
    for candidate in root.candidates().iter().flatten() {
        // A candidate that doesn't parse at all already has a parse error.
        let AnyTwFullCandidate::TwFullCandidate(full) = &candidate else {
            continue;
        };
        let range = candidate.syntax().text_trimmed_range();
        if should_skip(range)
            || is_known_candidate(&candidate, design)
            || is_marker_class(full)
            || is_allowed(full, options)
        {
            continue;
        }
        let text = text.get_or_insert_with(|| root.syntax().text_with_trivia().to_string());
        let Some(class) = text.get(usize::from(range.start())..usize::from(range.end())) else {
            continue;
        };
        if !design.has_class(class) {
            found.push(range);
        }
    }
    found.into_boxed_slice()
}

/// Whether the options allow `candidate`. A configured class is written
/// without variants or `!`, so allowing `prose` also allows `md:prose` and
/// `prose!`.
fn is_allowed(candidate: &TwFullCandidate, options: &NoTailwindUnknownClassesOptions) -> bool {
    let Ok(class) = candidate.candidate() else {
        return false;
    };
    let is_negative = candidate.negative_token().is_some();
    let text = class.syntax().text_trimmed();
    options.allowed_classes().iter().any(|allowed| {
        let allowed = if is_negative {
            allowed.strip_prefix('-')
        } else {
            Some(allowed.as_ref())
        };
        allowed.is_some_and(|allowed| text == allowed)
    })
}

/// Whether `candidate` is `group` or `peer`, optionally named as in
/// `group/item`. These classes mark an element for the `group-*` and `peer-*`
/// variants.
fn is_marker_class(candidate: &TwFullCandidate) -> bool {
    if !candidate.variants().is_empty()
        || candidate.negative_token().is_some()
        || candidate.excl_token().is_some()
        || candidate.legacy_important_token().is_some()
    {
        return false;
    }
    let Ok(AnyTwCandidate::TwStaticCandidate(candidate)) = candidate.candidate() else {
        return false;
    };
    candidate
        .base_token()
        .is_ok_and(|base| matches!(base.text_trimmed(), "group" | "peer"))
}

#[cfg(test)]
mod tests {
    use super::unknown_classes;
    use crate::tailwind_v4::TailwindDesignSystem;
    use biome_rowan::{AstNode, TextRange};
    use biome_rule_options::no_tailwind_unknown_classes::NoTailwindUnknownClassesOptions;
    use biome_tailwind_parser::parse_tailwind;

    fn check_with(
        source: &str,
        design: &TailwindDesignSystem,
        options: &NoTailwindUnknownClassesOptions,
        is_partial: impl Fn(TextRange) -> bool,
    ) -> Vec<String> {
        let parse = parse_tailwind(source);
        let root = parse.tree();
        let text = root.syntax().text_with_trivia().to_string();
        unknown_classes(&root, design, options, is_partial)
            .iter()
            .map(|range| text[*range].to_string())
            .collect()
    }

    fn check(source: &str) -> Vec<String> {
        check_with(
            source,
            TailwindDesignSystem::default_ref(),
            &NoTailwindUnknownClassesOptions::default(),
            |_| false,
        )
    }

    #[test]
    fn knows_default_classes() {
        assert!(
            check(
                "flex p-4 -mt-2 w-1/2 hover:underline md:dark:bg-red-500/50 bg-[#fff] \
                 [color:red] !font-bold text-sm/6 group-hover:block peer-checked:flex \
                 @container @md:flex data-[open]:block *:p-2 container sr-only \
                 size-4 inset-x-0 shadow-lg ring-2 border-t transition"
            )
            .is_empty()
        );
    }

    #[test]
    fn reports_unknown_classes() {
        assert_eq!(
            check("my-class flex-cols hovr:flex p-4 bg-reed-500 -flex"),
            ["my-class", "flex-cols", "hovr:flex", "bg-reed-500", "-flex"]
        );
    }

    #[test]
    fn group_and_peer_are_markers() {
        assert!(check("group peer group/item peer/label").is_empty());
        assert_eq!(
            check("hover:group -peer group!"),
            ["hover:group", "-peer", "group!"]
        );
    }

    #[test]
    fn allowed_classes_ignore_variants_and_important() {
        let options: NoTailwindUnknownClassesOptions =
            serde_json::from_str(r#"{ "allowedClasses": ["editor-root", "prose", "-foo"] }"#)
                .unwrap();
        assert_eq!(
            check_with(
                "editor-root prose md:prose prose! !prose -foo hover:-foo prose-lg editor -prose foo",
                TailwindDesignSystem::default_ref(),
                &options,
                |_| false,
            ),
            ["prose-lg", "editor", "-prose", "foo"]
        );
    }

    #[test]
    fn stylesheet_classes_are_known() {
        let design = TailwindDesignSystem::from(&biome_module_graph::TailwindStylesheet {
            classes: vec!["card".into(), "btn-primary".into()],
            ..Default::default()
        });
        assert_eq!(
            check_with(
                "card btn-primary hover:card",
                &design,
                &NoTailwindUnknownClassesOptions::default(),
                |_| false,
            ),
            ["hover:card"]
        );
    }

    #[test]
    fn skips_partial_classes() {
        assert_eq!(
            check_with(
                "bg- foo flex text-",
                TailwindDesignSystem::default_ref(),
                &NoTailwindUnknownClassesOptions::default(),
                |range| range.start() == 0.into() || range.end() == 18.into(),
            ),
            ["foo"]
        );
    }
}
