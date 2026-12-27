//! Finds the parts of a regular expression pattern that the `i` flag makes redundant.
//!
//! The analysis has two steps. [`PatternScanner`] reads the pattern and collects the elements of
//! its character classes. It stops when it finds anything that the `i` flag changes, such as a
//! letter outside of a character class, or anything that it doesn't support, such as `\p{L}`.
//! Then, each character class is compared with what it matches with the `i` flag. Its elements
//! can only be redundant if the flag doesn't change the characters that the whole class matches.

use std::ops::Range;

use biome_rowan::{TextRange, TextSize};
use smallvec::SmallVec;

use super::case_sets::{CaseSets, is_cased, is_subset, union};

/// Returns the ranges of `pattern` that can be removed when the `i` flag is added, without
/// changing the text that the pattern matches. The ranges are sorted and disjoint.
///
/// `is_string` tells whether the pattern is the content of a string, where `\\` stands for a
/// single backslash.
///
/// Returns `None` if there is nothing to remove, if the `i` flag changes the text that the
/// pattern matches, or if the pattern uses a syntax that isn't supported.
pub(super) fn find_redundant_ranges(
    pattern: &str,
    is_string: bool,
    mode: PatternMode,
) -> Option<SmallVec<[TextRange; 4]>> {
    if !pattern.contains('[') {
        return None;
    }
    // Escapes that the string itself decodes, such as `\n`, aren't supported.
    if is_string && pattern.split(r"\\").any(|text| text.contains('\\')) {
        return None;
    }
    let mut scanner = PatternScanner::new(pattern, is_string, mode);
    scanner.scan()?;

    let mut redundant: SmallVec<[TextRange; 4]> = SmallVec::new();
    for class in &scanner.classes {
        let elements = scanner.elements.get(class.clone())?;
        for compared in compare_elements(elements, pattern, mode)? {
            if !compared.is_redundant() {
                continue;
            }
            let range = compared.element.range;
            match redundant.last_mut() {
                Some(last) if last.end() == range.start() => {
                    *last = last.cover(range);
                }
                _ => redundant.push(range),
            }
        }
    }
    (!redundant.is_empty()).then_some(redundant)
}

/// How the flags of a regular expression change the syntax and the meaning of its pattern.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum PatternMode {
    /// Neither the `u` flag nor the `v` flag.
    Legacy,
    /// The `u` flag.
    Unicode,
    /// The `v` flag.
    UnicodeSets,
}

impl PatternMode {
    /// Returns `None` if `flags` are invalid or include the `i` flag.
    pub(super) fn from_flags(flags: &str) -> Option<Self> {
        let mut mode = Self::Legacy;
        for flag in flags.bytes() {
            match (flag, mode) {
                (b'd' | b'g' | b'm' | b's' | b'y', _) => {}
                (b'u', Self::Legacy) => mode = Self::Unicode,
                (b'v', Self::Legacy) => mode = Self::UnicodeSets,
                _ => return None,
            }
        }
        Some(mode)
    }

    pub(super) fn is_unicode(self) -> bool {
        self != Self::Legacy
    }
}

/// An element of a character class, such as `a`, `a-z` or `\d`.
struct ClassElement {
    kind: ElementKind,
    range: TextRange,
    is_removable: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum ElementKind {
    Char(char),
    Range(char, char),
    Escape(ClassEscape),
    /// An element that doesn't match any character that has another case, and isn't compared
    /// with the other elements.
    Caseless,
}

impl ElementKind {
    /// Elements with a lower rank are removed first, so that `[A-Za]` becomes `[A-Z]`.
    fn removal_rank(self) -> u8 {
        match self {
            Self::Char(_) => 0,
            Self::Range(..) => 1,
            Self::Escape(_) => 2,
            Self::Caseless => 3,
        }
    }

    /// Returns `false` only if the element matches no character that has another case.
    fn may_be_cased(self, mode: PatternMode) -> bool {
        match self {
            Self::Char(c) => is_cased(c, mode),
            Self::Range(start, end) => {
                !end.is_ascii() || (start <= 'z' && end >= 'A' && !(start > 'Z' && end < 'a'))
            }
            Self::Escape(escape) => !matches!(escape, ClassEscape::Digit | ClassEscape::Space),
            Self::Caseless => false,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum ClassEscape {
    Digit,
    NotDigit,
    Space,
    NotSpace,
    Word,
    NotWord,
}

impl ClassEscape {
    /// Creates the escape that the character after a backslash stands for.
    fn from_char(c: char) -> Option<Self> {
        Some(match c {
            'd' => Self::Digit,
            'D' => Self::NotDigit,
            's' => Self::Space,
            'S' => Self::NotSpace,
            'w' => Self::Word,
            'W' => Self::NotWord,
            _ => return None,
        })
    }
}

struct CapturingGroup<'a> {
    name: Option<&'a str>,
    /// Whether the group can capture a character that has another case.
    may_be_cased: bool,
}

enum Backreference<'a> {
    Number(usize),
    Name(&'a str),
}

/// Reads a pattern. The parsing methods return `None` if the analysis can't continue.
struct PatternScanner<'a> {
    text: &'a str,
    position: usize,
    is_string: bool,
    mode: PatternMode,
    groups: Vec<CapturingGroup<'a>>,
    /// The groups that contain the current position. Those that capture have an index in `groups`.
    open_groups: Vec<Option<usize>>,
    backreferences: Vec<Backreference<'a>>,
    /// The elements of all the character classes.
    elements: Vec<ClassElement>,
    /// The elements of each character class, as ranges of `elements`.
    classes: Vec<Range<usize>>,
}

impl<'a> PatternScanner<'a> {
    fn new(text: &'a str, is_string: bool, mode: PatternMode) -> Self {
        Self {
            text,
            position: 0,
            is_string,
            mode,
            groups: Vec::new(),
            open_groups: Vec::new(),
            backreferences: Vec::new(),
            elements: Vec::new(),
            classes: Vec::new(),
        }
    }

    fn peek(&self) -> Option<char> {
        self.text.get(self.position..)?.chars().next()
    }

    fn next(&mut self) -> Option<char> {
        let c = self.peek()?;
        // A string spells a backslash with two characters.
        let count = if c == '\\' && self.is_string { 2 } else { 1 };
        self.position += c.len_utf8() * count;
        Some(c)
    }

    fn eat(&mut self, expected: char) -> bool {
        let is_expected = self.peek() == Some(expected);
        if is_expected {
            self.next();
        }
        is_expected
    }

    /// Returns the text up to `end`, and moves after `end`.
    fn read_until(&mut self, end: char) -> Option<&'a str> {
        let (text, _) = self.text.get(self.position..)?.split_once(end)?;
        self.position += text.len() + end.len_utf8();
        Some(text)
    }

    fn range_from(&self, start: usize) -> TextRange {
        TextRange::new(
            TextSize::from(start as u32),
            TextSize::from(self.position as u32),
        )
    }

    fn scan(&mut self) -> Option<()> {
        while let Some(c) = self.next() {
            match c {
                '\\' => self.scan_escape()?,
                '[' => self.scan_class()?,
                '(' => self.scan_group_start()?,
                ')' => {
                    self.open_groups.pop()?;
                }
                '.' => self.mark_groups_as_cased(),
                c => self.check_literal(c)?,
            }
        }
        self.check_backreferences()
    }

    /// Stops the analysis if the `i` flag changes what the literal character `c` matches.
    fn check_literal(&self, c: char) -> Option<()> {
        (!is_cased(c, self.mode)).then_some(())
    }

    fn mark_groups_as_cased(&mut self) {
        for index in self.open_groups.iter().flatten() {
            if let Some(group) = self.groups.get_mut(*index) {
                group.may_be_cased = true;
            }
        }
    }

    /// A backreference ignores the case of the captured text with the `i` flag, so that
    /// `/([aA])\1/i` matches `aA` while `/([aA])\1/` doesn't.
    fn check_backreferences(&self) -> Option<()> {
        for backreference in &self.backreferences {
            let may_be_cased = match backreference {
                Backreference::Number(number) => {
                    self.groups.get(number.checked_sub(1)?)?.may_be_cased
                }
                Backreference::Name(name) => {
                    // Alternatives can use the same name for different groups.
                    let mut groups = self
                        .groups
                        .iter()
                        .filter(|group| group.name == Some(*name))
                        .peekable();
                    groups.peek()?;
                    groups.any(|group| group.may_be_cased)
                }
            };
            if may_be_cased {
                return None;
            }
        }
        Some(())
    }

    /// Reads what follows the `(` of a group.
    fn scan_group_start(&mut self) -> Option<()> {
        let mut name = None;
        if self.eat('?') {
            match self.next()? {
                ':' | '=' | '!' => {
                    self.open_groups.push(None);
                    return Some(());
                }
                '<' if self.eat('=') || self.eat('!') => {
                    self.open_groups.push(None);
                    return Some(());
                }
                '<' => name = Some(self.scan_group_name()?),
                // Flags that only apply to the group, as in `(?m:a)`.
                'm' | 's' | '-' => {
                    let flags = self.read_until(':')?;
                    if !flags.bytes().all(|flag| matches!(flag, b'm' | b's' | b'-')) {
                        return None;
                    }
                    self.open_groups.push(None);
                    return Some(());
                }
                _ => return None,
            }
        }
        self.open_groups.push(Some(self.groups.len()));
        self.groups.push(CapturingGroup {
            name,
            may_be_cased: false,
        });
        Some(())
    }

    fn scan_group_name(&mut self) -> Option<&'a str> {
        // Different escapes can spell the same name.
        self.read_until('>').filter(|name| !name.contains('\\'))
    }

    /// Reads what follows a backslash outside of a character class.
    fn scan_escape(&mut self) -> Option<()> {
        match self.next()? {
            // These match the same characters with the `i` flag, except with the `u` or `v` flag
            // where `\w` also matches `ſ` and the Kelvin sign.
            'w' | 'W' if !self.mode.is_unicode() => self.mark_groups_as_cased(),
            'b' | 'B' if !self.mode.is_unicode() => {}
            'w' | 'W' | 'b' | 'B' => return None,
            'd' | 's' => {}
            'D' | 'S' => self.mark_groups_as_cased(),
            'k' => {
                if !self.eat('<') {
                    return None;
                }
                let name = self.scan_group_name()?;
                self.backreferences.push(Backreference::Name(name));
            }
            c @ '1'..='9' => {
                let mut number = c.to_digit(10)? as usize;
                while let Some(digit) = self.peek().and_then(|c| c.to_digit(10)) {
                    self.next();
                    number = number.checked_mul(10)?.checked_add(digit as usize)?;
                }
                self.backreferences.push(Backreference::Number(number));
            }
            c => {
                let c = self.scan_char_escape(c)?;
                self.check_literal(c)?;
            }
        }
        Some(())
    }

    /// Reads the end of an escape that stands for a single character, and that starts with a
    /// backslash and `c`.
    fn scan_char_escape(&mut self, c: char) -> Option<char> {
        match c {
            't' => Some('\t'),
            'n' => Some('\n'),
            'v' => Some('\u{b}'),
            'f' => Some('\u{c}'),
            'r' => Some('\r'),
            // A digit after `\0` makes it an octal escape.
            '0' if !self.peek().is_some_and(|c| c.is_ascii_digit()) => Some('\0'),
            'c' => {
                let letter = self.next().filter(char::is_ascii_alphabetic)?;
                char::from_u32(u32::from(letter) % 32)
            }
            'x' => self.scan_hex_digits(2),
            'u' if self.mode.is_unicode() && self.eat('{') => {
                let digits = self.read_until('}')?;
                if !digits.bytes().all(|digit| digit.is_ascii_hexdigit()) {
                    return None;
                }
                char::from_u32(u32::from_str_radix(digits, 16).ok()?)
            }
            'u' => self.scan_hex_digits(4),
            c if c.is_ascii_alphanumeric() => None,
            c => Some(c),
        }
    }

    fn scan_hex_digits(&mut self, count: usize) -> Option<char> {
        let mut value = 0;
        for _ in 0..count {
            value = value * 16 + self.next()?.to_digit(16)?;
        }
        // Surrogates aren't supported. `char::from_u32` rejects them.
        char::from_u32(value)
    }

    /// Reads what follows the `[` of a character class.
    fn scan_class(&mut self) -> Option<()> {
        let is_negated = self.eat('^');
        let first_element = self.elements.len();
        while !self.eat(']') {
            let start = self.position;
            let first = self.scan_class_atom()?;
            let Some(first) = first else {
                self.scan_class_strings()?;
                continue;
            };
            let first_range = self.range_from(start);
            if !self.eat('-') {
                self.push_element(first, first_range)?;
                continue;
            }
            let dash_range =
                TextRange::new(first_range.end(), TextSize::from(self.position as u32));
            if self.peek()? == ']' {
                self.push_element(first, first_range)?;
                self.push_element(ElementKind::Char('-'), dash_range)?;
                continue;
            }
            let start_of_second = self.position;
            let second = self.scan_class_atom()??;
            match (first, second) {
                (ElementKind::Char(min), ElementKind::Char(max)) => {
                    if min > max {
                        return None;
                    }
                    self.push_element(ElementKind::Range(min, max), self.range_from(start))?;
                }
                // Without the `u` or `v` flag, `[\w-a]` is the same as `[\w\-a]`.
                _ if !self.mode.is_unicode() => {
                    let second_range = self.range_from(start_of_second);
                    self.push_element(first, first_range)?;
                    self.push_element(ElementKind::Char('-'), dash_range)?;
                    self.push_element(second, second_range)?;
                }
                _ => return None,
            }
        }
        let class = first_element..self.elements.len();
        if is_negated
            || self
                .elements
                .get(class.clone())?
                .iter()
                .any(|element| element.kind.may_be_cased(self.mode))
        {
            self.mark_groups_as_cased();
        }
        self.classes.push(class);
        Some(())
    }

    /// Reads a single character or an escape in a character class.
    ///
    /// Returns `Some(None)` after reading the `\q{` of a list of strings.
    fn scan_class_atom(&mut self) -> Option<Option<ElementKind>> {
        let is_unicode_sets = self.mode == PatternMode::UnicodeSets;
        let kind = match self.next()? {
            '\\' => match self.next()? {
                'b' => ElementKind::Char('\u{8}'),
                'q' if is_unicode_sets => return self.eat('{').then_some(None),
                c => match ClassEscape::from_char(c) {
                    Some(escape) => ElementKind::Escape(escape),
                    None => ElementKind::Char(self.scan_char_escape(c)?),
                },
            },
            // Nested classes, intersections and subtractions aren't supported.
            '[' | '-' if is_unicode_sets => return None,
            '&' if is_unicode_sets && self.peek() == Some('&') => return None,
            c => ElementKind::Char(c),
        };
        Some(Some(kind))
    }

    /// Adds an element to the current character class.
    fn push_element(&mut self, kind: ElementKind, range: TextRange) -> Option<()> {
        let kind = match kind {
            // Without the `u` or `v` flag, such a character is two surrogates, which have no case.
            ElementKind::Char(c) if c.len_utf16() > 1 && !self.mode.is_unicode() => {
                ElementKind::Caseless
            }
            ElementKind::Range(_, end) if end.len_utf16() > 1 && !self.mode.is_unicode() => {
                return None;
            }
            kind => kind,
        };
        self.elements.push(ClassElement {
            kind,
            range,
            is_removable: true,
        });
        Some(())
    }

    /// Reads what follows the `\q{` of a list of strings, as in `[\q{a|bc}]`, and adds an element
    /// for each string.
    ///
    /// The range of an element includes the `|` before the string, so the first string can't be
    /// removed.
    fn scan_class_strings(&mut self) -> Option<()> {
        let mut is_first = true;
        let mut start = self.position;
        let mut kind = None;
        loop {
            let separator = self.position;
            let mut c = self.next()?;
            if c == '|' || c == '}' {
                self.elements.push(ClassElement {
                    kind: kind.take().unwrap_or(ElementKind::Caseless),
                    range: TextRange::new(
                        TextSize::from(start as u32),
                        TextSize::from(separator as u32),
                    ),
                    is_removable: !is_first,
                });
                if c == '}' {
                    return (self.peek()? != '-').then_some(());
                }
                is_first = false;
                start = separator;
                continue;
            }
            if c == '\\' {
                let escaped = self.next()?;
                c = if escaped == 'b' {
                    '\u{8}'
                } else {
                    self.scan_char_escape(escaped)?
                };
            }
            kind = match kind {
                None => Some(ElementKind::Char(c)),
                // Strings of several characters are only supported if they have no case.
                Some(previous) => {
                    if previous.may_be_cased(self.mode) || is_cased(c, self.mode) {
                        return None;
                    }
                    Some(ElementKind::Caseless)
                }
            };
        }
    }
}

/// Compares the elements of a character class with each other.
///
/// Returns `None` if the `i` flag changes the characters that the class matches.
fn compare_elements<'a>(
    elements: &'a [ClassElement],
    pattern: &str,
    mode: PatternMode,
) -> Option<Vec<ComparedElement<'a>>> {
    let mut elements: Vec<_> = elements
        .iter()
        .map(|element| ComparedElement::new(element, mode))
        .collect();
    if union(elements.iter().map(|element| &element.sets.sensitive))
        != union(elements.iter().map(|element| &element.sets.insensitive))
    {
        return None;
    }
    mark_covered_elements(&mut elements, ElementStatus::Duplicate);
    mark_covered_elements(&mut elements, ElementStatus::Redundant);
    restore_separators(&mut elements, pattern);
    Some(elements)
}

struct ComparedElement<'a> {
    element: &'a ClassElement,
    sets: CaseSets,
    status: ElementStatus,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ElementStatus {
    /// The `i` flag doesn't change what the element matches.
    CaseInvariant,
    /// The `i` flag changes what the element matches.
    CaseVariant,
    /// The other elements match the same characters, even without the `i` flag. Such an element
    /// stays in the class, because it isn't related to the flag.
    Duplicate,
    /// The other elements match the same characters, but only with the `i` flag.
    Redundant,
}

impl<'a> ComparedElement<'a> {
    fn new(element: &'a ClassElement, mode: PatternMode) -> Self {
        let sets = CaseSets::new(element.kind, mode);
        let status = if sets.is_case_variant() {
            ElementStatus::CaseVariant
        } else {
            ElementStatus::CaseInvariant
        };
        Self {
            element,
            sets,
            status,
        }
    }

    fn is_redundant(&self) -> bool {
        self.status == ElementStatus::Redundant
    }

    /// Returns `true` if this element counts when deciding whether another element is needed.
    fn covers_others(&self) -> bool {
        matches!(
            self.status,
            ElementStatus::CaseInvariant | ElementStatus::CaseVariant
        )
    }

    fn text<'p>(&self, pattern: &'p str) -> &'p str {
        pattern
            .get::<Range<usize>>(self.element.range.into())
            .unwrap_or_default()
    }
}

/// Marks the elements whose characters are all matched by the other elements with `status`,
/// which is either [`ElementStatus::Duplicate`] or [`ElementStatus::Redundant`].
fn mark_covered_elements(elements: &mut [ComparedElement], status: ElementStatus) {
    let mut order: Vec<_> = elements
        .iter()
        .enumerate()
        .rev()
        .filter(|(_, element)| element.status == ElementStatus::CaseVariant)
        .filter(|(_, element)| status == ElementStatus::Duplicate || element.element.is_removable)
        .map(|(index, element)| (element.element.kind.removal_rank(), index))
        .collect();
    // The sort is stable: the last elements of each kind stay first.
    order.sort_by_key(|(rank, _)| *rank);
    for (_, index) in order {
        let (before, rest) = elements.split_at_mut(index);
        let Some((current, after)) = rest.split_first_mut() else {
            continue;
        };
        let others = before
            .iter()
            .chain(after.iter())
            .filter(|other| other.covers_others());
        let is_covered = if status == ElementStatus::Duplicate {
            let others = union(others.map(|other| &other.sets.sensitive));
            is_subset(&current.sets.sensitive, &others)
        } else {
            let others = union(others.map(|other| &other.sets.insensitive));
            is_subset(&current.sets.insensitive, &others)
        };
        if is_covered {
            current.status = status;
        }
    }
}

/// Keeps the redundant elements whose removal changes how the elements around them are parsed.
///
/// For example, removing `A-Z` from `[a-z_A-Z-~]` creates the range `_-~`.
fn restore_separators(elements: &mut [ComparedElement], pattern: &str) {
    let mut is_last = true;
    for index in (0..elements.len()).rev() {
        let (before, rest) = elements.split_at_mut(index);
        let Some(next) = rest.first().filter(|element| !element.is_redundant()) else {
            continue;
        };
        let next_is_last = std::mem::replace(&mut is_last, false);
        let Some((removed, before)) = before.split_last_mut() else {
            continue;
        };
        if !removed.is_redundant() {
            continue;
        }
        let mut kept = before
            .iter()
            .rev()
            .filter(|element| !element.is_redundant());
        let previous = kept.next();
        let previous_is_first = kept.next().is_none();

        let next = next.text(pattern);
        let changes_meaning = match previous {
            None => next.starts_with('^'),
            Some(previous) => {
                let is_range = matches!(previous.element.kind, ElementKind::Range(..));
                let previous = previous.text(pattern);
                let next_is_final_dash = next_is_last && next == "-";
                (next.starts_with('-') && !is_range && !next_is_final_dash)
                    || (previous == "-" && !previous_is_first)
                    || (previous.ends_with(r"\0") && next.starts_with(|c: char| c.is_ascii_digit()))
                    // The `v` flag reserves the repetition of punctuation characters.
                    || next
                        .starts_with(|c: char| c.is_ascii_punctuation() && previous.ends_with(c))
            }
        };
        if changes_meaning {
            removed.status = ElementStatus::CaseVariant;
        }
    }
}
