use biome_unicode_table::{Dispatch, lookup_byte};

pub(crate) fn is_regex_digit(byte: Option<u8>) -> bool {
    byte.is_some_and(|byte| matches!(lookup_byte(byte), Dispatch::ZER | Dispatch::DIG))
}

/// Conservatively checks, in a single pass, that a pattern valid without the
/// `u` flag is also valid with it. This variant rejects escapes that Unicode
/// mode reinterprets, even when the resulting pattern is syntactically valid.
pub(crate) fn is_valid_unicode_pattern(pattern: &str) -> bool {
    is_valid_unicode_pattern_with_mode(pattern, false)
}

/// Conservatively checks, in a single pass, that a pattern valid without the
/// `u` flag is also valid with it. This variant only checks syntax and permits
/// Unicode mode to reinterpret escapes.
pub(crate) fn is_valid_unicode_pattern_syntax(pattern: &str) -> bool {
    is_valid_unicode_pattern_with_mode(pattern, true)
}

/// Conservatively checks, in a single pass, that a pattern valid without the
/// `u` flag is also valid with it. If `allow_semantic_changes` is false,
/// escapes that Unicode mode reinterprets are rejected even when they are
/// syntactically valid.
///
/// Unicode mode doesn't allow the web compatibility syntax of Annex B, such as
/// lone quantifier brackets (`/{/`, `/]/`), identity escapes (`/\a/`), or
/// character class escapes used as range endpoints (`/[\d-z]/`).
/// When in doubt, this function returns `false`.
fn is_valid_unicode_pattern_with_mode(pattern: &str, allow_semantic_changes: bool) -> bool {
    let bytes = pattern.as_bytes();
    let at = |index: usize| bytes.get(index).copied();
    let skip_digits = |mut index: usize| {
        while is_regex_digit(at(index)) {
            index += 1;
        }
        index
    };

    // Backreferences may precede their group, so they are checked at the end.
    let mut capturing_groups = 0;
    let mut max_backreference = 0;
    let mut has_named_groups = false;
    let mut has_named_backreference = false;
    // One bit per open group, set for lookarounds, above a sentinel bit.
    let mut groups = 1u128;
    // Whether the current character class contains an endpoint that may
    // change or be invalid in Unicode mode, and whether it contains a range.
    let mut in_class = false;
    let mut class_has_unsafe_endpoint = false;
    let mut class_has_range = false;
    let mut class_start = 0;
    let mut i = 0;
    while let Some(byte) = at(i) {
        if byte == b'\\' {
            match at(i + 1) {
                Some(b'd' | b'D' | b's' | b'S' | b'w' | b'W') => {
                    class_has_unsafe_endpoint = true;
                    i += 1;
                }
                Some(
                    b'^' | b'$' | b'\\' | b'.' | b'*' | b'+' | b'?' | b'(' | b')' | b'[' | b']'
                    | b'{' | b'}' | b'|' | b'/' | b'b' | b'f' | b'n' | b'r' | b't' | b'v',
                ) => i += 1,
                Some(b'B') if !in_class => i += 1,
                Some(b'-') if in_class => i += 1,
                Some(b'k') if !in_class => {
                    has_named_backreference = true;
                    i += 1;
                }
                Some(b'0') if !is_regex_digit(at(i + 2)) => i += 1,
                // A decimal escape is an octal escape without the `u` flag when
                // it's in a class or refers to a missing group.
                Some(b'1'..=b'9') if !in_class => {
                    let mut group = 0usize;
                    while is_regex_digit(at(i + 1)) {
                        i += 1;
                        group = group
                            .saturating_mul(10)
                            .saturating_add(usize::from(bytes[i] - b'0'));
                    }
                    max_backreference = max_backreference.max(group);
                }
                Some(b'c') if at(i + 2).is_some_and(|byte| byte.is_ascii_alphabetic()) => i += 2,
                Some(b'x')
                    if bytes
                        .get(i + 2..i + 4)
                        .is_some_and(|hex| hex.iter().all(u8::is_ascii_hexdigit)) =>
                {
                    i += 3;
                }
                Some(b'u') => {
                    if allow_semantic_changes && at(i + 2) == Some(b'{') {
                        let mut end = i + 3;
                        let mut value = 0u32;
                        while let Some(digit) =
                            at(end).and_then(|byte| char::from(byte).to_digit(16))
                        {
                            value = value.saturating_mul(16).saturating_add(digit);
                            end += 1;
                        }
                        if end == i + 3 || at(end) != Some(b'}') || value > 0x10_ffff {
                            return false;
                        }
                        if in_class {
                            class_has_unsafe_endpoint = true;
                        }
                        i = end;
                    } else {
                        let value = bytes.get(i + 2..i + 6).and_then(|hex| {
                            hex.iter().try_fold(0, |value, &digit| {
                                Some(value * 16 + char::from(digit).to_digit(16)?)
                            })
                        });
                        // Surrogate pairs are combined into a single code point in Unicode mode.
                        match value {
                            Some(value)
                                if allow_semantic_changes
                                    || !(0xd800..=0xdfff).contains(&value) =>
                            {
                                if allow_semantic_changes
                                    && in_class
                                    && (0xd800..=0xdfff).contains(&value)
                                {
                                    class_has_unsafe_endpoint = true;
                                }
                                i += 5;
                            }
                            _ => return false,
                        }
                    }
                }
                _ => return false,
            }
        } else if in_class {
            match byte {
                b']' => {
                    if class_has_unsafe_endpoint && class_has_range {
                        return false;
                    }
                    in_class = false;
                }
                b'-' if i > class_start && at(i + 1) != Some(b']') => class_has_range = true,
                // The first byte of a character outside the BMP
                0xf0.. => class_has_unsafe_endpoint = true,
                _ => {}
            }
        } else {
            match byte {
                b'[' => {
                    in_class = true;
                    class_has_unsafe_endpoint = false;
                    class_has_range = false;
                    class_start = if at(i + 1) == Some(b'^') {
                        i + 2
                    } else {
                        i + 1
                    };
                    i = class_start - 1;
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
                                    Dispatch::IDT | Dispatch::DOL | Dispatch::ZER | Dispatch::DIG
                                )
                            }) {
                                end += 1;
                            }
                            if end == i + 3 || at(end) != Some(b'>') {
                                return false;
                            }
                            has_named_groups = true;
                            capturing_groups += 1;
                            i = end;
                            false
                        }
                        // Modifiers and other extensions
                        (Some(b'?'), _, _) => return false,
                        _ => {
                            capturing_groups += 1;
                            false
                        }
                    };
                    if groups.leading_zeros() == 0 {
                        return false;
                    }
                    groups = groups << 1 | u128::from(is_lookaround);
                }
                b')' => {
                    let is_lookaround = groups == 1 || groups & 1 == 1;
                    groups = (groups >> 1).max(1);
                    // Lookaheads can be quantified only without the `u` flag.
                    if is_lookaround && matches!(at(i + 1), Some(b'*' | b'+' | b'?' | b'{')) {
                        return false;
                    }
                }
                b'{' => {
                    // A brace must start a valid quantifier in Unicode mode.
                    let min_end = skip_digits(i + 1);
                    let end = if at(min_end) == Some(b',') {
                        skip_digits(min_end + 1)
                    } else {
                        min_end
                    };
                    if min_end == i + 1 || at(end) != Some(b'}') {
                        return false;
                    }
                    i = end;
                }
                b'}' | b']' => return false,
                _ => {}
            }
        }
        i += 1;
    }
    !in_class
        && max_backreference <= capturing_groups
        && (has_named_groups || !has_named_backreference)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn syntax_mode_checks_unicode_validity() {
        assert!(is_valid_unicode_pattern_syntax(r"[\uD83D\uDC4D]"));
        assert!(is_valid_unicode_pattern_syntax(r"\u{41}"));
        assert!(!is_valid_unicode_pattern_syntax(r"\u{110000}"));
        assert!(!is_valid_unicode_pattern_syntax(r"[x]{$"));
        assert!(!is_valid_unicode_pattern_syntax(r"[\uD83D\uDE00-\uDE01]"));
    }

    #[test]
    fn semantic_mode_rejects_reinterpreted_escapes() {
        assert!(is_valid_unicode_pattern(r"foo"));
        assert!(!is_valid_unicode_pattern(r"\u{41}"));
        assert!(!is_valid_unicode_pattern(r"\uD83D\uDC4D"));
    }
}
