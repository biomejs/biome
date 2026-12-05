//! Utilities to analyze the patterns of JavaScript regular expressions.

use biome_unicode_table::{Dispatch, lookup_byte};

/// What happens to a pattern that is valid without the `u` flag once the flag is added.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum UnicodeModeCompatibility {
    /// The pattern is a syntax error in Unicode mode, or it uses syntax that
    /// isn't checked, such as `\p{L}`, modifiers, or non-ASCII group names.
    Invalid,
    /// The pattern is valid in Unicode mode, but it may match different strings
    /// because it contains surrogates, code point escapes, or a character class
    /// that has both a range and a character outside the BMP or an escape like `\d`.
    MayMatchDifferently,
    /// The pattern is valid in Unicode mode and has none of the syntax listed in
    /// [`Self::MayMatchDifferently`].
    Compatible,
}

impl UnicodeModeCompatibility {
    /// Checks a pattern, without its delimiters and flags, in a single pass.
    ///
    /// Unicode mode doesn't allow the web compatibility syntax of Annex B, such as
    /// lone quantifier brackets (`/{/`, `/]/`), identity escapes (`/\a/`), or
    /// character class escapes used as range endpoints (`/[\d-z]/`).
    pub(crate) fn from_pattern(pattern: &str) -> Self {
        let bytes = pattern.as_bytes();
        let at = |index: usize| bytes.get(index).copied();

        let mut may_match_differently = false;
        // Backreferences may precede their group, so they are checked at the end.
        let mut capturing_groups = 0;
        let mut max_backreference = 0;
        let mut has_named_groups = false;
        let mut has_named_backreference = false;
        // One bit per open group, set for lookarounds, above a sentinel bit.
        let mut groups = 1u128;
        let mut class: Option<CharacterClass> = None;
        let mut i = 0;
        while let Some(byte) = at(i) {
            if byte == b'\\' {
                let (atom, len) = match at(i + 1) {
                    Some(b'd' | b'D' | b's' | b'S' | b'w' | b'W') => (ClassAtom::Escape, 2),
                    Some(
                        byte @ (b'^' | b'$' | b'\\' | b'.' | b'*' | b'+' | b'?' | b'(' | b')'
                        | b'[' | b']' | b'{' | b'}' | b'|' | b'/'),
                    ) => (ClassAtom::Character(byte.into()), 2),
                    Some(b'-') if class.is_some() => (ClassAtom::Character('-'.into()), 2),
                    Some(b'b') => (ClassAtom::Character(0x08), 2),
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
                        i += 2;
                        continue;
                    }
                    Some(b'k') if class.is_none() => {
                        has_named_backreference = true;
                        i += 2;
                        continue;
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
                        i = end;
                        continue;
                    }
                    _ => return Self::Invalid,
                };
                if let Some(class) = &mut class
                    && !class.push(atom)
                {
                    return Self::Invalid;
                }
                i += len;
            } else if let Some(open_class) = &mut class {
                match byte {
                    b']' => {
                        may_match_differently |=
                            open_class.has_range && open_class.has_sensitive_atom;
                        class = None;
                        i += 1;
                    }
                    b'-' if open_class.can_start_range() && at(i + 1) != Some(b']') => {
                        open_class.start_range();
                        i += 1;
                    }
                    _ => {
                        let Some(character) = pattern[i..].chars().next() else {
                            break;
                        };
                        if !open_class.push(ClassAtom::Character(character.into())) {
                            return Self::Invalid;
                        }
                        i += character.len_utf8();
                    }
                }
            } else {
                match byte {
                    b'[' => {
                        class = Some(CharacterClass::default());
                        if at(i + 1) == Some(b'^') {
                            i += 1;
                        }
                    }
                    b'(' => {
                        let is_lookaround = match (at(i + 1), at(i + 2), at(i + 3)) {
                            (Some(b'?'), Some(b':'), _) => false,
                            (Some(b'?'), Some(b'=' | b'!'), _)
                            | (Some(b'?'), Some(b'<'), Some(b'=' | b'!')) => true,
                            (Some(b'?'), Some(b'<'), _) => {
                                let mut end = i + 3;
                                while at(end).is_some_and(|byte| {
                                    matches!(
                                        lookup_byte(byte),
                                        Dispatch::IDT
                                            | Dispatch::DOL
                                            | Dispatch::ZER
                                            | Dispatch::DIG
                                    )
                                }) {
                                    end += 1;
                                }
                                if end == i + 3 || at(end) != Some(b'>') {
                                    return Self::Invalid;
                                }
                                has_named_groups = true;
                                capturing_groups += 1;
                                i = end;
                                false
                            }
                            // Modifiers and other extensions
                            (Some(b'?'), _, _) => return Self::Invalid,
                            _ => {
                                capturing_groups += 1;
                                false
                            }
                        };
                        if groups.leading_zeros() == 0 {
                            return Self::Invalid;
                        }
                        groups = groups << 1 | u128::from(is_lookaround);
                    }
                    b')' => {
                        let is_lookaround = groups == 1 || groups & 1 == 1;
                        groups = (groups >> 1).max(1);
                        // Lookaheads can be quantified only without the `u` flag.
                        if is_lookaround && matches!(at(i + 1), Some(b'*' | b'+' | b'?' | b'{')) {
                            return Self::Invalid;
                        }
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
                        i = end;
                    }
                    b'}' | b']' => return Self::Invalid,
                    _ => {}
                }
                i += 1;
            }
        }

        if class.is_some()
            || max_backreference > capturing_groups
            || (has_named_backreference && !has_named_groups)
        {
            Self::Invalid
        } else if may_match_differently {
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

#[derive(Clone, Copy)]
enum ClassAtom {
    /// A single code point, which can be the endpoint of a range.
    Character(u32),
    /// A character class escape such as `\d`, which can't be the endpoint of a range.
    Escape,
}

/// Tracks the ranges of a character class while its content is read.
#[derive(Default)]
struct CharacterClass {
    /// The last atom, unless it's the end of a range.
    previous: Option<ClassAtom>,
    /// Whether the next atom is the end of a range starting with `previous`.
    in_range: bool,
    has_range: bool,
    /// Whether the class contains an escape like `\d` or a character outside the BMP.
    has_sensitive_atom: bool,
}

impl CharacterClass {
    fn can_start_range(&self) -> bool {
        self.previous.is_some() && !self.in_range
    }

    fn start_range(&mut self) {
        self.in_range = true;
        self.has_range = true;
    }

    /// Adds an atom. Returns `false` if it ends a range that is invalid in Unicode mode.
    fn push(&mut self, atom: ClassAtom) -> bool {
        self.has_sensitive_atom |= match atom {
            ClassAtom::Character(value) => value > 0xffff,
            ClassAtom::Escape => true,
        };
        if self.in_range {
            self.in_range = false;
            matches!(
                (self.previous.take(), atom),
                (Some(ClassAtom::Character(start)), ClassAtom::Character(end)) if start <= end
            )
        } else {
            self.previous = Some(atom);
            true
        }
    }
}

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
