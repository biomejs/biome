//! Identify string case and convert to various string cases.

#![deny(clippy::use_self)]

use std::{borrow::Cow, cmp::Ordering, ffi::OsStr};

use caseless::Caseless;

#[cfg(feature = "biome_rowan")]
pub mod comparable_token;

/// Represents the case of a string.
///
/// Note that some cases are supersets of others.
/// For example, a name in [Case::Lower] is also in [Case::Camel], [Case::Kebab] , and [Case::Snake].
/// Thus [Case::Camel], [Case::Kebab], and [Case::Snake] are superset of [Case::Lower].
/// `Case::Unknown` is a superset of all [Case].
///
/// The relation between cases is depicted in the following diagram.
/// The arrow means "is subset of".
///
/// ```svgbob
///                     ┌──► Pascal ────────────┐
/// NumberableCapital ──┤                       │
///                     └──► Upper ─► Constant ─┤
///                                             ├──► Unknown
///                     ┌──► Camel ─────────────┤
///         ┌──► Lower ─┤                       │
///         │           └──► Kebab ─────────────┤
/// Number ─┤           │                       │
///         │           └──► Snake ─────────────┤
///         │                                   │
///         └──► Uni ───────────────────────────┘
/// ```
///
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq, PartialOrd, Ord)]
#[repr(u16)]
pub enum Case {
    /// ASCII numbers
    Number = 1 << 0,
    /// Alphanumeric Characters that cannot be in lowercase or uppercase (numbers and syllabary)
    Uni = Self::Number as u16 | (1 << 1),
    /// A, B1, C42
    NumberableCapital = 1 << 2,
    /// UPPERCASE
    Upper = Self::NumberableCapital as u16 | (1 << 3),
    // CONSTANT_CASE
    Constant = Self::Upper as u16 | (1 << 4),
    /// PascalCase
    Pascal = Self::NumberableCapital as u16 | (1 << 5),
    /// lowercase
    Lower = Self::Number as u16 | (1 << 6),
    /// snake_case
    Snake = Self::Lower as u16 | (1 << 7),
    /// kebab-case
    Kebab = Self::Lower as u16 | (1 << 8),
    // camelCase
    Camel = Self::Lower as u16 | (1 << 9),
    /// Unknown case
    #[default]
    Unknown = Self::Camel as u16
        | Self::Kebab as u16
        | Self::Snake as u16
        | Self::Pascal as u16
        | Self::Constant as u16
        | Self::Uni as u16
        | (1 << 10),
}

impl Case {
    /// Returns the [Case] of `value`.
    ///
    /// If `strict` is `true`, then two consecutive uppercase characters are not
    /// allowed in camelCase and PascalCase.
    /// For instance, `HTTPServer` is not considered in _PascalCase_ when `strict` is `true`.
    ///
    /// A figure is considered both uppercase and lowercase.
    /// Thus, `V8_ENGINE` is in _CONSTANt_CASE_ and `V8Engine` is in _PascalCase_.
    ///
    /// ```
    /// use biome_string_case::Case;
    ///
    /// assert_eq!(Case::identify("aHttpServer", /* no effect */ true), Case::Camel);
    /// assert_eq!(Case::identify("aHTTPServer", true), Case::Unknown);
    /// assert_eq!(Case::identify("aHTTPServer", false), Case::Camel);
    /// assert_eq!(Case::identify("v8Engine", /* no effect */ true), Case::Camel);
    ///
    /// assert_eq!(Case::identify("HTTP_SERVER", /* no effect */ true), Case::Constant);
    /// assert_eq!(Case::identify("V8_ENGINE", /* no effect */ true), Case::Constant);
    ///
    /// assert_eq!(Case::identify("http-server", /* no effect */ true), Case::Kebab);
    ///
    /// assert_eq!(Case::identify("httpserver", /* no effect */ true), Case::Lower);
    ///
    /// assert_eq!(Case::identify("T", /* no effect */ true), Case::NumberableCapital);
    /// assert_eq!(Case::identify("T1", /* no effect */ true), Case::NumberableCapital);
    ///
    /// assert_eq!(Case::identify("HttpServer", /* no effect */ true), Case::Pascal);
    /// assert_eq!(Case::identify("HTTPServer", true), Case::Unknown);
    /// assert_eq!(Case::identify("HTTPServer", false), Case::Pascal);
    /// assert_eq!(Case::identify("V8Engine", /* no effect */ true), Case::Pascal);
    ///
    /// assert_eq!(Case::identify("http_server", /* no effect */ true), Case::Snake);
    ///
    /// assert_eq!(Case::identify("HTTPSERVER", /* no effect */ true), Case::Upper);
    ///
    /// assert_eq!(Case::identify("100", /* no effect */ true), Case::Number);
    /// assert_eq!(Case::identify("안녕하세요", /* no effect */ true), Case::Uni);
    ///
    /// assert_eq!(Case::identify("", /* no effect */ true), Case::Unknown);
    /// assert_eq!(Case::identify("_", /* no effect */ true), Case::Unknown);
    /// assert_eq!(Case::identify("안녕하세요abc", /* no effect */ true), Case::Unknown);
    /// ```
    pub fn identify(value: &str, strict: bool) -> Self {
        let mut chars = value.chars();
        let Some(first_char) = chars.next() else {
            return Self::Unknown;
        };
        let mut result = if first_char.is_lowercase() {
            Self::Lower
        } else if first_char.is_uppercase() {
            Self::NumberableCapital
        } else if first_char.is_ascii_digit() {
            Self::Number
        } else if first_char.is_alphanumeric() {
            Self::Uni
        } else {
            return Self::Unknown;
        };
        let mut previous_char = first_char;
        let mut has_consecutive_uppercase = false;
        for current_char in chars {
            result = match current_char {
                '-' => match result {
                    Self::Kebab | Self::Lower | Self::Number if previous_char != '-' => Self::Kebab,
                    _ => return Self::Unknown,
                },
                '_' => match result {
                    Self::Constant | Self::Snake if previous_char != '_' => result,
                    Self::NumberableCapital | Self::Upper => Self::Constant,
                    Self::Lower | Self::Number => Self::Snake,
                    _ => return Self::Unknown,
                },
                _ if current_char.is_uppercase() => {
                    has_consecutive_uppercase |= previous_char.is_uppercase();
                    match result {
                        Self::Camel | Self::Pascal if strict && has_consecutive_uppercase => {
                            return Self::Unknown;
                        }
                        Self::Camel | Self::Constant | Self::Pascal => result,
                        Self::Lower | Self::Number => Self::Camel,
                        Self::NumberableCapital | Self::Upper => Self::Upper,
                        _ => return Self::Unknown,
                    }
                }
                _ if current_char.is_lowercase() => match result {
                    Self::Number => Self::Lower,
                    Self::Camel | Self::Kebab | Self::Lower | Self::Snake => result,
                    Self::Pascal | Self::NumberableCapital => Self::Pascal,
                    Self::Upper if !strict || !has_consecutive_uppercase => Self::Pascal,
                    _ => return Self::Unknown,
                },
                '0'..='9' => result,
                _ if current_char.is_alphanumeric() => match result {
                    Self::Number | Self::Uni => Self::Uni,
                    _ => return Self::Unknown,
                },
                _ => return Self::Unknown,
            };
            previous_char = current_char;
        }
        // The last char cannot be a delimiter
        if matches!(previous_char, '-' | '_') {
            return Self::Unknown;
        }
        result
    }

    /// Convert `value` to the `self` [Case].
    ///
    /// ```
    /// use biome_string_case::Case;
    ///
    /// assert_eq!(Case::Camel.convert("Http_SERVER"), "httpServer");
    /// assert_eq!(Case::Camel.convert("v8-Engine"), "v8Engine");
    ///
    /// assert_eq!(Case::Constant.convert("HttpServer"), "HTTP_SERVER");
    /// assert_eq!(Case::Constant.convert("v8-Engine"), "V8_ENGINE");
    ///
    /// assert_eq!(Case::Kebab.convert("Http_SERVER"), "http-server");
    /// assert_eq!(Case::Kebab.convert("v8Engine"), "v8-engine");
    ///
    /// assert_eq!(Case::Lower.convert("Http_SERVER"), "httpserver");
    ///
    /// assert_eq!(Case::NumberableCapital.convert("LONG"), "L");
    ///
    /// assert_eq!(Case::Pascal.convert("http_SERVER"), "HttpServer");
    ///
    /// assert_eq!(Case::Snake.convert("HttpServer"), "http_server");
    ///
    /// assert_eq!(Case::Upper.convert("Http_SERVER"), "HTTPSERVER");
    /// ```
    pub fn convert(self, value: &str) -> String {
        if value.is_empty() || matches!(self, Self::Unknown | Self::Number) {
            return value.to_string();
        }
        let mut word_separator = matches!(self, Self::Pascal);
        let mut output = String::with_capacity(value.len());
        for ((i, current), next) in value
            .char_indices()
            .zip(value.chars().skip(1).map(Some).chain(Some(None)))
        {
            if !current.is_alphanumeric()
                || (matches!(self, Self::Uni) && (current.is_lowercase() || current.is_uppercase()))
            {
                word_separator = true;
                continue;
            }
            if let Some(next) = next
                && i != 0
                && current.is_uppercase()
                && next.is_lowercase()
            {
                word_separator = true;
            }
            if word_separator {
                match self {
                    Self::Camel
                    | Self::Lower
                    | Self::Number
                    | Self::NumberableCapital
                    | Self::Pascal
                    | Self::Unknown
                    | Self::Uni
                    | Self::Upper => (),
                    Self::Constant | Self::Snake => {
                        output.push('_');
                    }
                    Self::Kebab => {
                        output.push('-');
                    }
                }
            }
            match self {
                Self::Camel | Self::Pascal => {
                    if word_separator {
                        output.extend(current.to_uppercase())
                    } else {
                        output.extend(current.to_lowercase())
                    }
                }
                Self::Constant | Self::Upper => output.extend(current.to_uppercase()),
                Self::NumberableCapital => {
                    if i == 0 {
                        output.extend(current.to_uppercase());
                    }
                }
                Self::Kebab | Self::Snake | Self::Lower => output.extend(current.to_lowercase()),
                Self::Uni => output.extend(Some(current)),
                Self::Number | Self::Unknown => (),
            }
            word_separator = false;
            if let Some(next) = next
                && current.is_lowercase()
                && next.is_uppercase()
            {
                word_separator = true;
            }
        }
        output
    }
}

impl std::fmt::Display for Case {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let repr = match self {
            Self::Camel => "camelCase",
            Self::Constant => "CONSTANT_CASE",
            Self::Kebab => "kebab-case",
            Self::Lower => "lowercase",
            Self::Number => "number case",
            Self::NumberableCapital => "numberable capital case",
            Self::Pascal => "PascalCase",
            Self::Snake => "snake_case",
            Self::Uni => "unicase",
            Self::Unknown => "unknown case",
            Self::Upper => "UPPERCASE",
        };
        write!(f, "{repr}")
    }
}

/// Represents a set of cases.
///
/// An instance of [Cases] supports the binary operators `|` to unionize two sets or add a new [Case].
///
/// Note that some [Case] are already sets of [Case].
/// For example, [Case::Unknown] is a set that includes all [Case].
/// So adding [Case::Unknown] to a [Cases] will supersede all other cases.
///
/// A [Cases] is iterable.
/// A Cases iterator doesn't yield a [Case] that is covered by another [Case] in the set.
/// See [CasesIterator] for more details.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq, PartialOrd, Ord)]
pub struct Cases(u16);

impl Cases {
    /// Create an empty set.
    ///
    /// You can also obtain an empty alias using [Cases::default()].
    pub const fn empty() -> Self {
        Self(0)
    }

    /// Returns `true` if the set is empty.
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// Returns `true` if all cases of `other` are contained in the current set.
    ///
    /// ```
    /// use biome_string_case::{Cases, Case};
    ///
    /// let camel_or_kebab = (Case::Camel | Case::Kebab);
    ///
    /// assert!(camel_or_kebab.contains(Case::Camel));
    /// assert!(camel_or_kebab.contains(camel_or_kebab));
    /// ```
    pub fn contains(self, other: impl Into<Self>) -> bool {
        let other = other.into();
        self.0 & other.0 == other.0
    }
}

impl IntoIterator for Cases {
    type Item = Case;
    type IntoIter = CasesIterator;
    fn into_iter(self) -> Self::IntoIter {
        CasesIterator { rest: self }
    }
}

impl FromIterator<Case> for Cases {
    fn from_iter<T: IntoIterator<Item = Case>>(iter: T) -> Self {
        iter.into_iter()
            .fold(Self::empty(), |result, case| result | case)
    }
}

impl From<Case> for Cases {
    fn from(value: Case) -> Self {
        Self(value as u16)
    }
}

impl<Rhs: Into<Self>> core::ops::BitOr<Rhs> for Cases {
    type Output = Self;
    fn bitor(self, rhs: Rhs) -> Self::Output {
        Self(self.0 | rhs.into().0)
    }
}
impl core::ops::BitOr for Case {
    type Output = Cases;
    fn bitor(self, rhs: Self) -> Self::Output {
        Cases::from(self) | rhs
    }
}
impl<Rhs: Into<Self>> core::ops::BitOrAssign<Rhs> for Cases {
    fn bitor_assign(&mut self, rhs: Rhs) {
        self.0 |= rhs.into().0;
    }
}

/// An iterator of [Cases].
///
/// The iterator doesn't yield a [Case] that is covered by another [Case] in the iterated set.
/// For example, if the set includes [Case::Constant] and [Case::Upper],
/// the iterator only yields [Case::Constant] because [Case::Constant] covers [Case::Upper].
///
/// ```
/// use biome_string_case::{Cases, Case};
///
/// let cases = Case::Camel | Case::Kebab;
/// assert_eq!(cases.into_iter().collect::<Vec<_>>().as_slice(), &[Case::Camel, Case::Kebab]);
///
/// let cases = Case::Camel | Case::Kebab | Case::Lower;
/// assert_eq!(cases.into_iter().collect::<Vec<_>>().as_slice(), &[Case::Camel, Case::Kebab]);
/// ```
#[derive(Clone, Debug)]
pub struct CasesIterator {
    rest: Cases,
}
impl Iterator for CasesIterator {
    type Item = Case;

    fn next(&mut self) -> Option<Self::Item> {
        if self.rest.is_empty() {
            None
        } else {
            let leading_bit_index = 15u16 - (self.rest.0.leading_zeros() as u16);
            let case = LEADING_BIT_INDEX_TO_CASE[leading_bit_index as usize];
            self.rest.0 &= !(case as u16);
            Some(case)
        }
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        (0, Some(6))
    }
}
impl core::iter::FusedIterator for CasesIterator {}

const LEADING_BIT_INDEX_TO_CASE: [Case; 11] = [
    Case::Number,
    Case::Uni,
    Case::NumberableCapital,
    Case::Upper,
    Case::Constant,
    Case::Pascal,
    Case::Lower,
    Case::Snake,
    Case::Kebab,
    Case::Camel,
    Case::Unknown,
];

/// A collator defines an order between a set of characters.
///
/// This order may differ from their binary order.
/// This is often used to provide a more natural order for humans than the binary order represents.
pub trait Collator {
    type Char: PartialEq;

    /// Returns the weight of the character `c`.
    ///
    /// A character with a smaller weight than another one, is placed before in the collation order.
    fn weight(&self, c: &Self::Char) -> impl Ord;

    /// Returns the digit value if `c` is a numeric character.
    ///
    /// This allows the collator to compare numbers in a human way (e.g. `9` < `10`).
    fn as_digit(&self, c: &Self::Char) -> Option<impl Ord>;

    /// Returns an [Ordering] between `iter1` and `iter2`.
    fn cmp(
        &self,
        iter1: impl IntoIterator<Item = Self::Char>,
        iter2: impl IntoIterator<Item = Self::Char>,
    ) -> Ordering {
        let mut iter1 = iter1.into_iter();
        let mut iter2 = iter2.into_iter();
        let mut prev = None;
        loop {
            match (iter1.next(), iter2.next()) {
                (None, None) => {
                    // All characters of `iter1` and `iter2` are equal.
                    return Ordering::Equal;
                }
                (None, Some(_)) => {
                    // `iter1` is a prefix of `iter2`.
                    return Ordering::Less;
                }
                (Some(_), None) => {
                    // `iter2` is a prefix of `iter1`.
                    return Ordering::Greater;
                }
                (Some(c1), Some(c2)) if c1 == c2 => {
                    prev = Some(c1);
                    // For now, all characters of `iter1` and `iter2` are equal.
                }
                (Some(mut c1), Some(mut c2)) => {
                    let mut number_ordering = Ordering::Equal;
                    // Compare numbers
                    // We don't skip leading zeroes.
                    loop {
                        match (self.as_digit(&c1), self.as_digit(&c2)) {
                            (None, None) => {
                                if number_ordering == Ordering::Equal {
                                    // The numbers are equal, we have to compare `c1` and `c2` that are not digits.
                                    break;
                                }
                                return number_ordering;
                            }
                            (None, Some(_)) => {
                                // We consider that we compare numbers if they have at least one digit.
                                if prev.is_some_and(|c| self.as_digit(&c).is_some()) {
                                    // right has more digits than left.
                                    // Thus left is smaller than right.
                                    return Ordering::Less;
                                }
                                break;
                            }
                            (Some(_), None) => {
                                // We consider that we compare numbers if they have at least one digit.
                                if prev.is_some_and(|c| self.as_digit(&c).is_some()) {
                                    // left has more digits than right.
                                    // Thus left is larger than right.
                                    return Ordering::Greater;
                                }
                                break;
                            }
                            (Some(n1), Some(n2)) => {
                                // Even if `number_ordering` is not `Ordering::Equal`,
                                // we cannot return `number_ordering` because we have to check how many digits there are.
                                // If one has more digits, then it is larger than the other regardless of `number_ordering`.
                                // For example, `10` is larger than `9`, while `1` is smaller than `1`.
                                number_ordering = number_ordering.then(n1.cmp(&n2));
                            }
                        }
                        match (iter1.next(), iter2.next()) {
                            (None, None) => {
                                // left and right have the same number of digits.
                                // Thus, the order of the first digit correspond to their order.
                                return number_ordering;
                            }
                            (None, Some(c2)) => {
                                return if self.as_digit(&c2).is_some() {
                                    // right has more digits than left.
                                    // Thus, left is smaller than right.
                                    Ordering::Less
                                } else {
                                    // left and right have the same number of digits.
                                    number_ordering.then(Ordering::Less)
                                };
                            }
                            (Some(c1), None) => {
                                return if self.as_digit(&c1).is_some() {
                                    // left has more digits than right.
                                    // Thus, left is larger than right.
                                    Ordering::Greater
                                } else {
                                    // left and right have the same number of digits.
                                    number_ordering.then(Ordering::Greater)
                                };
                            }
                            (Some(next1), Some(next2)) => {
                                prev = Some(c1);
                                c1 = next1;
                                c2 = next2;
                            }
                        }
                    }
                    let ordering = self.weight(&c1).cmp(&self.weight(&c2));
                    if ordering != Ordering::Equal {
                        return ordering;
                    }
                    prev = Some(c1);
                }
            }
        }
    }
}

/// An ASCII collator defines an order between ASCII characters.
///
/// The order is extended at any byte value.
/// This order may differ from their binary order.
/// This is often used to provide a more natural order for humans than the binary order represents.
pub trait AsciiCollator {
    /// Weight of a given byte.
    /// The order between two bytes is defined by the order between their weights.
    /// Usually a byte that is not a valid ASCII character is mapped to itself.
    /// You may use [ascii_collation_weight_from] to create the weight table from the an ASCII collation table.
    const WEIGHTS: [u8; 256];

    /// Compare `s1` and `s2` using [self] as collator.
    fn cmp_str(&self, s1: &str, s2: &str) -> Ordering
    where
        Self: Collator<Char = u8>,
    {
        self.cmp(s1.bytes(), s2.bytes())
    }

    /// Compare `s1` and `s2` using [self] as collator.
    fn cmp_osstr(&self, s1: &OsStr, s2: &OsStr) -> Ordering
    where
        Self: Collator<Char = u8>,
    {
        self.cmp_bytes(s1.as_encoded_bytes(), s2.as_encoded_bytes())
    }

    /// Compare `s1` and `s2` using [self] as collator.
    fn cmp_bytes(&self, s1: &[u8], s2: &[u8]) -> Ordering
    where
        Self: Collator<Char = u8>,
    {
        self.cmp(s1.iter().copied(), s2.iter().copied())
    }
}
impl<C: AsciiCollator> Collator for C {
    type Char = u8;

    fn weight(&self, c: &Self::Char) -> impl Ord {
        // SAFETY: safe indexing because [Self::WEIGHTS] has exactly `u8::MAX` items.
        unsafe { *Self::WEIGHTS.get_unchecked(*c as usize) }
    }

    fn as_digit(&self, c: &Self::Char) -> Option<impl Ord> {
        c.is_ascii_digit().then_some(*c)
    }
}

/// Unicode collation for ASCII extracted from the CLDR (Common Locale Data Repository) root table.
pub struct CldrAsciiCollator;
impl CldrAsciiCollator {
    /// Unicode collation for ASCII extracted from the CLDR root table:
    /// <https://raw.githubusercontent.com/unicode-org/cldr/refs/heads/main/common/uca/allkeys_CLDR.txt>.
    /// See also <https://www.unicode.org/reports/tr35/tr35-collation.html#CLDR_Collation_Algorithm>.
    const COLLATION: [u8; 128] = [
        b'\0', 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x0e, 0x0f, 0x10, 0x11, 0x12, 0x13,
        0x14, 0x15, 0x16, 0x17, 0x18, 0x19, 0x1a, 0x1b, 0x1c, 0x1d, 0x1e, 0x1f, 0x7f, b'\t', b'\n',
        0x0b, 0x0c, b'\r', b' ', b'_', b'-', b',', b';', b':', b'!', b'?', b'.', b'\'', b'"', b'(',
        b')', b'[', b']', b'{', b'}', b'@', b'*', b'/', b'\\', b'&', b'#', b'%', b'`', b'^', b'+',
        b'<', b'=', b'>', b'|', b'~', b'$', b'0', b'1', b'2', b'3', b'4', b'5', b'6', b'7', b'8',
        b'9', b'A', b'a', b'B', b'b', b'C', b'c', b'D', b'd', b'E', b'e', b'F', b'f', b'G', b'g',
        b'H', b'h', b'I', b'i', b'J', b'j', b'K', b'k', b'L', b'l', b'M', b'm', b'N', b'n', b'O',
        b'o', b'P', b'p', b'Q', b'q', b'R', b'r', b'S', b's', b'T', b't', b'U', b'u', b'V', b'v',
        b'W', b'w', b'X', b'x', b'Y', b'y', b'Z', b'z',
    ];
}
impl AsciiCollator for CldrAsciiCollator {
    const WEIGHTS: [u8; 256] = ascii_collation_weight_from(&Self::COLLATION);
}

/// Generate the collation weight table from an ASCII collation table.
/// The last 128 bytes are mapped to themselves.
pub const fn ascii_collation_weight_from(collation_table: &[u8; 128]) -> [u8; 256] {
    let mut result = [0u8; 256];
    let mut i = 0;
    while i < collation_table.len() {
        debug_assert!(
            result[collation_table[i] as usize] == 0,
            "A character appears twice in the collation table."
        );
        result[collation_table[i] as usize] = i as u8;
        i += 1;
    }
    while i < result.len() {
        result[i] = i as u8;
        i += 1;
    }
    result
}

pub trait StrLikeExtension: ToOwned {
    /// Compares lexicographically after folding ASCII uppercase letters to lowercase,
    /// without allocating. Non-ASCII bytes are compared unchanged.
    ///
    /// Binary search requires the slice to be sorted using this comparison function, which
    /// can differ from ordinary byte comparisons when entries contain uppercase letters.
    /// Duplicate matches follow the standard slice binary search behavior.
    ///
    /// ```
    /// use biome_string_case::StrLikeExtension;
    ///
    /// let names = ["Alpha", "beta", "GAMMA"];
    /// assert_eq!(names.binary_search_by(|name| name.cmp_ignore_ascii_case("BETA")), Ok(1));
    /// assert_eq!(names.binary_search_by(|name| name.cmp_ignore_ascii_case("delta")), Err(2));
    /// ```
    fn cmp_ignore_ascii_case(&self, other: &Self) -> Ordering;

    /// Returns the same value as String::to_lowercase. The only difference
    /// is that this functions returns ```Cow``` and does not allocate
    /// if the string is already in lowercase.
    fn to_ascii_lowercase_cow(&self) -> Cow<'_, Self>;

    /// Compare two strings using a natural ASCII order.
    ///
    /// Uppercase letters come first (e.g. `A` < `a` < `B` < `b`)
    /// and number are compared in a human way (e.g. `9` < `10`).
    fn ascii_nat_cmp(&self, other: &Self) -> Ordering;

    /// Compare two strings using lexicographically by their byte values.
    ///
    ///  This orders Unicode code points based on their positions in the code charts.
    fn lexicographic_cmp(&self, other: &Self) -> Ordering;

    /// Checks for a suffix without allocating, folding only ASCII letters.
    #[inline]
    fn ends_with_ignore_ascii_case(&self, suffix: &Self) -> bool
    where
        Self: AsRef<[u8]>,
    {
        let text = self.as_ref();
        let suffix = suffix.as_ref();
        let Some(start) = text.len().checked_sub(suffix.len()) else {
            return false;
        };
        text[start..].eq_ignore_ascii_case(suffix)
    }

    /// Returns `true` when `needle` appears anywhere inside `haystack`, treating
    /// uppercase and lowercase ASCII letters as equal. For example, searching for
    /// `"color"` inside `"backgroundColor"` returns `true`.
    ///
    /// Only ASCII letters are folded. Any other character (digits, punctuation,
    /// or non-ASCII letters like `É`) must match byte-for-byte.
    fn contains_ignore_ascii_case(&self, needle: &Self) -> bool;
}

pub trait StrOnlyExtension: ToOwned {
    /// Returns the same value as String::to_lowercase. The only difference
    /// is that this functions returns ```Cow``` and does not allocate
    /// if the string is already in lowercase.
    fn to_lowercase_cow(&self) -> Cow<'_, Self>;
    /// Returns Unicode case-folded text as a Cow, allocating only when needed.
    fn to_casefold_cow(&self) -> Cow<'_, Self>;
}

impl StrLikeExtension for str {
    #[inline]
    fn cmp_ignore_ascii_case(&self, other: &Self) -> Ordering {
        self.as_bytes().cmp_ignore_ascii_case(other.as_bytes())
    }

    fn to_ascii_lowercase_cow(&self) -> Cow<'_, Self> {
        let has_ascii_uppercase = self.bytes().any(|b| b.is_ascii_uppercase());
        if has_ascii_uppercase {
            #[expect(clippy::disallowed_methods)]
            Cow::Owned(self.to_ascii_lowercase())
        } else {
            Cow::Borrowed(self)
        }
    }

    fn ascii_nat_cmp(&self, other: &Self) -> Ordering {
        self.as_bytes().ascii_nat_cmp(other.as_bytes())
    }

    fn lexicographic_cmp(&self, other: &Self) -> Ordering {
        self.as_bytes().lexicographic_cmp(other.as_bytes())
    }

    fn contains_ignore_ascii_case(&self, needle: &Self) -> bool {
        let haystack = self.as_bytes();
        let needle = needle.as_bytes();
        if needle.is_empty() {
            return true;
        }
        if haystack.len() < needle.len() {
            return false;
        }
        haystack
            .windows(needle.len())
            .any(|window| window.eq_ignore_ascii_case(needle))
    }
}

impl StrOnlyExtension for str {
    fn to_lowercase_cow(&self) -> Cow<'_, Self> {
        let has_uppercase = self.chars().any(char::is_uppercase);
        if has_uppercase {
            #[expect(clippy::disallowed_methods)]
            Cow::Owned(self.to_lowercase())
        } else {
            Cow::Borrowed(self)
        }
    }

    fn to_casefold_cow(&self) -> Cow<'_, Self> {
        // Fast path: check if case folding changes anything without allocating
        let mut original = self.chars();
        let mut folded = self.chars().default_case_fold();

        let differs = loop {
            match (original.next(), folded.next()) {
                (None, None) => break false,
                (Some(o), Some(f)) if o == f => {}
                _ => break true,
            }
        };

        if differs {
            Cow::Owned(caseless::default_case_fold_str(self))
        } else {
            Cow::Borrowed(self)
        }
    }
}

impl StrLikeExtension for std::ffi::OsStr {
    #[inline]
    fn cmp_ignore_ascii_case(&self, other: &Self) -> Ordering {
        self.as_encoded_bytes()
            .cmp_ignore_ascii_case(other.as_encoded_bytes())
    }

    fn to_ascii_lowercase_cow(&self) -> Cow<'_, Self> {
        let has_ascii_uppercase = self
            .as_encoded_bytes()
            .iter()
            .any(|b| b.is_ascii_uppercase());
        if has_ascii_uppercase {
            #[expect(clippy::disallowed_methods)]
            Cow::Owned(self.to_ascii_lowercase())
        } else {
            Cow::Borrowed(self)
        }
    }

    fn ascii_nat_cmp(&self, other: &Self) -> Ordering {
        self.as_encoded_bytes()
            .ascii_nat_cmp(other.as_encoded_bytes())
    }

    fn lexicographic_cmp(&self, other: &Self) -> Ordering {
        self.as_encoded_bytes().cmp(other.as_encoded_bytes())
    }

    fn contains_ignore_ascii_case(&self, needle: &Self) -> bool {
        self.as_encoded_bytes()
            .contains_ignore_ascii_case(needle.as_encoded_bytes())
    }
}

impl StrLikeExtension for [u8] {
    #[inline]
    fn cmp_ignore_ascii_case(&self, other: &Self) -> Ordering {
        let mut left = self;
        let mut right = other;
        while let (Some((a, a_rest)), Some((b, b_rest))) = (
            left.split_first_chunk::<8>(),
            right.split_first_chunk::<8>(),
        ) {
            let a = lowercase_ascii_word(u64::from_be_bytes(*a));
            let b = lowercase_ascii_word(u64::from_be_bytes(*b));
            if a != b {
                return a.cmp(&b);
            }
            left = a_rest;
            right = b_rest;
        }
        left.iter()
            .map(u8::to_ascii_lowercase)
            .cmp(right.iter().map(u8::to_ascii_lowercase))
    }

    fn to_ascii_lowercase_cow(&self) -> Cow<'_, Self> {
        let has_ascii_uppercase = self.iter().any(|b| b.is_ascii_uppercase());
        if has_ascii_uppercase {
            Cow::Owned(self.to_ascii_lowercase())
        } else {
            Cow::Borrowed(self)
        }
    }

    fn ascii_nat_cmp(&self, other: &Self) -> Ordering {
        CldrAsciiCollator.cmp(self.iter().copied(), other.iter().copied())
    }

    fn lexicographic_cmp(&self, other: &Self) -> Ordering {
        self.iter().copied().cmp(other.iter().copied())
    }

    fn contains_ignore_ascii_case(&self, needle: &Self) -> bool {
        if needle.is_empty() {
            return true;
        }
        if self.len() < needle.len() {
            return false;
        }
        self.windows(needle.len())
            .any(|window| window.eq_ignore_ascii_case(needle))
    }
}

#[inline]
fn lowercase_ascii_word(word: u64) -> u64 {
    // Clear each high bit so additions cannot carry between byte lanes.
    // Adding 63 and 37 sets different high bits exactly for bytes in A..=Z.
    // Exclude non-ASCII bytes, then shift each matching high bit to the case bit.
    let low = word & 0x7f7f_7f7f_7f7f_7f7f;
    let uppercase = ((low + 0x3f3f_3f3f_3f3f_3f3f) ^ (low + 0x2525_2525_2525_2525))
        & !word
        & 0x8080_8080_8080_8080;
    word | (uppercase >> 2)
}

// TODO: Once trait-alias are stabilized it would be enough to `use` this trait instead of individual ones.
// https://doc.rust-lang.org/stable/unstable-book/language-features/trait-alias.html
pub trait StrExtension: StrOnlyExtension + StrLikeExtension {}
impl<T: StrOnlyExtension + StrLikeExtension> StrExtension for T {}

#[cfg(test)]
mod tests {
    use core::cmp::Ordering;
    use std::ffi::OsStr;

    use super::*;

    #[test]
    fn ends_with_ignore_ascii_case() {
        assert!("café.TS".ends_with_ignore_ascii_case("é.ts"));
        assert!(!"café".ends_with_ignore_ascii_case("É"));
        assert!(!"café".ends_with_ignore_ascii_case("e"));
        assert!(!"ts".ends_with_ignore_ascii_case(".ts"));
        assert!("".ends_with_ignore_ascii_case(""));
        assert!(b"ABC".as_slice().ends_with_ignore_ascii_case(b"bc"));
    }

    #[test]
    fn test_case_identify() {
        let no_effect = true;

        assert_eq!(Case::identify("100", no_effect), Case::Number);

        assert_eq!(Case::identify("aHttpServer", no_effect), Case::Camel);
        assert_eq!(Case::identify("aHTTPServer", true), Case::Unknown);
        assert_eq!(Case::identify("aHTTPServer", false), Case::Camel);
        assert_eq!(Case::identify("v8Engine", no_effect), Case::Camel);
        assert_eq!(Case::identify("2024Edition", no_effect), Case::Camel);

        assert_eq!(Case::identify("HTTP_SERVER", no_effect), Case::Constant);
        assert_eq!(Case::identify("V8_ENGINE", no_effect), Case::Constant);
        assert_eq!(Case::identify("2024_EDITION", no_effect), Case::Unknown);

        assert_eq!(Case::identify("http-server", no_effect), Case::Kebab);
        assert_eq!(Case::identify("2024-edition", no_effect), Case::Kebab);

        assert_eq!(Case::identify("httpserver", no_effect), Case::Lower);

        assert_eq!(Case::identify("T", no_effect), Case::NumberableCapital);
        assert_eq!(Case::identify("T1", no_effect), Case::NumberableCapital);

        assert_eq!(Case::identify("HttpServer", no_effect), Case::Pascal);
        assert_eq!(Case::identify("HTTPServer", true), Case::Unknown);
        assert_eq!(Case::identify("HTTPServer", false), Case::Pascal);
        assert_eq!(Case::identify("V8Engine", true), Case::Pascal);

        assert_eq!(Case::identify("http_server", no_effect), Case::Snake);
        assert_eq!(Case::identify("2024_edition", no_effect), Case::Snake);

        assert_eq!(Case::identify("HTTPSERVER", no_effect), Case::Upper);
        assert_eq!(Case::identify("2024EDITION", no_effect), Case::Unknown);

        assert_eq!(Case::identify("100안녕하세요", no_effect), Case::Uni);
        assert_eq!(Case::identify("안녕하세요", no_effect), Case::Uni);

        // Don't allow identifiers that starts/ends with a delimiter
        assert_eq!(Case::identify("-a", no_effect), Case::Unknown);
        assert_eq!(Case::identify("_a", no_effect), Case::Unknown);
        assert_eq!(Case::identify("a-", no_effect), Case::Unknown);
        assert_eq!(Case::identify("a_", no_effect), Case::Unknown);

        // Don't allow identifiers that use consecutive delimiters
        assert_eq!(Case::identify("a--a", no_effect), Case::Unknown);
        assert_eq!(Case::identify("a__a", no_effect), Case::Unknown);

        assert_eq!(Case::identify("", no_effect), Case::Unknown);
        assert_eq!(Case::identify("-", no_effect), Case::Unknown);
        assert_eq!(Case::identify("_", no_effect), Case::Unknown);
        assert_eq!(Case::identify("안녕하세요ABC", no_effect), Case::Unknown);
        assert_eq!(Case::identify("안녕하세요abc", no_effect), Case::Unknown);
        assert_eq!(Case::identify("안녕하세요_ABC", no_effect), Case::Unknown);
        assert_eq!(Case::identify("안녕하세요_abc", no_effect), Case::Unknown);
        assert_eq!(Case::identify("안녕하세요-abc", no_effect), Case::Unknown);
    }

    #[test]
    fn test_cases_contains() {
        // Individual cases
        assert!(Cases::from(Case::Unknown).contains(Case::Unknown));
        assert!(!Cases::from(Case::Camel).contains(Case::Unknown));
        assert!(!Cases::from(Case::Constant).contains(Case::Unknown));
        assert!(!Cases::from(Case::Kebab).contains(Case::Unknown));
        assert!(!Cases::from(Case::Lower).contains(Case::Unknown));
        assert!(!Cases::from(Case::NumberableCapital).contains(Case::Unknown));
        assert!(!Cases::from(Case::Pascal).contains(Case::Unknown));
        assert!(!Cases::from(Case::Snake).contains(Case::Unknown));
        assert!(!Cases::from(Case::Uni).contains(Case::Unknown));
        assert!(!Cases::from(Case::Upper).contains(Case::Unknown));

        assert!(Cases::from(Case::Unknown).contains(Case::Camel));
        assert!(Cases::from(Case::Camel).contains(Case::Camel));
        assert!(!Cases::from(Case::Constant).contains(Case::Camel));
        assert!(!Cases::from(Case::Kebab).contains(Case::Camel));
        assert!(!Cases::from(Case::Lower).contains(Case::Camel));
        assert!(!Cases::from(Case::NumberableCapital).contains(Case::Camel));
        assert!(!Cases::from(Case::Pascal).contains(Case::Camel));
        assert!(!Cases::from(Case::Snake).contains(Case::Camel));
        assert!(!Cases::from(Case::Uni).contains(Case::Camel));
        assert!(!Cases::from(Case::Upper).contains(Case::Camel));

        assert!(Cases::from(Case::Unknown).contains(Case::Constant));
        assert!(!Cases::from(Case::Camel).contains(Case::Constant));
        assert!(Cases::from(Case::Constant).contains(Case::Constant));
        assert!(!Cases::from(Case::Kebab).contains(Case::Constant));
        assert!(!Cases::from(Case::Lower).contains(Case::Constant));
        assert!(!Cases::from(Case::NumberableCapital).contains(Case::Constant));
        assert!(!Cases::from(Case::Pascal).contains(Case::Constant));
        assert!(!Cases::from(Case::Snake).contains(Case::Constant));
        assert!(!Cases::from(Case::Uni).contains(Case::Constant));
        assert!(!Cases::from(Case::Upper).contains(Case::Constant));

        assert!(Cases::from(Case::Unknown).contains(Case::Kebab));
        assert!(!Cases::from(Case::Camel).contains(Case::Kebab));
        assert!(!Cases::from(Case::Constant).contains(Case::Kebab));
        assert!(Cases::from(Case::Kebab).contains(Case::Kebab));
        assert!(!Cases::from(Case::Lower).contains(Case::Kebab));
        assert!(!Cases::from(Case::NumberableCapital).contains(Case::Kebab));
        assert!(!Cases::from(Case::Pascal).contains(Case::Kebab));
        assert!(!Cases::from(Case::Snake).contains(Case::Kebab));
        assert!(!Cases::from(Case::Uni).contains(Case::Kebab));
        assert!(!Cases::from(Case::Upper).contains(Case::Kebab));

        assert!(Cases::from(Case::Unknown).contains(Case::Lower));
        assert!(Cases::from(Case::Camel).contains(Case::Lower));
        assert!(!Cases::from(Case::Constant).contains(Case::Lower));
        assert!(Cases::from(Case::Kebab).contains(Case::Lower));
        assert!(Cases::from(Case::Lower).contains(Case::Lower));
        assert!(!Cases::from(Case::NumberableCapital).contains(Case::Lower));
        assert!(!Cases::from(Case::Pascal).contains(Case::Lower));
        assert!(Cases::from(Case::Snake).contains(Case::Lower));
        assert!(!Cases::from(Case::Uni).contains(Case::Lower));
        assert!(!Cases::from(Case::Upper).contains(Case::Lower));

        assert!(Cases::from(Case::Unknown).contains(Case::NumberableCapital));
        assert!(!Cases::from(Case::Camel).contains(Case::NumberableCapital));
        assert!(Cases::from(Case::Constant).contains(Case::NumberableCapital));
        assert!(!Cases::from(Case::Kebab).contains(Case::NumberableCapital));
        assert!(!Cases::from(Case::Lower).contains(Case::NumberableCapital));
        assert!(Cases::from(Case::NumberableCapital).contains(Case::NumberableCapital));
        assert!(Cases::from(Case::Pascal).contains(Case::NumberableCapital));
        assert!(!Cases::from(Case::Snake).contains(Case::NumberableCapital));
        assert!(!Cases::from(Case::Uni).contains(Case::NumberableCapital));
        assert!(Cases::from(Case::Upper).contains(Case::NumberableCapital));

        assert!(Cases::from(Case::Unknown).contains(Case::Pascal));
        assert!(!Cases::from(Case::Camel).contains(Case::Pascal));
        assert!(!Cases::from(Case::Constant).contains(Case::Pascal));
        assert!(!Cases::from(Case::Kebab).contains(Case::Pascal));
        assert!(!Cases::from(Case::Lower).contains(Case::Pascal));
        assert!(!Cases::from(Case::NumberableCapital).contains(Case::Pascal));
        assert!(Cases::from(Case::Pascal).contains(Case::Pascal));
        assert!(!Cases::from(Case::Snake).contains(Case::Pascal));
        assert!(!Cases::from(Case::Uni).contains(Case::Pascal));
        assert!(!Cases::from(Case::Upper).contains(Case::Pascal));

        assert!(Cases::from(Case::Unknown).contains(Case::Snake));
        assert!(!Cases::from(Case::Camel).contains(Case::Snake));
        assert!(!Cases::from(Case::Constant).contains(Case::Snake));
        assert!(!Cases::from(Case::Kebab).contains(Case::Snake));
        assert!(!Cases::from(Case::Lower).contains(Case::Snake));
        assert!(!Cases::from(Case::NumberableCapital).contains(Case::Snake));
        assert!(!Cases::from(Case::Pascal).contains(Case::Snake));
        assert!(Cases::from(Case::Snake).contains(Case::Snake));
        assert!(!Cases::from(Case::Uni).contains(Case::Snake));
        assert!(!Cases::from(Case::Upper).contains(Case::Snake));

        assert!(Cases::from(Case::Unknown).contains(Case::Uni));
        assert!(!Cases::from(Case::Camel).contains(Case::Uni));
        assert!(!Cases::from(Case::Constant).contains(Case::Uni));
        assert!(!Cases::from(Case::Kebab).contains(Case::Uni));
        assert!(!Cases::from(Case::Lower).contains(Case::Uni));
        assert!(!Cases::from(Case::NumberableCapital).contains(Case::Uni));
        assert!(!Cases::from(Case::Pascal).contains(Case::Uni));
        assert!(!Cases::from(Case::Snake).contains(Case::Uni));
        assert!(Cases::from(Case::Uni).contains(Case::Uni));
        assert!(!Cases::from(Case::Upper).contains(Case::Uni));

        assert!(Cases::from(Case::Unknown).contains(Case::Upper));
        assert!(!Cases::from(Case::Camel).contains(Case::Upper));
        assert!(Cases::from(Case::Constant).contains(Case::Upper));
        assert!(!Cases::from(Case::Kebab).contains(Case::Upper));
        assert!(!Cases::from(Case::Lower).contains(Case::Upper));
        assert!(!Cases::from(Case::NumberableCapital).contains(Case::Upper));
        assert!(!Cases::from(Case::Pascal).contains(Case::Upper));
        assert!(!Cases::from(Case::Snake).contains(Case::Upper));
        assert!(!Cases::from(Case::Uni).contains(Case::Upper));
        assert!(Cases::from(Case::Upper).contains(Case::Upper));

        // Set of cases
        assert!((Case::Camel | Case::Kebab | Case::Snake).contains(Case::Camel));
        assert!((Case::Camel | Case::Kebab | Case::Snake).contains(Case::Kebab));
        assert!((Case::Camel | Case::Kebab | Case::Snake).contains(Case::Snake));
        assert!((Case::Camel | Case::Kebab | Case::Snake).contains(Case::Lower));
        assert!(!(Case::Camel | Case::Kebab | Case::Snake).contains(Case::Unknown));
        assert!(!(Case::Camel | Case::Kebab | Case::Snake).contains(Case::Constant));
        assert!(!(Case::Camel | Case::Kebab | Case::Snake).contains(Case::Upper));
        assert!(!(Case::Camel | Case::Kebab | Case::Snake).contains(Case::NumberableCapital));
        assert!(!(Case::Camel | Case::Kebab | Case::Snake).contains(Case::Uni));

        assert!((Case::Constant | Case::Upper).contains(Case::Constant));
        assert!((Case::Constant | Case::Upper).contains(Case::Upper));
        assert!((Case::Constant | Case::Upper).contains(Case::NumberableCapital));
        assert!(!(Case::Constant | Case::Upper).contains(Case::Unknown));
        assert!(!(Case::Constant | Case::Upper).contains(Case::Camel));
        assert!(!(Case::Constant | Case::Upper).contains(Case::Kebab));
        assert!(!(Case::Constant | Case::Upper).contains(Case::Snake));
        assert!(!(Case::Constant | Case::Upper).contains(Case::Lower));
        assert!(!(Case::Constant | Case::Upper).contains(Case::Uni));
    }

    #[test]
    fn test_case_convert() {
        assert_eq!(Case::Camel.convert("camelCase"), "camelCase");
        assert_eq!(Case::Camel.convert("CONSTANT_CASE"), "constantCase");
        assert_eq!(Case::Camel.convert("kebab-case"), "kebabCase");
        assert_eq!(Case::Camel.convert("PascalCase"), "pascalCase");
        assert_eq!(Case::Camel.convert("snake_case"), "snakeCase");
        assert_eq!(Case::Camel.convert("Unknown_Style"), "unknownStyle");

        assert_eq!(Case::Constant.convert("camelCase"), "CAMEL_CASE");
        assert_eq!(Case::Constant.convert("CONSTANT_CASE"), "CONSTANT_CASE");
        assert_eq!(Case::Constant.convert("kebab-case"), "KEBAB_CASE");
        assert_eq!(Case::Constant.convert("PascalCase"), "PASCAL_CASE");
        assert_eq!(Case::Constant.convert("snake_case"), "SNAKE_CASE");
        assert_eq!(Case::Constant.convert("Unknown_Style"), "UNKNOWN_STYLE");

        assert_eq!(Case::Kebab.convert("camelCase"), "camel-case");
        assert_eq!(Case::Kebab.convert("CONSTANT_CASE"), "constant-case");
        assert_eq!(Case::Kebab.convert("kebab-case"), "kebab-case");
        assert_eq!(Case::Kebab.convert("PascalCase"), "pascal-case");
        assert_eq!(Case::Kebab.convert("snake_case"), "snake-case");
        assert_eq!(Case::Kebab.convert("Unknown_Style"), "unknown-style");

        assert_eq!(Case::Lower.convert("camelCase"), "camelcase");
        assert_eq!(Case::Lower.convert("CONSTANT_CASE"), "constantcase");
        assert_eq!(Case::Lower.convert("kebab-case"), "kebabcase");
        assert_eq!(Case::Lower.convert("PascalCase"), "pascalcase");
        assert_eq!(Case::Lower.convert("snake_case"), "snakecase");
        assert_eq!(Case::Lower.convert("Unknown_Style"), "unknownstyle");

        assert_eq!(Case::NumberableCapital.convert("LONG"), "L");

        assert_eq!(Case::Pascal.convert("camelCase"), "CamelCase");
        assert_eq!(Case::Pascal.convert("CONSTANT_CASE"), "ConstantCase");
        assert_eq!(Case::Pascal.convert("kebab-case"), "KebabCase");
        assert_eq!(Case::Pascal.convert("PascalCase"), "PascalCase");
        assert_eq!(Case::Pascal.convert("V8Engine"), "V8Engine");
        assert_eq!(Case::Pascal.convert("snake_case"), "SnakeCase");
        assert_eq!(Case::Pascal.convert("Unknown_Style"), "UnknownStyle");

        assert_eq!(Case::Snake.convert("camelCase"), "camel_case");
        assert_eq!(Case::Snake.convert("CONSTANT_CASE"), "constant_case");
        assert_eq!(Case::Snake.convert("kebab-case"), "kebab_case");
        assert_eq!(Case::Snake.convert("PascalCase"), "pascal_case");
        assert_eq!(Case::Snake.convert("snake_case"), "snake_case");
        assert_eq!(Case::Snake.convert("Unknown_Style"), "unknown_style");

        assert_eq!(Case::Upper.convert("camelCase"), "CAMELCASE");
        assert_eq!(Case::Upper.convert("CONSTANT_CASE"), "CONSTANTCASE");
        assert_eq!(Case::Upper.convert("kebab-case"), "KEBABCASE");
        assert_eq!(Case::Upper.convert("PascalCase"), "PASCALCASE");
        assert_eq!(Case::Upper.convert("snake_case"), "SNAKECASE");
        assert_eq!(Case::Upper.convert("Unknown_Style"), "UNKNOWNSTYLE");

        assert_eq!(Case::Uni.convert("안녕하세요"), "안녕하세요");
        assert_eq!(Case::Uni.convert("a안b녕c하_세D요E"), "안녕하세요");

        assert_eq!(Case::Unknown.convert("Unknown_Style"), "Unknown_Style");
    }

    #[test]
    fn test_cases_iter() {
        fn vec(value: impl Into<Cases>) -> Vec<Case> {
            value.into().into_iter().collect::<Vec<_>>()
        }

        assert_eq!(vec(Cases::empty()).as_slice(), &[]);
        assert_eq!(vec(Case::Unknown).as_slice(), &[Case::Unknown]);
        assert_eq!(vec(Case::Camel).as_slice(), &[Case::Camel]);
        assert_eq!(vec(Case::Kebab).as_slice(), &[Case::Kebab]);
        assert_eq!(vec(Case::Snake).as_slice(), &[Case::Snake]);
        assert_eq!(vec(Case::Lower).as_slice(), &[Case::Lower]);
        assert_eq!(vec(Case::Pascal).as_slice(), &[Case::Pascal]);
        assert_eq!(vec(Case::Constant).as_slice(), &[Case::Constant]);
        assert_eq!(vec(Case::Upper).as_slice(), &[Case::Upper]);
        assert_eq!(vec(Case::Uni).as_slice(), &[Case::Uni]);
        assert_eq!(vec(Case::Number).as_slice(), &[Case::Number]);
        assert_eq!(
            vec(Case::NumberableCapital).as_slice(),
            &[Case::NumberableCapital]
        );

        assert_eq!(
            vec(Case::Unknown | Case::Camel).as_slice(),
            &[Case::Unknown]
        );
        assert_eq!(
            vec(Case::Unknown | Case::Kebab).as_slice(),
            &[Case::Unknown]
        );
        assert_eq!(
            vec(Case::Unknown | Case::Snake).as_slice(),
            &[Case::Unknown]
        );
        assert_eq!(
            vec(Case::Unknown | Case::Lower).as_slice(),
            &[Case::Unknown]
        );
        assert_eq!(
            vec(Case::Unknown | Case::Pascal).as_slice(),
            &[Case::Unknown]
        );
        assert_eq!(
            vec(Case::Unknown | Case::Constant).as_slice(),
            &[Case::Unknown]
        );
        assert_eq!(
            vec(Case::Unknown | Case::Upper).as_slice(),
            &[Case::Unknown]
        );
        assert_eq!(
            vec(Case::Unknown | Case::NumberableCapital).as_slice(),
            &[Case::Unknown]
        );
        assert_eq!(vec(Case::Unknown | Case::Uni).as_slice(), &[Case::Unknown]);
        assert_eq!(
            vec(Case::Unknown | Case::Pascal | Case::Camel).as_slice(),
            &[Case::Unknown]
        );

        assert_eq!(vec(Case::Camel | Case::Lower).as_slice(), &[Case::Camel]);
        assert_eq!(vec(Case::Kebab | Case::Lower).as_slice(), &[Case::Kebab]);
        assert_eq!(vec(Case::Snake | Case::Lower).as_slice(), &[Case::Snake]);

        assert_eq!(vec(Case::Lower | Case::Number).as_slice(), &[Case::Lower]);
        assert_eq!(vec(Case::Camel | Case::Number).as_slice(), &[Case::Camel]);
        assert_eq!(vec(Case::Kebab | Case::Number).as_slice(), &[Case::Kebab]);
        assert_eq!(vec(Case::Snake | Case::Number).as_slice(), &[Case::Snake]);

        assert_eq!(
            vec(Case::Constant | Case::Upper).as_slice(),
            &[Case::Constant]
        );

        assert_eq!(
            vec(Case::Pascal | Case::NumberableCapital).as_slice(),
            &[Case::Pascal]
        );
        assert_eq!(
            vec(Case::Constant | Case::NumberableCapital).as_slice(),
            &[Case::Constant]
        );
        assert_eq!(
            vec(Case::Upper | Case::NumberableCapital).as_slice(),
            &[Case::Upper]
        );

        assert_eq!(
            vec(Case::Pascal | Case::Camel).as_slice(),
            &[Case::Camel, Case::Pascal]
        );
        assert_eq!(
            vec(Case::NumberableCapital | Case::Uni).as_slice(),
            &[Case::NumberableCapital, Case::Uni]
        );

        assert_eq!(
            vec(Case::Pascal
                | Case::Constant
                | Case::Camel
                | Case::Kebab
                | Case::Snake
                | Case::Uni)
            .as_slice(),
            &[
                Case::Camel,
                Case::Kebab,
                Case::Snake,
                Case::Pascal,
                Case::Constant,
                Case::Uni
            ]
        );
    }

    #[test]
    fn test_leading_bit_to_case() {
        for (i, case) in LEADING_BIT_INDEX_TO_CASE.iter().enumerate() {
            assert_eq!(i as u16, 15u16 - (*case as u16).leading_zeros() as u16)
        }
    }

    #[test]
    fn test_size_hint_upper_limit() {
        let mut cases = Cases::empty();
        let mut max_count = 0;
        for case in LEADING_BIT_INDEX_TO_CASE {
            let count = (cases | case).into_iter().count();
            if count >= max_count {
                cases |= case;
                max_count = count;
            }
        }
        assert_eq!(cases.into_iter().size_hint().1, Some(max_count));
    }

    #[test]
    fn to_ascii_lowercase_cow() {
        assert_eq!("test", "Test".to_ascii_lowercase_cow());
        assert_eq!(
            OsStr::new("test"),
            OsStr::new("Test").to_ascii_lowercase_cow()
        );
        assert_eq!(b"test", b"Test".to_ascii_lowercase_cow().as_ref());

        assert_eq!("test", "teSt".to_ascii_lowercase_cow());
        assert_eq!("te😀st", "te😀St".to_ascii_lowercase_cow());
        assert_eq!(
            OsStr::new("test"),
            OsStr::new("teSt").to_ascii_lowercase_cow()
        );
        assert_eq!(b"test", b"teSt".to_ascii_lowercase_cow().as_ref());

        assert!(matches!("test".to_ascii_lowercase_cow(), Cow::Borrowed(_)));
        assert!(matches!(
            OsStr::new("test").to_ascii_lowercase_cow(),
            Cow::Borrowed(_)
        ));
    }

    #[test]
    fn to_lowercase_cow() {
        assert_eq!("test", "Test".to_lowercase_cow());

        assert_eq!("test", "teSt".to_lowercase_cow());
        assert_eq!("te😀st", "te😀St".to_lowercase_cow());

        assert!(matches!("test".to_lowercase_cow(), Cow::Borrowed(_)));

        assert_eq!("ėest", "Ėest".to_lowercase_cow());

        assert_eq!("tešt", "teŠt".to_lowercase_cow());
        assert_eq!("te😀st", "te😀St".to_lowercase_cow());

        assert!(matches!("tešt".to_lowercase_cow(), Cow::Borrowed(_)));
    }

    #[test]
    fn to_casefold_cow() {
        assert_eq!("ss", "ẞ".to_casefold_cow());
        assert_eq!("ss", "ß".to_casefold_cow());
        assert!(matches!("test".to_casefold_cow(), Cow::Borrowed(_)));
    }

    #[test]
    fn collation_weight_unique() {
        for weight in 0..=255 {
            assert!(CldrAsciiCollator::WEIGHTS.contains(&weight));
        }
    }

    #[test]
    fn ascii_nat_ord() {
        assert_eq!("".ascii_nat_cmp(""), Ordering::Equal);
        assert_eq!("a".ascii_nat_cmp(""), Ordering::Greater);
        assert_eq!("".ascii_nat_cmp("a"), Ordering::Less);

        assert_eq!("ab".ascii_nat_cmp("ab"), Ordering::Equal);
        assert_eq!("abc".ascii_nat_cmp("ab"), Ordering::Greater);
        assert_eq!("ab".ascii_nat_cmp("abc"), Ordering::Less);

        assert_eq!("A".ascii_nat_cmp("a"), Ordering::Less);
        assert_eq!("a".ascii_nat_cmp("B"), Ordering::Less);

        assert_eq!("9".ascii_nat_cmp("10"), Ordering::Less);
        assert_eq!("10".ascii_nat_cmp("10"), Ordering::Equal);
        assert_eq!("10".ascii_nat_cmp("9"), Ordering::Greater);
        assert_eq!("09".ascii_nat_cmp("10"), Ordering::Less);
        assert_eq!("a00".ascii_nat_cmp("a01"), Ordering::Less);
        assert_eq!("a00b".ascii_nat_cmp("a01b"), Ordering::Less);

        assert_eq!("a10".ascii_nat_cmp("a009"), Ordering::Less);

        assert_eq!("1a".ascii_nat_cmp("9"), Ordering::Less);
        assert_eq!("9".ascii_nat_cmp("1a"), Ordering::Greater);

        assert_eq!("0".ascii_nat_cmp("a"), Ordering::Less);
    }
}

#[cfg(test)]
mod contains_ignore_ascii_case_str {
    use super::StrLikeExtension;

    #[test]
    fn matches_exactly() {
        assert!("color".contains_ignore_ascii_case("color"));
    }

    #[test]
    fn matches_at_start() {
        assert!("colorScheme".contains_ignore_ascii_case("color"));
    }

    #[test]
    fn matches_at_end() {
        assert!("backgroundcolor".contains_ignore_ascii_case("color"));
    }

    #[test]
    fn matches_in_the_middle() {
        assert!("myColorValue".contains_ignore_ascii_case("color"));
    }

    #[test]
    fn ignores_ascii_case() {
        assert!("backgroundColor".contains_ignore_ascii_case("color"));
        assert!("BACKGROUNDCOLOR".contains_ignore_ascii_case("color"));
        assert!("background".contains_ignore_ascii_case("GROUND"));
    }

    #[test]
    fn rejects_missing_needle() {
        assert!(!"padding".contains_ignore_ascii_case("color"));
    }

    #[test]
    fn empty_needle_always_matches() {
        assert!("anything".contains_ignore_ascii_case(""));
        assert!("".contains_ignore_ascii_case(""));
    }

    #[test]
    fn needle_longer_than_haystack() {
        assert!(!"hi".contains_ignore_ascii_case("hello"));
        assert!(!"".contains_ignore_ascii_case("color"));
    }

    #[test]
    fn non_ascii_is_not_case_folded() {
        assert!(!"café".contains_ignore_ascii_case("CAFÉ"));
        assert!("café".contains_ignore_ascii_case("café"));
    }

    #[test]
    fn punctuation_and_digits_must_match_exactly() {
        assert!("color-2".contains_ignore_ascii_case("COLOR-2"));
        assert!(!"color-2".contains_ignore_ascii_case("color_2"));
    }
}

#[cfg(test)]
mod contains_ignore_ascii_case_bytes {
    use super::StrLikeExtension;

    #[test]
    fn matches_exactly() {
        assert!(b"color".contains_ignore_ascii_case(b"color".as_slice()));
    }

    #[test]
    fn ignores_ascii_case() {
        assert!(b"backgroundColor".contains_ignore_ascii_case(b"color".as_slice()));
        assert!(b"BACKGROUNDCOLOR".contains_ignore_ascii_case(b"color".as_slice()));
        assert!(b"background".contains_ignore_ascii_case(b"GROUND".as_slice()));
    }

    #[test]
    fn rejects_missing_needle() {
        assert!(!b"padding".contains_ignore_ascii_case(b"color".as_slice()));
    }

    #[test]
    fn empty_needle_always_matches() {
        assert!(b"anything".contains_ignore_ascii_case(b"".as_slice()));
        assert!(b"".contains_ignore_ascii_case(b"".as_slice()));
    }

    #[test]
    fn needle_longer_than_haystack() {
        assert!(!b"hi".contains_ignore_ascii_case(b"hello".as_slice()));
        assert!(!b"".contains_ignore_ascii_case(b"color".as_slice()));
    }

    #[test]
    fn punctuation_and_digits_must_match_exactly() {
        assert!(b"color-2".contains_ignore_ascii_case(b"COLOR-2".as_slice()));
        assert!(!b"color-2".contains_ignore_ascii_case(b"color_2".as_slice()));
    }
}

#[cfg(test)]
mod contains_ignore_ascii_case_osstr {
    use std::ffi::OsStr;

    use super::StrLikeExtension;

    #[test]
    fn matches_exactly() {
        assert!(OsStr::new("color").contains_ignore_ascii_case(OsStr::new("color")));
    }

    #[test]
    fn ignores_ascii_case() {
        assert!(OsStr::new("backgroundColor").contains_ignore_ascii_case(OsStr::new("color")));
        assert!(OsStr::new("BACKGROUNDCOLOR").contains_ignore_ascii_case(OsStr::new("color")));
        assert!(OsStr::new("background").contains_ignore_ascii_case(OsStr::new("GROUND")));
    }

    #[test]
    fn rejects_missing_needle() {
        assert!(!OsStr::new("padding").contains_ignore_ascii_case(OsStr::new("color")));
    }

    #[test]
    fn empty_needle_always_matches() {
        assert!(OsStr::new("anything").contains_ignore_ascii_case(OsStr::new("")));
        assert!(OsStr::new("").contains_ignore_ascii_case(OsStr::new("")));
    }

    #[test]
    fn needle_longer_than_haystack() {
        assert!(!OsStr::new("hi").contains_ignore_ascii_case(OsStr::new("hello")));
        assert!(!OsStr::new("").contains_ignore_ascii_case(OsStr::new("color")));
    }

    #[test]
    fn punctuation_and_digits_must_match_exactly() {
        assert!(OsStr::new("color-2").contains_ignore_ascii_case(OsStr::new("COLOR-2")));
        assert!(!OsStr::new("color-2").contains_ignore_ascii_case(OsStr::new("color_2")));
    }
}

#[cfg(test)]
mod cmp_ignore_ascii_case_tests {
    use super::StrLikeExtension;
    use std::{cmp::Ordering, ffi::OsStr};

    // Skipped under Miri. Comparing all 65,536 byte pairs takes several
    // minutes there; the other tests in this module cover the same code.
    #[cfg_attr(miri, ignore)]
    #[test]
    fn all_byte_pairs() {
        for a in 0..=u8::MAX {
            for b in 0..=u8::MAX {
                let expected = a.to_ascii_lowercase().cmp(&b.to_ascii_lowercase());
                assert_eq!([a].cmp_ignore_ascii_case(&[b]), expected);
                for offset in 0..16 {
                    let mut left = [b'A'; 24];
                    let mut right = [b'a'; 24];
                    left[offset] = a;
                    right[offset] = b;
                    assert_eq!(left.cmp_ignore_ascii_case(&right), expected);
                }
            }
        }
    }

    #[test]
    fn mixed_byte_lanes() {
        let mut state = 0x1234_5678_u32;
        for len in 0..128 {
            let mut left = [0_u8; 128];
            for byte in &mut left {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                *byte = (state >> 24) as u8;
            }
            let mut right = left.map(|byte| byte.to_ascii_uppercase());
            for offset in 0..128 {
                right[offset] = right[offset].wrapping_add(1);
                let a = &left[..len];
                let b = &right[..len];
                let expected = a
                    .iter()
                    .map(u8::to_ascii_lowercase)
                    .cmp(b.iter().map(u8::to_ascii_lowercase));
                assert_eq!(a.cmp_ignore_ascii_case(b), expected);
                assert_eq!(b.cmp_ignore_ascii_case(a), expected.reverse());
                right[offset] = left[offset].to_ascii_uppercase();
            }
        }
    }

    #[test]
    fn prefixes_and_lengths() {
        let upper = [b'A'; 257];
        let lower = [b'a'; 257];
        for left_len in 0..=upper.len() {
            for right_len in 0..=lower.len() {
                assert_eq!(
                    upper[..left_len].cmp_ignore_ascii_case(&lower[..right_len]),
                    left_len.cmp(&right_len)
                );
            }
        }
    }

    #[test]
    fn strings_and_os_strings() {
        for (left, right, expected) in [
            ("", "", Ordering::Equal),
            ("a", "B", Ordering::Less),
            ("Z", "[", Ordering::Greater),
            ("@", "a", Ordering::Less),
            ("Straße", "STRASSE", Ordering::Greater),
            ("É", "é", Ordering::Less),
            ("éAb", "éaB", Ordering::Equal),
            ("a\0B", "A\0b", Ordering::Equal),
            ("item10", "ITEM9", Ordering::Less),
        ] {
            assert_eq!(left.cmp_ignore_ascii_case(right), expected);
            assert_eq!(
                OsStr::new(left).cmp_ignore_ascii_case(OsStr::new(right)),
                expected
            );
            assert_eq!(
                left.as_bytes().cmp_ignore_ascii_case(right.as_bytes()),
                expected
            );
        }
    }

    #[test]
    fn binary_search_results() {
        let mut entries = ["z", "B", "a", "[", "", "é", "É", "abc", "AB"];
        entries.sort_by(|a, b| a.cmp_ignore_ascii_case(b));
        for (index, entry) in entries.iter().enumerate() {
            assert_eq!(
                entries.binary_search_by(|value| value.cmp_ignore_ascii_case(entry)),
                Ok(index)
            );
        }
        assert_eq!(
            entries.binary_search_by(|value| value.cmp_ignore_ascii_case("ABC")),
            Ok(4)
        );
        for query in ["!", "aa", "abcd", "c", "zz", "ê"] {
            let expected = entries
                .iter()
                .position(|entry| entry.cmp_ignore_ascii_case(query).is_gt())
                .unwrap_or(entries.len());
            assert_eq!(
                entries.binary_search_by(|value| value.cmp_ignore_ascii_case(query)),
                Err(expected)
            );
        }
        let empty: [&str; 0] = [];
        assert_eq!(
            empty.binary_search_by(|value| value.cmp_ignore_ascii_case("a")),
            Err(0)
        );
        let duplicates = ["a", "A", "a"];
        let index = duplicates
            .binary_search_by(|value| value.cmp_ignore_ascii_case("A"))
            .unwrap();
        assert!(duplicates[index].eq_ignore_ascii_case("A"));
        assert_eq!(
            ["A"].binary_search_by(|value| value.cmp_ignore_ascii_case("a")),
            Ok(0)
        );
    }
}
