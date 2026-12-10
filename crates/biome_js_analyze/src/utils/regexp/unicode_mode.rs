//! Utilities to analyze the patterns of JavaScript regular expressions.
//!
//! Without the `u` flag, a pattern matches UTF-16 code units, so a character
//! outside the BMP is matched as the two halves of a surrogate pair. In Unicode
//! mode, a pattern matches whole code points. A pattern keeps its meaning only if
//! it can neither consume half of a pair nor match the empty string between the
//! two halves, and if it doesn't rely on case mappings that differ between modes.

use biome_unicode_table::{Dispatch, lookup_byte};
use smallvec::{SmallVec, smallvec};

/// What happens to a pattern that is valid without the `u` flag once the flag is added.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum UnicodeModeCompatibility {
    /// The pattern is a syntax error in Unicode mode, or it uses syntax that
    /// isn't checked, such as `\p{L}`, modifiers, or non-ASCII group names.
    Invalid,
    /// The pattern is valid in Unicode mode, but it may match different strings
    /// or positions. For example, `/^.$/` matches an emoji only in Unicode mode.
    MayMatchDifferently,
    /// The pattern is valid in Unicode mode and matches the same strings at the
    /// same positions.
    Compatible,
}

impl UnicodeModeCompatibility {
    /// Checks a pattern, without its delimiters, in a single pass.
    ///
    /// Unicode mode doesn't allow the web compatibility syntax of Annex B, such as
    /// lone quantifier brackets (`/{/`, `/]/`), identity escapes (`/\a/`), or
    /// character class escapes used as range endpoints (`/[\d-z]/`).
    pub(crate) fn new(pattern: &str, flags: &str) -> Self {
        let bytes = pattern.as_bytes();
        let at = |index: usize| bytes.get(index).copied();

        let ignore_case = flags.contains('i');
        // With these flags, a search starts at `lastIndex`, which may be inside a
        // pair. Unicode mode then goes back to the start of the pair, where the
        // pattern may match if it starts with a pair or matches the empty string.
        let uses_last_index = flags.contains(['g', 'y']);
        let mut may_match_differently = false;
        // Backreferences may precede their group, so they are checked at the end.
        let mut capturing_groups = 0;
        let mut max_backreference = 0;
        let mut has_named_groups = false;
        let mut has_named_backreference = false;
        // The first group is the whole pattern.
        let mut groups: SmallVec<[Group; 8]> = smallvec![Group::new(GroupKind::Plain)];
        let mut class: Option<CharacterClass> = None;
        let mut i = 0;
        while let Some(byte) = at(i) {
            // Whether the term that ends at `i`, once it's read, can match the
            // empty string between the two halves of a surrogate pair, or
            // anywhere if the search can start inside a pair.
            let empty_in_pair;
            if byte == b'\\' {
                let (atom, len) = match at(i + 1) {
                    Some(byte @ (b'd' | b'D' | b's' | b'S' | b'w' | b'W')) => {
                        may_match_differently |= match byte {
                            b'D' | b'S' | b'W' => true,
                            // U+017F and U+212A are word characters only in Unicode mode.
                            b'w' => ignore_case,
                            _ => false,
                        };
                        (ClassAtom::Escape, 2)
                    }
                    Some(
                        byte @ (b'^' | b'$' | b'\\' | b'.' | b'*' | b'+' | b'?' | b'(' | b')'
                        | b'[' | b']' | b'{' | b'}' | b'|' | b'/'),
                    ) => (ClassAtom::Character(byte.into()), 2),
                    Some(b'-') if class.is_some() => (ClassAtom::Character('-'.into()), 2),
                    Some(b'b') if class.is_some() => (ClassAtom::Character(0x08), 2),
                    Some(b'b') => {
                        may_match_differently |= ignore_case;
                        // The halves of a pair aren't word characters.
                        (ClassAtom::Escape, 2)
                    }
                    Some(b't') => (ClassAtom::Character(0x09), 2),
                    Some(b'n') => (ClassAtom::Character(0x0a), 2),
                    Some(b'v') => (ClassAtom::Character(0x0b), 2),
                    Some(b'f') => (ClassAtom::Character(0x0c), 2),
                    Some(b'r') => (ClassAtom::Character(0x0d), 2),
                    Some(b'0') if !is_digit(at(i + 2)) => (ClassAtom::Character(0), 2),
                    Some(b'c') => match at(i + 2) {
                        Some(letter) if letter.is_ascii_alphabetic() => {
                            (ClassAtom::Character(u32::from(letter) % 32), 3)
                        }
                        _ => return Self::Invalid,
                    },
                    Some(b'x') => match bytes.get(i + 2..i + 4).and_then(parse_hex) {
                        Some(value) => (ClassAtom::Character(value), 4),
                        None => return Self::Invalid,
                    },
                    Some(b'u') => match parse_unicode_escape(&bytes[i..]) {
                        Some((value, len)) => {
                            // `\uXXXX` has the same meaning in both modes
                            // unless it's a surrogate.
                            may_match_differently |=
                                at(i + 2) == Some(b'{') || len > 6 || is_surrogate(value);
                            (ClassAtom::Character(value), len)
                        }
                        None => return Self::Invalid,
                    },
                    Some(b'B') if class.is_none() => {
                        may_match_differently |= ignore_case;
                        // A boundary never occurs inside a pair, so this always matches there.
                        (ClassAtom::Escape, 2)
                    }
                    Some(b'k') if class.is_none() => {
                        has_named_backreference = true;
                        let end = skip_group_name(bytes, i + 2).unwrap_or_else(|| {
                            // The name is read as if it were a part of the pattern.
                            may_match_differently = true;
                            i + 2
                        });
                        (ClassAtom::Escape, end - i)
                    }
                    // A decimal escape is an octal escape without the `u` flag when
                    // it's in a class or refers to a missing group.
                    Some(b'1'..=b'9') if class.is_none() => {
                        let end = skip_digits(bytes, i + 1);
                        let group = bytes[i + 1..end].iter().fold(0usize, |group, digit| {
                            group
                                .saturating_mul(10)
                                .saturating_add(usize::from(digit - b'0'))
                        });
                        max_backreference = max_backreference.max(group);
                        (ClassAtom::Escape, end - i)
                    }
                    _ => return Self::Invalid,
                };
                empty_in_pair = match at(i + 1) {
                    Some(b'b') => uses_last_index,
                    // Backreferences match the empty string when their group didn't match.
                    Some(b'B' | b'k' | b'1'..=b'9') => true,
                    _ => false,
                };
                i += len;
                if let Some(class) = &mut class {
                    if !class.push(atom) {
                        return Self::Invalid;
                    }
                    continue;
                }
                if let ClassAtom::Character(value) = atom {
                    may_match_differently |= ignore_case && has_mode_dependent_case(value, value);
                }
            } else if let Some(open_class) = &mut class {
                match byte {
                    b']' => {
                        may_match_differently |= open_class.may_match_differently;
                        class = None;
                        i += 1;
                        empty_in_pair = false;
                    }
                    b'-' if open_class.can_start_range() && at(i + 1) != Some(b']') => {
                        open_class.in_range = true;
                        i += 1;
                        continue;
                    }
                    _ => {
                        let Some(character) = pattern[i..].chars().next() else {
                            break;
                        };
                        if !open_class.push(ClassAtom::Character(character.into())) {
                            return Self::Invalid;
                        }
                        i += character.len_utf8();
                        continue;
                    }
                }
            } else {
                match byte {
                    b'[' => {
                        class = Some(CharacterClass::new(ignore_case));
                        i += 1;
                        if at(i) == Some(b'^') {
                            may_match_differently = true;
                            i += 1;
                        }
                        continue;
                    }
                    b'(' => {
                        let kind = match (at(i + 1), at(i + 2), at(i + 3)) {
                            (Some(b'?'), Some(b':'), _) => {
                                i += 3;
                                GroupKind::Plain
                            }
                            (Some(b'?'), Some(b'='), _) => {
                                i += 3;
                                GroupKind::Lookaround
                            }
                            (Some(b'?'), Some(b'!'), _) => {
                                i += 3;
                                GroupKind::NegativeLookaround
                            }
                            (Some(b'?'), Some(b'<'), Some(b'=')) => {
                                i += 4;
                                GroupKind::Lookaround
                            }
                            (Some(b'?'), Some(b'<'), Some(b'!')) => {
                                i += 4;
                                GroupKind::NegativeLookaround
                            }
                            (Some(b'?'), Some(b'<'), _) => {
                                let Some(end) = skip_group_name(bytes, i + 2) else {
                                    return Self::Invalid;
                                };
                                has_named_groups = true;
                                capturing_groups += 1;
                                i = end;
                                GroupKind::Plain
                            }
                            // Modifiers and other extensions
                            (Some(b'?'), _, _) => return Self::Invalid,
                            _ => {
                                capturing_groups += 1;
                                i += 1;
                                GroupKind::Plain
                            }
                        };
                        groups.push(Group::new(kind));
                        continue;
                    }
                    b')' => {
                        let Some(group) = groups.pop() else {
                            return Self::Invalid;
                        };
                        i += 1;
                        // Lookaheads can be quantified only without the `u` flag.
                        if group.kind != GroupKind::Plain
                            && matches!(at(i), Some(b'*' | b'+' | b'?' | b'{'))
                        {
                            return Self::Invalid;
                        }
                        empty_in_pair = group.empty_in_pair()
                            || (group.kind == GroupKind::Lookaround && uses_last_index);
                    }
                    b'|' => {
                        if let Some(group) = groups.last_mut() {
                            group.start_alternative();
                        }
                        i += 1;
                        continue;
                    }
                    // The quantifier is taken into account with the term it applies to.
                    b'*' | b'+' | b'?' => {
                        i += 1;
                        continue;
                    }
                    b'{' => {
                        // A brace must start a valid quantifier in Unicode mode.
                        let min_end = skip_digits(bytes, i + 1);
                        let end = if at(min_end) == Some(b',') {
                            skip_digits(bytes, min_end + 1)
                        } else {
                            min_end
                        };
                        if min_end == i + 1 || at(end) != Some(b'}') {
                            return Self::Invalid;
                        }
                        i = end + 1;
                        continue;
                    }
                    b'}' | b']' => return Self::Invalid,
                    b'.' => {
                        may_match_differently = true;
                        i += 1;
                        empty_in_pair = false;
                    }
                    // Lines don't start or end inside a pair.
                    b'^' | b'$' => {
                        i += 1;
                        empty_in_pair = uses_last_index;
                    }
                    _ => {
                        let Some(character) = pattern[i..].chars().next() else {
                            break;
                        };
                        let value = u32::from(character);
                        i += character.len_utf8();
                        // Without the `u` flag, a quantifier applies only to the
                        // second half of a pair.
                        may_match_differently |= (value > 0xffff
                            && (uses_last_index
                                || matches!(at(i), Some(b'*' | b'+' | b'?' | b'{'))))
                            || (ignore_case && has_mode_dependent_case(value, value));
                        empty_in_pair = false;
                    }
                }
            }
            let Some(group) = groups.last_mut() else {
                return Self::Invalid;
            };
            group.alternative_empty_in_pair &= empty_in_pair || is_optional(bytes, i);
        }

        let [pattern_group] = groups.as_slice() else {
            return Self::Invalid;
        };
        if class.is_some()
            || max_backreference > capturing_groups
            || (has_named_backreference && !has_named_groups)
        {
            Self::Invalid
        } else if may_match_differently || pattern_group.empty_in_pair() {
            Self::MayMatchDifferently
        } else {
            Self::Compatible
        }
    }
}

/// Returns whether `byte` is an ASCII decimal digit.
pub(crate) fn is_digit(byte: Option<u8>) -> bool {
    byte.is_some_and(|byte| matches!(lookup_byte(byte), Dispatch::ZER | Dispatch::DIG))
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum GroupKind {
    Plain,
    Lookaround,
    NegativeLookaround,
}

/// Tracks whether a group can match the empty string between the two halves of
/// a surrogate pair. A group can if every term of one of its alternatives can.
struct Group {
    kind: GroupKind,
    /// Whether an alternative that has been entirely read can.
    previous_empty_in_pair: bool,
    /// Whether the terms read so far in the current alternative all can.
    alternative_empty_in_pair: bool,
}

impl Group {
    fn new(kind: GroupKind) -> Self {
        Self {
            kind,
            previous_empty_in_pair: false,
            alternative_empty_in_pair: true,
        }
    }

    fn start_alternative(&mut self) {
        self.previous_empty_in_pair |= self.alternative_empty_in_pair;
        self.alternative_empty_in_pair = true;
    }

    fn empty_in_pair(&self) -> bool {
        self.kind == GroupKind::NegativeLookaround
            || self.previous_empty_in_pair
            || self.alternative_empty_in_pair
    }
}

#[derive(Clone, Copy)]
enum ClassAtom {
    /// A single code point, which can be the endpoint of a range.
    Character(u32),
    /// An escape such as `\d`, which can't be the endpoint of a range.
    Escape,
}

/// Tracks the ranges of a character class while its content is read.
struct CharacterClass {
    ignore_case: bool,
    /// The last atom, unless it's the end of a range.
    previous: Option<ClassAtom>,
    /// Whether the next atom is the end of a range starting with `previous`.
    in_range: bool,
    /// Whether a character or a range may match differently in Unicode mode.
    may_match_differently: bool,
}

impl CharacterClass {
    fn new(ignore_case: bool) -> Self {
        Self {
            ignore_case,
            previous: None,
            in_range: false,
            may_match_differently: false,
        }
    }

    fn can_start_range(&self) -> bool {
        self.previous.is_some() && !self.in_range
    }

    /// Adds an atom. Returns `false` if it ends a range that is invalid in Unicode mode.
    fn push(&mut self, atom: ClassAtom) -> bool {
        let is_range_end = std::mem::take(&mut self.in_range);
        let start = if is_range_end {
            self.previous.take()
        } else {
            self.previous = Some(atom);
            Some(atom)
        };
        match (start, atom) {
            (Some(ClassAtom::Character(start)), ClassAtom::Character(end)) if start <= end => {
                self.may_match_differently |= end > 0xffff
                    || (start <= 0xdfff && end >= 0xd800)
                    || (self.ignore_case && has_mode_dependent_case(start, end));
                true
            }
            _ => !is_range_end,
        }
    }
}

/// Returns whether the term that ends at `index` is followed by a quantifier
/// that allows zero repetitions.
fn is_optional(bytes: &[u8], index: usize) -> bool {
    match bytes.get(index) {
        Some(b'*' | b'?') => true,
        Some(b'{') => {
            let end = skip_digits(bytes, index + 1);
            bytes[index + 1..end].iter().all(|digit| *digit == b'0')
        }
        _ => false,
    }
}

/// Returns the index after the group name, such as `<name>`, that starts at
/// `index`, or `None` if there is no name or if it has non-ASCII characters or escapes.
fn skip_group_name(bytes: &[u8], index: usize) -> Option<usize> {
    if bytes.get(index) != Some(&b'<') {
        return None;
    }
    let len = bytes[index + 1..].iter().position(|byte| {
        !matches!(
            lookup_byte(*byte),
            Dispatch::IDT | Dispatch::DOL | Dispatch::ZER | Dispatch::DIG
        )
    })?;
    let end = index + 1 + len;
    (len > 0 && bytes[end] == b'>').then_some(end + 1)
}

/// Returns whether a range contains a character that, with the `i` flag, matches
/// different characters in Unicode mode.
///
/// Unicode mode compares characters using simple case folding instead of
/// uppercase mapping. For example, `/k/iu` also matches the Kelvin sign.
fn has_mode_dependent_case(start: u32, end: u32) -> bool {
    let index = MODE_DEPENDENT_CASE_RANGES.partition_point(|range| range.1 < start);
    MODE_DEPENDENT_CASE_RANGES
        .get(index)
        .is_some_and(|range| range.0 <= end)
}

/// Sorted inclusive ranges of the characters for which simple case folding and
/// uppercase mapping don't equate the same characters. Ranges outside the BMP
/// cover the scripts that have case, including their unassigned characters.
const MODE_DEPENDENT_CASE_RANGES: &[(u32, u32)] = &[
    (0x004b, 0x004b),
    (0x0053, 0x0053),
    (0x006b, 0x006b),
    (0x0073, 0x0073),
    (0x00c5, 0x00c5),
    (0x00df, 0x00df),
    (0x00e5, 0x00e5),
    (0x017f, 0x017f),
    (0x0390, 0x0390),
    (0x0398, 0x0398),
    (0x03a9, 0x03a9),
    (0x03b0, 0x03b0),
    (0x03b8, 0x03b8),
    (0x03c9, 0x03c9),
    (0x03d1, 0x03d1),
    (0x03f4, 0x03f4),
    (0x1e9e, 0x1e9e),
    (0x1f80, 0x1faf),
    (0x1fb3, 0x1fb3),
    (0x1fbc, 0x1fbc),
    (0x1fc3, 0x1fc3),
    (0x1fcc, 0x1fcc),
    (0x1fd3, 0x1fd3),
    (0x1fe3, 0x1fe3),
    (0x1ff3, 0x1ff3),
    (0x1ffc, 0x1ffc),
    (0x2126, 0x2126),
    (0x212a, 0x212b),
    (0xfb05, 0xfb06),
    (0x0001_0400, 0x0001_044f),
    (0x0001_04b0, 0x0001_04fb),
    (0x0001_0570, 0x0001_05bc),
    (0x0001_0c80, 0x0001_0cf2),
    (0x0001_0d50, 0x0001_0d85),
    (0x0001_18a0, 0x0001_18df),
    (0x0001_6e40, 0x0001_6e7f),
    (0x0001_6ea0, 0x0001_6ed3),
    (0x0001_e900, 0x0001_e943),
];

fn skip_digits(bytes: &[u8], mut index: usize) -> usize {
    while is_digit(bytes.get(index).copied()) {
        index += 1;
    }
    index
}

/// Returns the value of hexadecimal digits, or `None` if there are none, if a
/// byte isn't a hexadecimal digit, or if the value isn't a code point.
fn parse_hex(digits: &[u8]) -> Option<u32> {
    if digits.is_empty() {
        return None;
    }
    digits.iter().try_fold(0, |value, &digit| {
        Some(value * 16 + char::from(digit).to_digit(16)?)
            .filter(|value| *value <= u32::from(char::MAX))
    })
}

/// Reads the `\uXXXX`, `\uXXXX\uXXXX`, or `\u{X}` escape at the start of `bytes`
/// as Unicode mode does. Returns its code point and its length.
///
/// Only surrogate pairs written with four-digit escapes form a single code point.
fn parse_unicode_escape(bytes: &[u8]) -> Option<(u32, usize)> {
    if bytes.get(2) == Some(&b'{') {
        let end = bytes.iter().position(|byte| *byte == b'}')?;
        return Some((parse_hex(bytes.get(3..end)?)?, end + 1));
    }
    let value = parse_hex(bytes.get(2..6)?)?;
    if (0xd800..=0xdbff).contains(&value)
        && bytes.get(6..8) == Some(br"\u")
        && let Some(low @ 0xdc00..=0xdfff) = bytes.get(8..12).and_then(parse_hex)
    {
        return Some((((value - 0xd800) << 10) + (low - 0xdc00) + 0x10000, 12));
    }
    Some((value, 6))
}

fn is_surrogate(value: u32) -> bool {
    (0xd800..=0xdfff).contains(&value)
}

#[cfg(test)]
mod tests {
    use super::MODE_DEPENDENT_CASE_RANGES;

    #[test]
    fn mode_dependent_case_ranges_are_sorted() {
        for range in MODE_DEPENDENT_CASE_RANGES {
            assert!(range.0 <= range.1, "{range:x?} is reversed");
        }
        for ranges in MODE_DEPENDENT_CASE_RANGES.windows(2) {
            assert!(ranges[0].1 < ranges[1].0, "{ranges:x?} are out of order");
        }
    }
}
