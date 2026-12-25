//! Finds the rules that can't report anything for a file, before any of them
//! runs.
//!
//! Many rules look for something that most files don't have: a `switch`
//! statement, a call to `eval`. Two facts about a file tell the
//! [RuleRegistryBuilder](crate::RuleRegistryBuilder) to leave such a rule out,
//! together with the visitors and services that only this rule needs:
//!
//! - The kinds of the nodes in the tree. The parser records them.
//! - The text of the file. A syntax tree is lossless, so a token with a given
//!   text exists only if the file contains this text.
//!
//! A rule that queries syntax nodes can't match when none of its kinds occurs.
//! [Rule::PREREQUISITES] declares what else a rule depends on.
//!
//! Leaving out a rule has the effect of disabling it for the file. Both facts
//! err on the side of running a rule: they can claim that the file has a kind
//! or a text that it lacks, never the opposite.

use crate::{QueryKey, Queryable, RegistryVisitor, Rule};
use biome_rowan::{Language, SyntaxKindSet};
use biome_unicode_table::{
    Dispatch::{DIG, DOL, IDT, ZER},
    lookup_byte,
};
use rustc_hash::FxHashMap;
use std::cell::OnceCell;
use std::collections::BTreeMap;

/// Something that a rule needs to find in a file to emit a signal.
///
/// See [Rule::PREREQUISITES].
#[derive(Clone, Copy, Debug)]
pub enum Prerequisite<L: Language> {
    /// A node of one of these kinds.
    Node(SyntaxKindSet<L>),
    /// An identifier, a keyword, or a string whose content is this text.
    ///
    /// The text must have at least four bytes, all of them ASCII letters,
    /// digits, `_` or `$`.
    Word(&'static str),
    /// Text that can be part of a longer token or of a comment.
    Substring(&'static str),
}

/// The type of [Rule::PREREQUISITES].
#[derive(Clone, Copy, Debug)]
pub enum Prerequisites<L: Language> {
    /// The file must have every item. An empty list requires nothing.
    AllOf(&'static [Prerequisite<L>]),
    /// The file must have at least one item. The list can't be empty.
    AnyOf(&'static [Prerequisite<L>]),
}

impl<L: Language> Prerequisites<L> {
    fn as_slice(&self) -> &'static [Prerequisite<L>] {
        match self {
            Self::AllOf(prerequisites) | Self::AnyOf(prerequisites) => prerequisites,
        }
    }
}

impl<L: Language> Prerequisite<L> {
    fn as_text(&self) -> Option<RequiredText> {
        match self {
            Self::Node(_) => None,
            Self::Word(text) => Some(RequiredText::Word(text)),
            Self::Substring(text) => Some(RequiredText::Substring(text)),
        }
    }
}

/// The facts about the file that a tree was parsed from.
pub struct SourceFacts<'a, L: Language> {
    node_kinds: SyntaxKindSet<L>,
    text: &'a str,
    index: &'a RequiredTextIndex,
    /// The texts of `index` that occur in `text`. Finding them reads the whole
    /// file, which is wasted when no enabled rule requires a text.
    found: OnceCell<FoundTexts>,
}

impl<'a, L: Language> SourceFacts<'a, L> {
    /// Creates the facts of a tree that was parsed from `text`. `node_kinds`
    /// must contain the kind of every node of the tree.
    pub fn new(node_kinds: SyntaxKindSet<L>, text: &'a str, index: &'a RequiredTextIndex) -> Self {
        Self {
            node_kinds,
            text,
            index,
            found: OnceCell::new(),
        }
    }

    /// Returns the part of `kinds` that can occur in the tree.
    pub(crate) fn present_kinds(&self, kinds: SyntaxKindSet<L>) -> SyntaxKindSet<L> {
        self.node_kinds.intersection(kinds)
    }

    /// Returns whether the file lacks something that `R` needs.
    pub(crate) fn rules_out<R>(&self) -> bool
    where
        R: Rule<Query: Queryable<Language = L>> + 'static,
    {
        const {
            assert!(
                !matches!(R::PREREQUISITES, Prerequisites::AnyOf([])),
                "a file can't meet an empty `AnyOf`"
            );
        }

        if let QueryKey::Syntax(kinds) = <R::Query as Queryable>::key()
            && self.present_kinds(kinds).is_empty()
        {
            return true;
        }
        !self.meets(R::PREREQUISITES)
    }

    fn meets(&self, prerequisites: Prerequisites<L>) -> bool {
        match prerequisites {
            Prerequisites::AllOf(all) => all.iter().all(|prerequisite| self.has(prerequisite)),
            Prerequisites::AnyOf(any) => any.iter().any(|prerequisite| self.has(prerequisite)),
        }
    }

    fn has(&self, prerequisite: &Prerequisite<L>) -> bool {
        if let Prerequisite::Node(kinds) = prerequisite {
            return !self.present_kinds(*kinds).is_empty();
        }
        prerequisite
            .as_text()
            .is_some_and(|text| match self.index.ids.get(&text) {
                Some(id) => self
                    .found
                    .get_or_init(|| self.index.find_in(self.text))
                    .contains(*id),
                None => {
                    debug_assert!(false, "{text:?} isn't in the index of its language");
                    true
                }
            })
    }
}

/// A text that a rule needs to find in a file.
///
/// It holds the variants of [Prerequisite] that don't depend on a language, so
/// that [RequiredTextIndex] doesn't either.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
enum RequiredText {
    /// Found only where a token or the content of a string can start and end
    /// with it: `eval` is found in `a.eval()`, but not in `medieval`.
    Word(&'static str),
    /// Found anywhere, even inside a longer word.
    Substring(&'static str),
}

/// The position of a text in [RequiredTextIndex::texts].
type TextId = u16;

/// The texts that the rules of a language require, prepared for finding all of
/// them in one pass over a file.
///
/// Build it once per language by passing it to the `visit_registry` function
/// of the language, then call [Self::finish].
#[derive(Debug, Default)]
pub struct RequiredTextIndex {
    texts: Vec<RequiredText>,
    ids: FxHashMap<RequiredText, TextId>,
    finder: TextFinder,
}

impl<L: Language> RegistryVisitor<L> for RequiredTextIndex {
    fn record_rule<R>(&mut self)
    where
        R: Rule<Query: Queryable<Language = L, Output: Clone>> + 'static,
    {
        for text in R::PREREQUISITES
            .as_slice()
            .iter()
            .filter_map(Prerequisite::as_text)
        {
            self.insert(text);
        }
    }
}

impl RequiredTextIndex {
    fn insert(&mut self, text: RequiredText) {
        self.ids.entry(text).or_insert_with(|| {
            self.texts.push(text);
            (self.texts.len() - 1) as TextId
        });
    }

    /// Prepares the search once all the rules are recorded.
    ///
    /// ## Panics
    ///
    /// If a rule requires a text that [Prerequisite] doesn't allow.
    pub fn finish(mut self) -> Self {
        self.finder = TextFinder::new(&self.texts);
        self
    }

    fn find_in(&self, text: &str) -> FoundTexts {
        let mut found = FoundTexts(vec![0; self.texts.len().div_ceil(64)]);
        self.finder
            .find_long_texts(text.as_bytes(), &self.texts, &mut found);
        self.finder.find_short_texts(text, &mut found);
        found
    }
}

#[derive(Debug, Eq, PartialEq)]
struct FoundTexts(Vec<u64>);

impl FoundTexts {
    fn insert(&mut self, id: TextId) {
        self.0[usize::from(id) / 64] |= 1 << (id % 64);
    }

    fn contains(&self, id: TextId) -> bool {
        self.0[usize::from(id) / 64] & (1 << (id % 64)) != 0
    }
}

const HASH_BITS: u32 = 14;
const FILTER_WORDS: usize = (1 << HASH_BITS) / 64;

/// The number of bytes that [TextFinder::find_long_texts] looks at to recognize
/// a text.
const HASHED_LEN: usize = 4;

/// Finds many texts at once.
///
/// This is a simplified form of the [Rabin-Karp algorithm]. It hashes the four
/// bytes at every position of the file and compares the texts only where the
/// hash is that of the first four bytes of one of them. Unlike Rabin-Karp, it
/// doesn't derive each hash from the previous one, and the texts can have
/// different lengths.
///
/// Texts of less than four bytes are searched by their first byte instead.
///
/// [Rabin-Karp algorithm]: https://en.wikipedia.org/wiki/Rabin%E2%80%93Karp_algorithm
#[derive(Debug)]
struct TextFinder {
    /// A bit for each hash, set if a text starts with four bytes of that hash.
    filter: [u64; FILTER_WORDS],
    /// The texts of at least [HASHED_LEN] bytes, sorted by the hash of their
    /// first bytes.
    texts_by_hash: Vec<(u16, TextId)>,
    /// The shorter substrings, grouped by their first byte.
    short_texts: BTreeMap<u8, Vec<(&'static str, TextId)>>,
}

impl Default for TextFinder {
    fn default() -> Self {
        Self {
            filter: [0; FILTER_WORDS],
            texts_by_hash: Vec::new(),
            short_texts: BTreeMap::new(),
        }
    }
}

impl TextFinder {
    fn new(texts: &[RequiredText]) -> Self {
        let mut finder = Self::default();
        for (id, text) in texts.iter().enumerate() {
            let text = match text {
                RequiredText::Word(word) => {
                    assert!(
                        word.bytes()
                            .all(|byte| is_word_byte(byte) || lookup_byte(byte) == DOL),
                        "{word:?} isn't a word"
                    );
                    assert!(word.len() >= HASHED_LEN, "{word:?} is too short");
                    *word
                }
                RequiredText::Substring(text) => *text,
            };
            if text.len() < HASHED_LEN {
                let first_byte = *text.as_bytes().first().expect("an empty substring");
                let texts = finder.short_texts.entry(first_byte).or_default();
                texts.push((text, id as TextId));
                continue;
            }
            let hash = hash_at(text.as_bytes(), 0);
            finder.filter[usize::from(hash / 64)] |= 1 << (hash % 64);
            finder.texts_by_hash.push((hash, id as TextId));
        }
        finder.texts_by_hash.sort_unstable();
        finder
    }

    fn find_long_texts(&self, source: &[u8], texts: &[RequiredText], found: &mut FoundTexts) {
        if self.texts_by_hash.is_empty() {
            return;
        }

        // Clearing the bit of a hash once all its texts are found keeps common
        // words from being compared again and again.
        let mut filter = self.filter;
        let mut check = |position: usize, hash: u16| {
            let mask = 1 << (hash % 64);
            let word = &mut filter[usize::from(hash / 64)];
            if *word & mask != 0 && self.compare_at(source, position, hash, texts, found) {
                *word &= !mask;
            }
        };

        let mut position = 0;
        while let Some(chunk) = source[position..].first_chunk::<8>() {
            let chunk = u64::from_le_bytes(*chunk);
            check(position, hash(chunk as u32));
            check(position + 1, hash((chunk >> 8) as u32));
            check(position + 2, hash((chunk >> 16) as u32));
            check(position + 3, hash((chunk >> 24) as u32));
            position += 4;
        }
        while position + HASHED_LEN <= source.len() {
            check(position, hash_at(source, position));
            position += 1;
        }
    }

    fn find_short_texts(&self, source: &str, found: &mut FoundTexts) {
        let mut find_at = |position: usize, texts: &[(&str, TextId)]| {
            for (text, id) in texts {
                if source.as_bytes()[position..].starts_with(text.as_bytes()) {
                    found.insert(*id);
                }
            }
        };

        let is_ascii = source.is_ascii();
        let mut has_non_ascii_text = false;
        for (first_byte, texts) in &self.short_texts {
            if first_byte.is_ascii() {
                for (position, _) in source.match_indices(char::from(*first_byte)) {
                    find_at(position, texts);
                }
            } else {
                has_non_ascii_text = true;
            }
        }
        if has_non_ascii_text && !is_ascii {
            for (position, byte) in source.bytes().enumerate() {
                if !byte.is_ascii()
                    && let Some(texts) = self.short_texts.get(&byte)
                {
                    find_at(position, texts);
                }
            }
        }
    }

    /// Adds the texts at `position` to `found`, and returns whether every text
    /// with this `hash` is found.
    #[cold]
    fn compare_at(
        &self,
        source: &[u8],
        position: usize,
        hash: u16,
        texts: &[RequiredText],
        found: &mut FoundTexts,
    ) -> bool {
        let start = self
            .texts_by_hash
            .partition_point(|(other, _)| *other < hash);
        let mut all_found = true;
        for (_, id) in self.texts_by_hash[start..]
            .iter()
            .take_while(|(other, _)| *other == hash)
        {
            if found.contains(*id) {
                continue;
            }
            let is_found = match texts[usize::from(*id)] {
                RequiredText::Word(word) => is_word_at(source, position, word),
                RequiredText::Substring(text) => source[position..].starts_with(text.as_bytes()),
            };
            if is_found {
                found.insert(*id);
            } else {
                all_found = false;
            }
        }
        all_found
    }
}

/// Hashes four bytes to [HASH_BITS] bits.
#[inline]
fn hash(bytes: u32) -> u16 {
    (bytes.wrapping_mul(0x9E37_79B1) >> (u32::BITS - HASH_BITS)) as u16
}

fn hash_at(source: &[u8], position: usize) -> u16 {
    let bytes = [0, 1, 2, 3].map(|offset| source[position + offset]);
    hash(u32::from_le_bytes(bytes))
}

/// Returns whether `byte` belongs to the same token as an identifier character
/// next to it, apart from the exceptions that [can_start_word] handles.
///
/// `$` isn't one of these bytes: `${` ends a chunk of a template literal.
fn is_word_byte(byte: u8) -> bool {
    matches!(lookup_byte(byte), IDT | DIG | ZER)
}

fn is_digit(byte: u8) -> bool {
    matches!(lookup_byte(byte), DIG | ZER)
}

fn is_word_at(source: &[u8], position: usize, word: &str) -> bool {
    source[position..].starts_with(word.as_bytes())
        && !source
            .get(position + word.len())
            .is_some_and(|byte| is_word_byte(*byte))
        && can_start_word(source, position)
}

/// Returns whether a token or the content of a string can start at `position`.
fn can_start_word(source: &[u8], position: usize) -> bool {
    /// How many bytes to look at before assuming that a word can start. It
    /// bounds the time spent on input that repeats a word without separators.
    const MAX_LOOK_BEHIND: usize = 64;

    let before = &source[position.saturating_sub(MAX_LOOK_BEHIND)..position];
    let Some(joined) = before
        .iter()
        .rev()
        .position(|byte| !is_word_byte(*byte))
        .or_else(|| (position < MAX_LOOK_BEHIND).then_some(before.len()))
    else {
        return true;
    };
    if joined == 0 {
        return true;
    }
    let (rest, joined) = source[..position].split_at(position - joined);
    // The preceding characters are part of the word, unless they can end
    // another token. A lexer may split a number from the letters after it, and
    // the exponent of `1.e5` follows a dot.
    is_digit(joined[0])
        || matches!(rest, [.., digit, b'.'] if is_digit(*digit))
        // An invalid escape sequence outside of a string ends where it stops
        // being valid: `\uthen` is an error token followed by an identifier.
        || rest.ends_with(b"\\")
        || rest.ends_with(b"\\u{")
}

#[cfg(test)]
mod tests {
    use super::RequiredText::{Substring, Word};
    use super::*;
    use biome_js_parser::{JsParserOptions, parse};
    use biome_languages::JsFileSource;
    use biome_rowan::raw_language::{RawLanguage, RawLanguageKind};
    use biome_rowan::{Direction, RawSyntaxKind};

    fn index(texts: &[RequiredText]) -> RequiredTextIndex {
        let mut index = RequiredTextIndex::default();
        for text in texts {
            index.insert(*text);
        }
        index.finish()
    }

    #[track_caller]
    fn assert_found(source: &str, text: RequiredText, expected: bool) {
        let found = index(&[text]).find_in(source).contains(0);
        assert_eq!(found, expected, "{text:?} in {source:?}");
    }

    #[test]
    fn combines_prerequisites() {
        use Prerequisites::{AllOf, AnyOf};

        const ROOT: Prerequisite<RawLanguage> = Prerequisite::Node(SyntaxKindSet::from_raw(
            RawSyntaxKind(RawLanguageKind::ROOT as u16),
        ));
        const CONDITION: Prerequisite<RawLanguage> = Prerequisite::Node(SyntaxKindSet::from_raw(
            RawSyntaxKind(RawLanguageKind::CONDITION as u16),
        ));
        const EVAL: Prerequisite<RawLanguage> = Prerequisite::Word("eval");
        const THEN: Prerequisite<RawLanguage> = Prerequisite::Word("then");

        let index = index(&[Word("eval"), Word("then")]);
        let mut kinds = SyntaxKindSet::EMPTY;
        kinds.insert(RawLanguageKind::ROOT);
        let facts = SourceFacts::new(kinds, "eval()", &index);

        for (prerequisites, expected) in [
            (AllOf(&[]), true),
            (AllOf(&[EVAL]), true),
            (AllOf(&[THEN]), false),
            (AllOf(&[ROOT, EVAL]), true),
            (AllOf(&[ROOT, THEN]), false),
            (AllOf(&[CONDITION, EVAL]), false),
            (AnyOf(&[EVAL]), true),
            (AnyOf(&[THEN]), false),
            (AnyOf(&[CONDITION, EVAL]), true),
            (AnyOf(&[ROOT, THEN]), true),
            (AnyOf(&[CONDITION, THEN]), false),
        ] {
            assert_eq!(facts.meets(prerequisites), expected, "{prerequisites:?}");
        }
    }

    #[test]
    fn finds_words_next_to_every_token_boundary() {
        for source in [
            "eval",
            "eval()",
            "a.eval",
            "#eval",
            "'eval'",
            "`eval${a}`",
            "`${a}eval`",
            "$eval",
            "eval$",
            "\u{e9}eval\u{e9}",
            "3eval",
            "1_000eval",
            "0xfeval",
            "1.e5eval",
            r"\ueval",
            r"\u1eval",
            r"\u0020eval",
            r"\u{1eval",
            r"\u{aeval",
            r"\xeval",
            "medieval eval",
            "evaleval eval",
        ] {
            assert_found(source, Word("eval"), true);
        }
    }

    /// Checks every token that the JavaScript parser produces for a word with
    /// up to three characters around it that can affect where a token ends.
    #[test]
    fn finds_every_token_of_the_parser() {
        const FRAGMENTS: &[&str] = &[
            "", "\\", "u", "x", "{", "}", "0", "1", ".", "e", "a", "_", "$", "\"", "'", "`", "/",
            "-", "#", "<", ">", " ", "\u{e9}",
        ];

        let mut found_tokens = 0;
        for word in ["then", "eval"] {
            let index = index(&[Word(word)]);
            for first in FRAGMENTS {
                for second in FRAGMENTS {
                    for third in FRAGMENTS {
                        for source in [
                            format!("{first}{second}{third}{word}"),
                            format!("{first}{word}{second}{third}"),
                        ] {
                            if has_token(&source, word) {
                                found_tokens += 1;
                                assert!(index.find_in(&source).contains(0), "{word} in {source:?}");
                            }
                        }
                    }
                }
            }
        }
        assert!(found_tokens > 1000, "only {found_tokens} tokens were found");
    }

    /// Returns whether `source` has an identifier, a keyword, or a string whose
    /// content is `word`.
    fn has_token(source: &str, word: &str) -> bool {
        parse(source, JsFileSource::tsx(), JsParserOptions::default())
            .syntax()
            .descendants_tokens(Direction::Next)
            .any(|token| {
                let text = token.text_trimmed();
                text == word
                    || ['"', '\''].iter().any(|quote| {
                        text.strip_prefix(*quote)
                            .and_then(|text| text.strip_suffix(*quote))
                            == Some(word)
                    })
            })
    }

    #[test]
    fn ignores_words_inside_longer_words() {
        for source in [
            "",
            "eva",
            "medieval",
            "evaluate",
            "eval_",
            "eval1",
            "_eval",
            "a1eval",
            "a.medieval",
        ] {
            assert_found(source, Word("eval"), false);
        }
        assert_found("evaleval", Word("eval"), false);
    }

    #[test]
    fn finds_substrings_and_characters() {
        assert_found("// x@ts-ignorey", Substring("@ts-ignore"), true);
        assert_found("// @ts-ignor", Substring("@ts-ignore"), false);
        assert_found("a\u{a0}b", Substring("\u{a0}"), true);
        assert_found("a\u{e0}b", Substring("\u{a0}"), false);
        assert_found("a\\\\8", Substring("\\8"), true);
        assert_found("\\7", Substring("\\8"), false);
        assert_found("ab", Substring("\\8"), false);
    }

    #[test]
    fn finds_words_at_every_offset() {
        for length in 4..32 {
            for offset in 0..=length - 4 {
                let mut source = " ".repeat(length);
                source.replace_range(offset..offset + 4, "then");
                assert_found(&source, Word("then"), true);
            }
        }
    }

    #[test]
    fn finds_texts_that_share_their_first_bytes() {
        let texts = [
            Word("reduce"),
            Word("reduceRight"),
            Substring("reduc"),
            Word("redux"),
        ];
        let index = index(&texts);
        for (source, expected) in [
            ("reduce reduce", [true, false, true, false]),
            ("reduceRight", [false, true, true, false]),
            ("redux reducer reduce", [true, false, true, true]),
            ("red", [false; 4]),
        ] {
            let found = index.find_in(source);
            let found = [0, 1, 2, 3].map(|id| found.contains(id));
            assert_eq!(found, expected, "{source:?}");
        }
    }

    #[test]
    fn looks_behind_a_bounded_number_of_bytes() {
        assert_found(&format!("{}eval", "a".repeat(63)), Word("eval"), false);
        assert_found(&format!("{}eval", "a".repeat(64)), Word("eval"), true);
        assert_found(&format!("1.e{}eval", "0".repeat(62)), Word("eval"), true);
    }

    #[test]
    #[should_panic(expected = "too short")]
    fn rejects_short_texts() {
        index(&[Word("map")]);
    }
}
