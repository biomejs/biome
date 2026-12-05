//! The sets of characters that the parts of a character class match, with and without the `i` flag.

use regex_syntax::hir::{ClassUnicode, ClassUnicodeRange};

use super::pattern::{ClassEscape, ElementKind, PatternMode};

/// The characters that an element of a character class matches.
pub(super) struct CaseSets {
    /// The characters matched without the `i` flag.
    pub(super) sensitive: ClassUnicode,
    /// The characters matched with the `i` flag.
    pub(super) insensitive: ClassUnicode,
}

impl CaseSets {
    pub(super) fn new(kind: ElementKind, mode: PatternMode) -> Self {
        let sensitive = match kind {
            ElementKind::Char(c) => ClassUnicode::new([ClassUnicodeRange::new(c, c)]),
            ElementKind::Range(start, end) => {
                ClassUnicode::new([ClassUnicodeRange::new(start, end)])
            }
            ElementKind::Escape(escape) => escape_set(escape),
            ElementKind::Caseless => ClassUnicode::empty(),
        };
        let insensitive = match kind {
            ElementKind::Escape(ClassEscape::Word) => fold_case(&sensitive, mode),
            // `\W` matches what `\w` doesn't match. Both take the `i` flag into account.
            ElementKind::Escape(ClassEscape::NotWord) => {
                let mut set = fold_case(&escape_set(ClassEscape::Word), mode);
                set.negate();
                set
            }
            // No digit or white space character has another case.
            ElementKind::Escape(_) | ElementKind::Caseless => sensitive.clone(),
            ElementKind::Char(_) | ElementKind::Range(..) => fold_case(&sensitive, mode),
        };
        Self {
            sensitive,
            insensitive,
        }
    }

    /// Returns `true` if the `i` flag changes the characters that the element matches.
    pub(super) fn is_case_variant(&self) -> bool {
        self.sensitive != self.insensitive
    }
}

/// Returns `true` if `c` matches other characters than itself with the `i` flag.
pub(super) fn is_cased(c: char, mode: PatternMode) -> bool {
    if c.is_ascii() {
        c.is_ascii_alphabetic()
    } else {
        CaseSets::new(ElementKind::Char(c), mode).is_case_variant()
    }
}

/// Returns `true` if every character of `subset` is in `set`.
pub(super) fn is_subset(subset: &ClassUnicode, set: &ClassUnicode) -> bool {
    let mut rest = subset.clone();
    rest.difference(set);
    rest.ranges().is_empty()
}

/// Returns the union of `sets`.
pub(super) fn union<'a>(sets: impl Iterator<Item = &'a ClassUnicode>) -> ClassUnicode {
    ClassUnicode::new(sets.flat_map(ClassUnicode::iter).copied())
}

fn escape_set(escape: ClassEscape) -> ClassUnicode {
    let (ranges, is_negated) = match escape {
        ClassEscape::Digit => (DIGIT, false),
        ClassEscape::NotDigit => (DIGIT, true),
        ClassEscape::Space => (SPACE, false),
        ClassEscape::NotSpace => (SPACE, true),
        ClassEscape::Word => (WORD, false),
        ClassEscape::NotWord => (WORD, true),
    };
    let mut set = ClassUnicode::new(
        ranges
            .iter()
            .map(|&(start, end)| ClassUnicodeRange::new(start, end)),
    );
    if is_negated {
        set.negate();
    }
    set
}

/// Returns the characters that a character class with the characters of `set` matches with the
/// `i` flag.
fn fold_case(set: &ClassUnicode, mode: PatternMode) -> ClassUnicode {
    let mut folded = set.clone();
    folded.case_fold_simple();
    if mode.is_unicode() {
        return folded;
    }

    // Without the `u` or `v` flag, characters are equal if they have the same uppercase form.
    // Such characters are also equal for the simple case folding, but the opposite isn't true.
    // The only exceptions are letters whose other case is too recent for the Unicode version of
    // the folding data. JavaScript engines don't agree on these letters either.
    folded.difference(set);
    let added = folded
        .iter()
        .flat_map(|range| range.start()..=range.end())
        .filter(|&c| {
            let uppercase = legacy_uppercase(c);
            let mut equal = ClassUnicode::new([ClassUnicodeRange::new(c, c)]);
            equal.case_fold_simple();
            equal.intersect(set);
            equal
                .iter()
                .flat_map(|range| range.start()..=range.end())
                .any(|other| legacy_uppercase(other) == uppercase)
        })
        .map(|c| ClassUnicodeRange::new(c, c));
    ClassUnicode::new(set.iter().copied().chain(added))
}

/// Returns the character used to compare `c` in a regular expression with the `i` flag, and
/// without the `u` or `v` flag.
///
/// This is the [Canonicalize](https://tc39.es/ecma262/#sec-runtime-semantics-canonicalize-ch)
/// operation of the specification. It works on UTF-16 code units, so it leaves the characters
/// that need two of them unchanged.
fn legacy_uppercase(c: char) -> char {
    if c.len_utf16() > 1 {
        return c;
    }
    let mut uppercase = c.to_uppercase();
    match (uppercase.next(), uppercase.next()) {
        (Some(upper), None) if c.is_ascii() || !upper.is_ascii() => upper,
        _ => c,
    }
}

const DIGIT: &[(char, char)] = &[('0', '9')];

const WORD: &[(char, char)] = &[('0', '9'), ('A', 'Z'), ('_', '_'), ('a', 'z')];

/// The white space and line terminator characters of JavaScript.
const SPACE: &[(char, char)] = &[
    ('\t', '\r'),
    (' ', ' '),
    ('\u{a0}', '\u{a0}'),
    ('\u{1680}', '\u{1680}'),
    ('\u{2000}', '\u{200a}'),
    ('\u{2028}', '\u{2029}'),
    ('\u{202f}', '\u{202f}'),
    ('\u{205f}', '\u{205f}'),
    ('\u{3000}', '\u{3000}'),
    ('\u{feff}', '\u{feff}'),
];

#[cfg(test)]
mod tests {
    use super::*;

    fn matches(kind: ElementKind, mode: PatternMode) -> Vec<char> {
        CaseSets::new(kind, mode)
            .insensitive
            .iter()
            .flat_map(|range| range.start()..=range.end())
            .collect()
    }

    #[test]
    fn legacy_equal_characters_have_the_same_simple_case_folding() {
        for c in '\0'..='\u{ffff}' {
            let uppercase = legacy_uppercase(c);
            if uppercase == c {
                continue;
            }
            let mut folded = ClassUnicode::new([ClassUnicodeRange::new(c, c)]);
            folded.case_fold_simple();
            if folded.iter().map(ClassUnicodeRange::len).sum::<usize>() == 1 {
                // The folding data and the standard library use different Unicode versions.
                continue;
            }
            let uppercase = ClassUnicode::new([ClassUnicodeRange::new(uppercase, uppercase)]);
            assert!(is_subset(&uppercase, &folded), "{c:?}");
        }
    }

    #[test]
    fn unicode_modes_fold_ascii_letters_to_other_characters() {
        let kind = ElementKind::Char('k');
        assert_eq!(matches(kind, PatternMode::Legacy), ['K', 'k']);
        assert_eq!(matches(kind, PatternMode::Unicode), ['K', 'k', '\u{212a}']);
    }

    #[test]
    fn legacy_mode_ignores_uppercase_forms_of_several_characters() {
        assert_eq!(matches(ElementKind::Char('ß'), PatternMode::Legacy), ['ß']);
        assert_eq!(
            matches(ElementKind::Char('ß'), PatternMode::Unicode),
            ['ß', 'ẞ']
        );
    }
}
