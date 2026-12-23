use std::str::FromStr;

include!(concat!(env!("OUT_DIR"), "/roles_and_attributes.rs"));

pub const ISO_COUNTRIES: [&str; 233] = [
    "AF", "AL", "DZ", "AS", "AD", "AO", "AI", "AQ", "AG", "AR", "AM", "AW", "AU", "AT", "AZ", "BS",
    "BH", "BD", "BB", "BY", "BE", "BZ", "BJ", "BM", "BT", "BO", "BA", "BW", "BR", "IO", "VG", "BN",
    "BG", "BF", "MM", "BI", "KH", "CM", "CA", "CV", "KY", "CF", "TD", "CL", "CN", "CX", "CC", "CO",
    "KM", "CK", "CR", "HR", "CU", "CY", "CZ", "CD", "DK", "DJ", "DM", "DO", "EC", "EG", "SV", "GQ",
    "ER", "EE", "ET", "FK", "FO", "FJ", "FI", "FR", "PF", "GA", "GM", "GE", "DE", "GH", "GI", "GR",
    "GL", "GD", "GU", "GT", "GN", "GW", "GY", "HT", "VA", "HN", "HK", "HU", "IS", "IN", "ID", "IR",
    "IQ", "IE", "IM", "IL", "IT", "CI", "JM", "JP", "JE", "JO", "KZ", "KE", "KI", "KW", "KG", "LA",
    "LV", "LB", "LS", "LR", "LY", "LI", "LT", "LU", "MO", "MK", "MG", "MW", "MY", "MV", "ML", "MT",
    "MH", "MR", "MU", "YT", "MX", "FM", "MD", "MC", "MN", "ME", "MS", "MA", "MZ", "NA", "NR", "NP",
    "NL", "AN", "NC", "NZ", "NI", "NE", "NG", "NU", "KP", "MP", "NO", "OM", "PK", "PW", "PA", "PG",
    "PY", "PE", "PH", "PN", "PL", "PT", "PR", "QA", "CG", "RO", "RU", "RW", "BL", "SH", "KN", "LC",
    "MF", "PM", "VC", "WS", "SM", "ST", "SA", "SN", "RS", "SC", "SL", "SG", "SK", "SI", "SB", "SO",
    "ZA", "KR", "ES", "LK", "SD", "SR", "SJ", "SZ", "SE", "CH", "SY", "TW", "TJ", "TZ", "TH", "TL",
    "TG", "TK", "TO", "TT", "TN", "TR", "TM", "TC", "TV", "UG", "UA", "AE", "GB", "US", "UY", "VI",
    "UZ", "VU", "VE", "VN", "WF", "EH", "YE", "ZM", "ZW",
];

pub const ISO_LANGUAGES: [&str; 150] = [
    "ab", "aa", "af", "sq", "am", "ar", "an", "hy", "as", "ay", "az", "ba", "eu", "bn", "dz", "bh",
    "bi", "br", "bg", "my", "be", "km", "ca", "zh", "co", "hr", "cs", "da", "nl", "en", "eo", "et",
    "fo", "fa", "fj", "fi", "fr", "fy", "gl", "gd", "gv", "ka", "de", "el", "kl", "gn", "gu", "ht",
    "ha", "he", "iw", "hi", "hu", "is", "io", "id", "in", "ia", "ie", "iu", "ik", "ga", "it", "ja",
    "jv", "kn", "ks", "kk", "rw", "ky", "rn", "ko", "ku", "lo", "la", "lv", "li", "ln", "lt", "mk",
    "mg", "ms", "ml", "mt", "mi", "mr", "mo", "mn", "na", "ne", "no", "nb", "nn", "oc", "or", "om",
    "ps", "pl", "pt", "pa", "qu", "rm", "ro", "ru", "sm", "sg", "sa", "sr", "sh", "st", "tn", "sn",
    "ii", "sd", "si", "ss", "sk", "sl", "so", "es", "su", "sw", "sv", "tl", "tg", "ta", "tt", "te",
    "th", "bo", "ti", "to", "ts", "tr", "tk", "tw", "ug", "uk", "ur", "uz", "vi", "vo", "wa", "cy",
    "wo", "xh", "yi", "ji", "yo", "zu",
];

pub const ISO_SCRIPTS: [&str; 28] = [
    "Arab", "Armn", "Beng", "Cyrl", "Deva", "Ethi", "Grek", "Gujr", "Guru", "Hang", "Hani", "Hans",
    "Hant", "Hebr", "Hira", "Kana", "Khmr", "Laoo", "Latn", "Mlym", "Mymr", "Orya", "Sinh", "Taml",
    "Telu", "Thai", "Tibt", "Zyyy",
];

/// Returns whether the given string is a valid ISO country code
pub fn is_valid_country(country: &str) -> bool {
    IsoCountries::from_str(country).is_ok()
}

/// Returns whether the given string is a valid ISO language code
pub fn is_valid_language(language: &str) -> bool {
    IsoLanguages::from_str(language).is_ok()
}

/// Returns whether the given string is a valid ISO script code
pub fn is_valid_script(script: &str) -> bool {
    IsoScripts::from_str(script).is_ok()
}

/// An array of all available countries
pub fn countries() -> &'static [&'static str] {
    &ISO_COUNTRIES
}

/// An array of all available languages
pub fn languages() -> &'static [&'static str] {
    &ISO_LANGUAGES
}

/// An array of all available scripts
pub fn scripts() -> &'static [&'static str] {
    &ISO_SCRIPTS
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum AriaAttributeKind {
    Property,
    State,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum AriaValueType {
    /// `false`/`true`
    Boolean,
    IdReference,
    IdReferenceList,
    Integer,
    Number,
    /// `undefined`/`false`/`true`
    OptionalBoolean,
    /// Non-empty string
    String,
    /// A token among the given slice of tokens
    Token(&'static [&'static str]),
    /// A list of tokens among the given slice of tokens
    TokenList(&'static [&'static str]),
    /// `false`/`true`/`mixed`
    Tristate,
}
impl AriaValueType {
    /// It checks if `value` is valid for the `self` type.
    ///
    /// [Source](https://www.w3.org/TR/wai-aria-1.2/#propcharacteristic_value)
    ///
    /// ## Examples
    ///
    /// ```
    /// use biome_aria_metadata::AriaAttribute;
    ///
    /// assert!(AriaAttribute::AriaCurrent.value_type().contains("true"));
    /// assert!(AriaAttribute::AriaCurrent.value_type().contains("step"));
    ///
    /// assert!(!AriaAttribute::AriaCurrent.value_type().contains("something_not_allowed"));
    /// ```
    pub fn contains(&self, value: &str) -> bool {
        if value.is_empty() {
            return false;
        }
        match self {
            Self::String => true,
            Self::IdReference => is_valid_html_id(value),
            Self::IdReferenceList => value.split_ascii_whitespace().all(is_valid_html_id),
            Self::Integer => value.parse::<u32>().is_ok(),
            Self::Number => value.parse::<f32>().is_ok(),
            Self::Boolean => matches!(value, "false" | "true"),
            Self::OptionalBoolean => matches!(value, "undefined" | "false" | "true"),
            Self::Token(tokens) => tokens.contains(&value),
            Self::TokenList(tokens) => value.split_ascii_whitespace().all(|input_token| {
                tokens
                    .iter()
                    .any(|allowed_token| allowed_token.trim() == input_token)
            }),
            Self::Tristate => matches!(value, "false" | "true" | "mixed"),
        }
    }
}

/// Is `id` a valid HTML identifier?
///
/// Browsers allows arbitrary sequence of characters for identifiers.
/// However, it is commonly accepted that an identifier should not contain
/// characters recognized as whitespaces by HTML.
/// Whitespaces are used to separate two identifier in a list of identifiers.
///
/// See https://developer.mozilla.org/en-US/docs/Web/HTML/Global_attributes/id#syntax
fn is_valid_html_id(id: &str) -> bool {
    !id.is_empty() && !id.bytes().any(|b| b.is_ascii_whitespace())
}

impl AriaRole {
    /// Returns the first valid role from `roles`, a space-separated list of roles.
    ///
    /// If a role attribute has multiple values, the first valid role (specified role) will be used.
    /// See <https://www.w3.org/TR/2014/REC-wai-aria-implementation-20140320/#mapping_role>
    ///
    /// ```
    /// use biome_aria_metadata::AriaRole;
    /// assert_eq!(AriaRole::from_roles("INVALID main FALLBACK"), Some(AriaRole::Main));
    /// ```
    pub fn from_roles(roles: &str) -> Option<Self> {
        roles
            .split_ascii_whitespace()
            .find_map(|value| value.parse().ok())
    }

    /// Returns `true` if the given role inherits of `AriaAbstractRole::Widget` and is not `Self::Progressbar`.
    ///
    /// This corresponds to a role that defines a user interface widget (slider, tree control, ...)
    pub fn is_interactive(self) -> bool {
        // `progressbar` inherits of `widget`, but its value is always `readonly`.
        // So we treat it as a non-interactive role.
        self != Self::Progressbar
            && self
                .inherited_abstract_roles()
                .contains(&AriaAbstractRole::Widget)
    }

    /// Returns `true` if the given role is not interactive and is not `Self::Toolbar`.
    pub fn is_non_interactive(self) -> bool {
        // FIXME: could we make `Self""is_non_interactive` the negation of `Self""is_interactive`?
        //
        // This current asymmetry is ported from  ESLint JSX A11y:
        // https://github.com/jsx-eslint/eslint-plugin-jsx-a11y/blob/main/src/util/isNonInteractiveElement.js#L30
        // We should assess if this asymmetry is intended.
        //
        // `toolbar` doesn't inherit of `widget`, but it does support  `aria-activedescendant`.
        // So, we treat it as a interactive role.
        self != Self::Toolbar && !self.is_interactive()
    }

    /// Returns `true` if the given role inherits of `AriaAbstractRole::Structure`.
    ///
    /// This corresponds to a role that defines the page structure (section, navigation, ...).
    pub fn is_presentational(self) -> bool {
        self.inherited_abstract_roles()
            .contains(&AriaAbstractRole::Structure)
    }

    /// Returns `true` if the given role inherits of `AriaAbstractRole::Composite`.
    pub fn is_composite(self) -> bool {
        self.inherited_abstract_roles()
            .contains(&AriaAbstractRole::Composite)
    }
}

impl AriaAttribute {
    /// Returns the only attribute whose name is a single typo away from `name`.
    ///
    /// A typo is a missing, extra, or wrong ASCII character, or two swapped
    /// adjacent characters. The comparison is case-sensitive.
    ///
    /// Returns `None` when several attributes are equally close, because the
    /// intended one is unknown.
    ///
    /// ```
    /// use biome_aria_metadata::AriaAttribute;
    ///
    /// assert_eq!(
    ///     AriaAttribute::from_misspelled_name("aria-labeledby"),
    ///     Some(AriaAttribute::AriaLabelledby)
    /// );
    /// // Could be `aria-label` or `aria-level`.
    /// assert_eq!(AriaAttribute::from_misspelled_name("aria-lavel"), None);
    /// ```
    pub fn from_misspelled_name(name: &str) -> Option<Self> {
        let mut candidates = Self::all()
            .iter()
            .filter(|attribute| is_single_typo(name, attribute.as_str()));
        let candidate = candidates.next()?;
        candidates.next().is_none().then_some(candidate)
    }
}

/// Returns whether `left` and `right` differ by exactly one missing, extra, or
/// wrong byte, or by two swapped adjacent bytes.
fn is_single_typo(left: &str, right: &str) -> bool {
    let (left, right) = (left.as_bytes(), right.as_bytes());
    let prefix_len = left.iter().zip(right).take_while(|(l, r)| l == r).count();
    let (left, right) = (&left[prefix_len..], &right[prefix_len..]);
    let suffix_len = left
        .iter()
        .rev()
        .zip(right.iter().rev())
        .take_while(|(l, r)| l == r)
        .count();
    match (
        &left[..left.len() - suffix_len],
        &right[..right.len() - suffix_len],
    ) {
        ([_], [] | [_]) | ([], [_]) => true,
        ([l1, l2], [r1, r2]) => l1 == r2 && l2 == r1,
        _ => false,
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct AriaAttributes(&'static [AriaAttribute]);
impl AriaAttributes {
    // Same as `Self::default`, but usable in `const` context.
    pub const fn empty() -> Self {
        Self(&[])
    }

    pub fn contains(self, value: &AriaAttribute) -> bool {
        self.0.contains(value)
    }

    pub fn iter(self) -> impl Iterator<Item = AriaAttribute> {
        self.0.iter().copied()
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct AriaAbstractRoles(&'static [AriaAbstractRole]);
impl AriaAbstractRoles {
    // Same as `Self::default`, but usable in `const` context.
    pub const fn empty() -> Self {
        Self(&[])
    }

    pub fn contains(self, value: &AriaAbstractRole) -> bool {
        self.0.contains(value)
    }

    pub fn iter(self) -> impl Iterator<Item = AriaAbstractRole> {
        self.0.iter().copied()
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct AriaRoles(&'static [AriaRole]);
impl AriaRoles {
    // Same as `Self::default`, but usable in `const` context.
    pub const fn empty() -> Self {
        Self(&[])
    }

    pub fn contains(self, value: &AriaRole) -> bool {
        self.0.contains(value)
    }

    pub fn iter(self) -> impl Iterator<Item = AriaRole> {
        self.0.iter().copied()
    }
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct HtmlElementInstance {
    pub element: HtmlElement,
    pub attributes: &'static [HtmlAttributeInstance],
}
impl std::fmt::Display for HtmlElementInstance {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "<{}", self.element)?;
        for attribute in self.attributes {
            write!(f, " {attribute}")?;
        }
        write!(f, ">")
    }
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct HtmlAttributeInstance {
    pub attribute: HtmlAttribute,
    pub value: &'static str,
}
impl std::fmt::Display for HtmlAttributeInstance {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}=\"{}\"", self.attribute, self.value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_attribute_from_single_typo() {
        for (name, expected) in [
            // Missing character
            ("aria-labeledby", AriaAttribute::AriaLabelledby),
            // Extra character
            ("aria-labell", AriaAttribute::AriaLabel),
            // Wrong character
            ("aria-expended", AriaAttribute::AriaExpanded),
            // Swapped characters
            ("aria-lable", AriaAttribute::AriaLabel),
        ] {
            assert_eq!(
                AriaAttribute::from_misspelled_name(name),
                Some(expected),
                "{name}"
            );
        }
    }

    #[test]
    fn ignores_ambiguous_and_distant_names() {
        for name in [
            "aria-",
            "aria-lorem",
            // Two typos away from `aria-label`
            "aria-labeled",
            // `aria-label` or `aria-level`
            "aria-lavel",
            // `aria-colspan` or `aria-rowspan`
            "aria-cowspan",
            // `aria-valuemax` or `aria-valuemin`
            "aria-valuemix",
        ] {
            assert_eq!(AriaAttribute::from_misspelled_name(name), None, "{name}");
        }
    }

    #[test]
    fn valid_names_are_never_a_typo_of_each_other() {
        for attribute in AriaAttribute::all().iter() {
            assert_eq!(
                AriaAttribute::from_misspelled_name(attribute.as_str()),
                None,
                "{attribute}"
            );
        }
    }
}
