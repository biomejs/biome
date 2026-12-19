#![deny(clippy::use_self)]

use biome_console::fmt::Formatter;
use biome_console::markup;
use biome_diagnostics::{Category, Diagnostic, Location, LogCategory, Severity, Visit, category};
use biome_rowan::{TextLen, TextRange, TextSize};

/// Single instance of a suppression comment, with the following syntax:
///
/// `// biome-ignore { <category> { (<value>) }? }+: <reason>`
///
/// The category broadly describes what feature is being suppressed (formatting,
/// linting, ...) with the value being and optional, category-specific name of
/// a specific element to disable (for instance a specific lint name). A single
/// suppression may specify one or more categories + values, for instance to
/// disable multiple lints at once
///
/// A suppression must specify a reason: this part has no semantic meaning but
/// is required to document why a particular feature is being disabled for this
/// line (lint false-positive, specific formatting requirements, ...)
#[derive(Debug, PartialEq, Eq)]
pub struct Suppression<'a> {
    /// List of categories for this suppression
    ///
    /// Categories are a pair of the category name +
    /// an optional dynamic subcategory name +
    /// an optional category value
    pub categories: Vec<(&'a Category, Option<&'a str>, Option<&'a str>)>,
    /// Reason for this suppression comment to exist
    pub reason: &'a str,

    /// What suppression is
    pub kind: SuppressionKind,

    range: TextRange,
    reason_range: TextRange,
}

impl Suppression<'_> {
    /// `biome-ignore-*` text range relative to the beginning of the comment token.
    ///
    /// For example, in `// biome-ignore lint: foo` this is `3..=15`
    pub fn range(&self) -> TextRange {
        self.range
    }

    /// Reason range relative to the beginning of the comment token.
    ///
    /// For example, in `// biome-ignore lint: foo` this is `22..=25`
    pub fn reason_range(&self) -> TextRange {
        self.reason_range
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SuppressionKind {
    /// Suppressions that start with `// biome-ignore`
    Classic,
    /// Suppressions that start with `// biome-ignore-all`
    All,
    /// Suppressions that start with `// biome-ignore-start`
    RangeStart,
    /// Suppressions that start with `// biome-ignore-end`
    RangeEnd,
}

impl SuppressionKind {
    pub const fn is_classic(&self) -> bool {
        matches!(self, Self::Classic)
    }

    pub const fn is_global(&self) -> bool {
        matches!(self, Self::All)
    }

    pub fn as_str(&self) -> &str {
        match self {
            Self::Classic => "biome-ignore",
            Self::All => "biome-ignore-all",
            Self::RangeStart => "biome-ignore-start",
            Self::RangeEnd => "biome-ignore-end",
        }
    }

    fn text_len(&self) -> TextSize {
        self.as_str().text_len()
    }
}

const ALL_PATTERNS: [&str; 2] = ["-ALL", "-all"];
const RANGE_START_PATTERNS: [&str; 2] = ["-START", "-start"];
const RANGE_END_PATTERNS: [&str; 2] = ["-END", "-end"];

pub fn parse_suppression_comment(
    base: &str,
) -> impl Iterator<Item = Result<Suppression<'_>, SuppressionDiagnostic>> {
    parse_suppression_comment_with_line_prefix(base, |line| line)
}

/// Parses a suppression comment after applying `strip_line_prefix` to each
/// comment-content line.
///
/// The callback must return a suffix borrowed from the supplied line so parsed
/// ranges continue to refer to the original comment text.
pub fn parse_suppression_comment_with_line_prefix(
    base: &str,
    strip_line_prefix: fn(&str) -> &str,
) -> impl Iterator<Item = Result<Suppression<'_>, SuppressionDiagnostic>> {
    let (head, mut comment) = if base.starts_with('#') {
        base.split_at(1)
    } else if base.starts_with("<!--") {
        base.split_at(4)
    } else if base.starts_with("{/*") {
        base.split_at(3)
    } else {
        base.split_at(2)
    };

    let is_block_comment = match head {
        "//" => false,
        "/*" => {
            comment = comment
                .strip_suffix("*/")
                .or_else(|| comment.strip_suffix(['*', '/']))
                .unwrap_or(comment);
            true
        }
        "#" => false,
        "<!--" => {
            comment = comment.strip_suffix("-->").unwrap_or(comment);
            true
        }
        // `{/* ... */}`, the comment syntax of MDX
        "{/*" => {
            comment = comment.strip_suffix("*/}").unwrap_or(comment);
            true
        }
        token => panic!("comment with unknown opening token {token:?}, from {comment}"),
    };

    comment.lines().filter_map(move |line| {
        let mut kind = SuppressionKind::Classic;
        // Eat start of line whitespace
        let mut line = line.trim_start();

        // If we're in a block comment eat stars, then whitespace again
        if is_block_comment {
            line = line.trim_start_matches('*').trim_start()
        }

        line = strip_line_prefix(line).trim_start();

        const PATTERN: [[char; 2]; 12] = [
            ['b', 'B'],
            ['i', 'I'],
            ['o', 'O'],
            ['m', 'M'],
            ['e', 'E'],
            ['-', '_'],
            ['i', 'I'],
            ['g', 'G'],
            ['n', 'N'],
            ['o', 'O'],
            ['r', 'R'],
            ['e', 'E'],
        ];

        if line.is_empty() {
            return None;
        }

        let directive_start = line;

        // it's a biome-ignore comment
        // Checks for `/biome[-_]ignore/i` without a regex, or skip the line
        // entirely if it doesn't match
        for pattern in PATTERN {
            line = line.strip_prefix(pattern)?;
        }

        if let Some(result) = ALL_PATTERNS
            .iter()
            .find_map(|pattern| line.strip_prefix(pattern))
        {
            kind = SuppressionKind::All;
            line = result;
        } else if let Some(result) = RANGE_START_PATTERNS
            .iter()
            .find_map(|pattern| line.strip_prefix(pattern))
        {
            kind = SuppressionKind::RangeStart;
            line = result;
        } else if let Some(result) = RANGE_END_PATTERNS
            .iter()
            .find_map(|pattern| line.strip_prefix(pattern))
        {
            kind = SuppressionKind::RangeEnd;
            line = result;
        }

        // Reject unknown or chained hyphenated suffixes such as `biome-ignore-all-start`.
        if line.starts_with('-') {
            return None;
        }

        let original_size = line.text_len();
        let line = line.trim_start();
        let range = TextRange::at(offset_from(base, directive_start), kind.text_len());

        Some(
            parse_suppression_line(line, kind, range, original_size - line.text_len()).map_err(
                |err| SuppressionDiagnostic {
                    message: err.message,
                    // Adjust the position of the diagnostic in the whole comment
                    span: err.span + offset_from(base, line),
                },
            ),
        )
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SuppressionDiagnostic {
    message: SuppressionDiagnosticKind,
    span: TextRange,
}

impl Diagnostic for SuppressionDiagnostic {
    fn severity(&self) -> Severity {
        Severity::Error
    }

    fn category(&self) -> Option<&'static Category> {
        Some(category!("suppressions/parse"))
    }

    fn description(&self, fmt: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(fmt, "{}", self.message)
    }

    fn message(&self, fmt: &mut Formatter<'_>) -> std::io::Result<()> {
        fmt.write_markup(markup! { {self.message} })
    }

    fn advices(&self, visitor: &mut dyn Visit) -> std::io::Result<()> {
        match self.message {
            SuppressionDiagnosticKind::MissingColon => {
                visitor.record_log(
                    LogCategory::Info,
                    &"A colon is required after the category.",
                )?;
            }
            SuppressionDiagnosticKind::ParseCategory(_) => {
                visitor.record_log(
                    LogCategory::Info,
                    &"Biome can't recognize the category, usually it's because it doesn't match the expected ones.",
                )?;
            }
            SuppressionDiagnosticKind::MissingCategory => {
                visitor.record_log(
                    LogCategory::Info,
                    &"A category is mandatory: try lint, format, assist or plugin.",
                )?;
            }
            SuppressionDiagnosticKind::MissingReason => {
                visitor.record_log(
                    LogCategory::Info,
                    &"A reason is mandatory: try to explain why the suppression is needed.",
                )?;
            }
            SuppressionDiagnosticKind::MissingClosingParen => {}
            SuppressionDiagnosticKind::NonAsciiWhitespace => {}
        }

        visitor.record_log(
            LogCategory::Info,
            &"Example of suppression: // biome-ignore lint: reason",
        )
    }

    fn location(&self) -> Location<'_> {
        Location::builder().span(&self.span).build()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum SuppressionDiagnosticKind {
    MissingColon,
    NonAsciiWhitespace,
    ParseCategory(String),
    MissingCategory,
    MissingClosingParen,
    MissingReason,
}

impl std::fmt::Display for SuppressionDiagnosticKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::MissingColon => {
                write!(
                    f,
                    "Unexpected token, expected one of ':', '(' or whitespace. Example of suppression: // biome-ignore lint: reason"
                )
            }
            Self::NonAsciiWhitespace => {
                write!(
                    f,
                    "Unexpected non-ASCII whitespace separator; use ASCII whitespace, ':' or '('. Example of suppression: // biome-ignore lint: reason"
                )
            }
            Self::ParseCategory(category) => {
                write!(
                    f,
                    "Failed to parse category {category:?}. Example of suppression: // biome-ignore lint: reason"
                )
            }
            Self::MissingCategory => {
                write!(
                    f,
                    "Incorrect suppression: unexpected token, expected one of ':' or whitespace. Example of suppression: // biome-ignore lint: false positive"
                )
            }
            Self::MissingClosingParen => {
                write!(
                    f,
                    "Unexpected token, expected ')'. Example of suppression: // biome-ignore lint: false positive"
                )
            }
            Self::MissingReason => {
                write!(
                    f,
                    "Incorrect suppression: missing reason. Example of suppression: // biome-ignore lint: false positive"
                )
            }
        }
    }
}

impl biome_console::fmt::Display for SuppressionDiagnosticKind {
    fn fmt(&self, fmt: &mut Formatter) -> std::io::Result<()> {
        match self {
            Self::MissingColon => write!(
                fmt,
                "Unexpected token, expected one of ':', '(' or whitespace"
            ),
            Self::NonAsciiWhitespace => write!(
                fmt,
                "Unexpected non-ASCII whitespace separator; use ASCII whitespace, ':' or '('."
            ),
            Self::ParseCategory(category) => {
                write!(fmt, "Failed to parse category {category:?}")
            }
            Self::MissingCategory => {
                write!(fmt, "Unexpected token, expected one of ':' or whitespace.")
            }
            Self::MissingClosingParen => {
                write!(fmt, "Unexpected token, expected ')'.")
            }
            Self::MissingReason => write!(fmt, "Reason is missing and can't be empty."),
        }
    }
}

/// Returns a diagnostic if the whitespace trimmed between category specs contains
/// non-ASCII whitespace. Leading/trailing/reason whitespace is intentionally left
/// Unicode-aware; only the separators between category specs are ASCII-only.
fn non_ascii_separator_diagnostic(
    base: &str,
    source: &str,
    trimmed: &str,
) -> Option<SuppressionDiagnostic> {
    let prefix = &source[..source.len() - trimmed.len()];
    let (offset, character) = prefix
        .char_indices()
        .find(|(_, character)| character.is_whitespace() && !character.is_ascii())?;

    Some(SuppressionDiagnostic {
        message: SuppressionDiagnosticKind::NonAsciiWhitespace,
        span: TextRange::at(
            offset_from(base, source) + TextSize::from(offset as u32),
            TextSize::from(character.len_utf8() as u32),
        ),
    })
}

/// Parse the `{ <category> { (<value>) }? }+: <reason>` section of a suppression line
///
/// `extra_offset` should be equal to the amount of whitespace stripped between
/// `// biome-ignore` and the following category.
fn parse_suppression_line(
    base: &str,
    kind: SuppressionKind,
    range: TextRange,
    extra_offset: TextSize,
) -> Result<Suppression<'_>, SuppressionDiagnostic> {
    let mut line = base;
    let mut categories = Vec::new();

    'outer: loop {
        // Find either a colon opening parenthesis or space
        let separator = line
            .find(|c: char| c == ':' || c == '(' || c.is_whitespace())
            .ok_or_else(|| SuppressionDiagnostic {
                message: SuppressionDiagnosticKind::MissingColon,
                span: TextRange::at(offset_from(base, line), TextSize::of(line)),
            })?;

        let (category, rest) = line.split_at(separator);
        let category = category.trim_end();
        let (category, subcategory) = parse_category(base, category)?;

        // Skip over and match the separator
        let separator_offset =
            offset_from(base, line) + TextSize::from((line.len() - rest.len()) as u32);
        let separator_len = rest
            .chars()
            .next()
            .expect("`find` matched a character in `line`")
            .len_utf8();
        let (separator, rest) = rest.split_at(separator_len);

        match separator {
            // Colon token: stop parsing categories
            ":" => {
                if let Some(category) = category {
                    categories.push((category, subcategory, None));
                }

                line = rest.trim_start();
                break 'outer;
            }
            // Paren token: parse a category + value
            "(" => {
                let category = category.ok_or_else(|| SuppressionDiagnostic {
                    message: SuppressionDiagnosticKind::MissingCategory,
                    span: TextRange::at(
                        offset_from(base, line),
                        offset_from(line, separator) + TextSize::of(separator),
                    ),
                })?;
                let paren = rest.find(')').ok_or_else(|| SuppressionDiagnostic {
                    message: SuppressionDiagnosticKind::MissingClosingParen,
                    span: TextRange::at(offset_from(base, rest), TextSize::of(rest)),
                })?;

                let (value, rest) = rest.split_at(paren);
                let value = value.trim();

                categories.push((category, subcategory, Some(value)));

                let rest = rest.strip_prefix(')').unwrap();
                let trimmed = rest.trim_start();
                if let Some(diagnostic) = non_ascii_separator_diagnostic(base, rest, trimmed) {
                    return Err(diagnostic);
                }

                line = trimmed;
            }
            // Non-ASCII whitespace is not accepted as a separator.
            _ if !separator.is_ascii() => {
                return Err(SuppressionDiagnostic {
                    message: SuppressionDiagnosticKind::NonAsciiWhitespace,
                    span: TextRange::at(separator_offset, TextSize::of(separator)),
                });
            }
            // Whitespace: push a category without value
            _ => {
                let trimmed = rest.trim_start();
                if let Some(diagnostic) = non_ascii_separator_diagnostic(base, rest, trimmed) {
                    return Err(diagnostic);
                }

                if let Some(category) = category {
                    categories.push((category, subcategory, None));
                }

                line = trimmed;
            }
        }
    }

    let reason = line.trim_end();

    if reason.is_empty() {
        return Err(SuppressionDiagnostic {
            message: SuppressionDiagnosticKind::MissingReason,
            span: TextRange::at(range.start(), TextSize::of(line)),
        });
    }

    Ok(Suppression {
        categories,
        reason,
        kind,
        range,
        reason_range: TextRange::at(offset_from(base, reason), TextSize::of(reason))
            + range.end()
            + extra_offset,
    })
}

/// Parse the comment's category part into (category, subcategory)
///
/// category is static, predefined in crates/biome_diagnostics_categories/src/categories.rs
/// subcategory is dynamic (e.g., user-defined plugin name)
///
/// # Example
/// - No category:      `// biome-ignore`                  -> `(None, None)`
/// - Custom Plugin:    `// biome-ignore lint/plugin/myPlugin` -> `("lint/plugin", "myPlugin")`
/// - Valid category:   `// biome-ignore lint/complexity`  -> `("lint/complexity", None)`
/// - Invalid category: `// biome-ignore linx`             -> `Err(SuppressionDiagnostic)`
fn parse_category<'a>(
    base: &'a str,
    category: &'a str,
) -> Result<(Option<&'static Category>, Option<&'a str>), SuppressionDiagnostic> {
    if category.is_empty() {
        return Ok((None, None));
    }
    if let Some(rest) = category.strip_prefix("lint/plugin/") {
        return Ok(("lint/plugin".parse().ok(), Some(rest)));
        // if user doesn't specify plugin name: e.g. `// biome-ignore lint/plugin: reason`
        // will return ("lint/plugin", None) and treat as `suppress all plugins linting`
    }
    let category: &'static Category = category.parse().map_err(|()| SuppressionDiagnostic {
        message: SuppressionDiagnosticKind::ParseCategory(category.into()),
        span: TextRange::at(offset_from(base, category), TextSize::of(category)),
    })?;
    Ok((Some(category), None))
}

/// Returns the byte offset of `substr` within `base`
///
/// # Safety
///
/// `substr` must be a substring of `base`, or calling this method will result
/// in undefined behavior.
fn offset_from(base: &str, substr: &str) -> TextSize {
    let base_len = base.len();
    debug_assert!(substr.len() <= base_len);

    let base = base.as_ptr();
    let substr = substr.as_ptr();
    let offset = unsafe { substr.offset_from(base) };

    // SAFETY: converting from `isize` to `usize` can only fail if `offset` is
    // negative, meaning `base` is either a substring of `substr` or the two
    // string slices are unrelated
    let offset = usize::try_from(offset).expect("usize underflow");
    debug_assert!(offset <= base_len);

    // SAFETY: the conversion from `usize` to `TextSize` can fail if `offset`
    // is larger than 2^32
    TextSize::try_from(offset).expect("TextSize overflow")
}

#[cfg(test)]
mod tests_suppression_kinds {
    use crate::{Suppression, SuppressionKind, parse_suppression_comment};
    use biome_diagnostics::category;
    use biome_rowan::{TextRange, TextSize};

    #[test]
    fn classic() {
        assert_eq!(
            parse_suppression_comment("// biome-ignore format lint: explanation")
                .collect::<Vec<_>>(),
            vec![Ok(Suppression {
                categories: vec![
                    (category!("format"), None, None),
                    (category!("lint"), None, None)
                ],
                reason: "explanation",
                kind: SuppressionKind::Classic,
                range: TextRange::new(TextSize::from(3), TextSize::from(15)),
                reason_range: TextRange::new(TextSize::from(29), TextSize::from(40))
            })],
        );
    }

    #[test]
    fn mdx_expression_comment() {
        assert_eq!(
            parse_suppression_comment("{/* biome-ignore lint: explanation */}").collect::<Vec<_>>(),
            vec![Ok(Suppression {
                categories: vec![(category!("lint"), None, None)],
                reason: "explanation",
                kind: SuppressionKind::Classic,
                range: TextRange::new(TextSize::from(4), TextSize::from(16)),
                reason_range: TextRange::new(TextSize::from(23), TextSize::from(34))
            })],
        );
    }

    #[test]
    fn all() {
        assert_eq!(
            parse_suppression_comment("// biome-ignore-all format lint: explanation")
                .collect::<Vec<_>>(),
            vec![Ok(Suppression {
                categories: vec![
                    (category!("format"), None, None),
                    (category!("lint"), None, None)
                ],
                reason: "explanation",
                kind: SuppressionKind::All,
                range: TextRange::new(TextSize::from(3), TextSize::from(19)),
                reason_range: TextRange::new(TextSize::from(33), TextSize::from(44))
            })],
        );
    }

    #[test]
    fn range_start() {
        assert_eq!(
            parse_suppression_comment("// biome-ignore-start format lint: explanation")
                .collect::<Vec<_>>(),
            vec![Ok(Suppression {
                categories: vec![
                    (category!("format"), None, None),
                    (category!("lint"), None, None)
                ],
                reason: "explanation",
                kind: SuppressionKind::RangeStart,
                range: TextRange::new(TextSize::from(3), TextSize::from(21)),
                reason_range: TextRange::new(TextSize::from(35), TextSize::from(46))
            })],
        );
    }

    #[test]
    fn range_end() {
        assert_eq!(
            parse_suppression_comment("// biome-ignore-end format lint: explanation")
                .collect::<Vec<_>>(),
            vec![Ok(Suppression {
                categories: vec![
                    (category!("format"), None, None),
                    (category!("lint"), None, None)
                ],
                reason: "explanation",
                kind: SuppressionKind::RangeEnd,
                range: TextRange::new(TextSize::from(3), TextSize::from(19)),
                reason_range: TextRange::new(TextSize::from(33), TextSize::from(44))
            })],
        );
    }
}

#[cfg(test)]
mod tests_biome_ignore_inline {
    use biome_diagnostics::category;
    use biome_rowan::{TextRange, TextSize};

    use crate::{
        SuppressionDiagnostic, SuppressionDiagnosticKind, SuppressionKind, offset_from,
        parse_category,
    };

    use super::{Suppression, parse_suppression_comment};

    #[test]
    fn parse_simple_suppression() {
        assert_eq!(
            parse_suppression_comment("// biome-ignore parse: explanation1").collect::<Vec<_>>(),
            vec![Ok(Suppression {
                categories: vec![(category!("parse"), None, None)],
                reason: "explanation1",
                kind: SuppressionKind::Classic,
                range: TextRange::new(TextSize::from(3), TextSize::from(15)),
                reason_range: TextRange::new(TextSize::from(23), TextSize::from(35))
            })],
        );

        assert_eq!(
            parse_suppression_comment("/** biome-ignore parse: explanation2 */")
                .collect::<Vec<_>>(),
            vec![Ok(Suppression {
                categories: vec![(category!("parse"), None, None)],
                reason: "explanation2",
                kind: SuppressionKind::Classic,
                range: TextRange::new(TextSize::from(4), TextSize::from(16)),
                reason_range: TextRange::new(TextSize::from(24), TextSize::from(36))
            })],
        );

        assert_eq!(
            parse_suppression_comment(
                "/**
                  * biome-ignore parse: explanation3
                  */"
            )
            .collect::<Vec<_>>(),
            vec![Ok(Suppression {
                categories: vec![(category!("parse"), None, None)],
                reason: "explanation3",
                kind: SuppressionKind::Classic,
                range: TextRange::new(TextSize::from(24), TextSize::from(36)),
                reason_range: TextRange::new(TextSize::from(44), TextSize::from(56))
            })],
        );

        assert_eq!(
            parse_suppression_comment(
                "/**
                  * hello
                  * biome-ignore parse: explanation4
                  */"
            )
            .collect::<Vec<_>>(),
            vec![Ok(Suppression {
                categories: vec![(category!("parse"), None, None)],
                reason: "explanation4",
                kind: SuppressionKind::Classic,
                range: TextRange::new(TextSize::from(50), TextSize::from(62)),
                reason_range: TextRange::new(TextSize::from(70), TextSize::from(82))
            })],
        );

        assert_eq!(
            parse_suppression_comment("// biome-ignore lint/plugin: explanation5")
                .collect::<Vec<_>>(),
            vec![Ok(Suppression {
                categories: vec![(category!("lint/plugin"), None, None)],
                reason: "explanation5",
                kind: SuppressionKind::Classic,
                range: TextRange::new(TextSize::from(3), TextSize::from(15)),
                reason_range: TextRange::new(TextSize::from(29), TextSize::from(41))
            })],
        );

        assert_eq!(
            parse_suppression_comment("// biome-ignore lint/plugin/myPlugin: explanation6")
                .collect::<Vec<_>>(),
            vec![Ok(Suppression {
                categories: vec![(category!("lint/plugin"), Some("myPlugin"), None)],
                reason: "explanation6",
                kind: SuppressionKind::Classic,
                range: TextRange::new(TextSize::from(3), TextSize::from(15)),
                reason_range: TextRange::new(TextSize::from(38), TextSize::from(50))
            })],
        );
    }
    #[test]
    fn parse_unclosed_block_comment_suppressions() {
        assert_eq!(
            parse_suppression_comment("/* biome-ignore format: explanation").collect::<Vec<_>>(),
            vec![Ok(Suppression {
                categories: vec![(category!("format"), None, None)],
                reason: "explanation",
                kind: SuppressionKind::Classic,
                range: TextRange::new(TextSize::from(3), TextSize::from(15)),
                reason_range: TextRange::new(TextSize::from(24), TextSize::from(35))
            })],
        );

        assert_eq!(
            parse_suppression_comment("/* biome-ignore format: explanation *").collect::<Vec<_>>(),
            vec![Ok(Suppression {
                categories: vec![(category!("format"), None, None)],
                reason: "explanation",
                kind: SuppressionKind::Classic,
                range: TextRange::new(TextSize::from(3), TextSize::from(15)),
                reason_range: TextRange::new(TextSize::from(24), TextSize::from(35))
            })],
        );

        assert_eq!(
            parse_suppression_comment("/* biome-ignore format: explanation /").collect::<Vec<_>>(),
            vec![Ok(Suppression {
                categories: vec![(category!("format"), None, None)],
                reason: "explanation",
                kind: SuppressionKind::Classic,
                range: TextRange::new(TextSize::from(3), TextSize::from(15)),
                reason_range: TextRange::new(TextSize::from(24), TextSize::from(35))
            })],
        );
    }

    #[test]
    fn parse_multiple_suppression() {
        assert_eq!(
            parse_suppression_comment("// biome-ignore parse(foo) parse(dog): explanation")
                .collect::<Vec<_>>(),
            vec![Ok(Suppression {
                categories: vec![
                    (category!("parse"), None, Some("foo")),
                    (category!("parse"), None, Some("dog"))
                ],
                reason: "explanation",
                kind: SuppressionKind::Classic,
                range: TextRange::new(TextSize::from(3), TextSize::from(15)),
                reason_range: TextRange::new(TextSize::from(39), TextSize::from(50))
            })],
        );

        assert_eq!(
            parse_suppression_comment("/** biome-ignore parse(bar) parse(cat): explanation */")
                .collect::<Vec<_>>(),
            vec![Ok(Suppression {
                categories: vec![
                    (category!("parse"), None, Some("bar")),
                    (category!("parse"), None, Some("cat"))
                ],
                reason: "explanation",
                kind: SuppressionKind::Classic,
                range: TextRange::new(TextSize::from(4), TextSize::from(16)),
                reason_range: TextRange::new(TextSize::from(40), TextSize::from(51))
            })],
        );

        assert_eq!(
            parse_suppression_comment(
                "/**
                  * biome-ignore parse(yes) parse(frog): explanation
                  */"
            )
            .collect::<Vec<_>>(),
            vec![Ok(Suppression {
                categories: vec![
                    (category!("parse"), None, Some("yes")),
                    (category!("parse"), None, Some("frog"))
                ],
                reason: "explanation",
                kind: SuppressionKind::Classic,
                range: TextRange::new(TextSize::from(24), TextSize::from(36)),
                reason_range: TextRange::new(TextSize::from(61), TextSize::from(72))
            })],
        );

        assert_eq!(
            parse_suppression_comment(
                "/**
                  * hello
                  * biome-ignore parse(wow) parse(fish): explanation
                  */"
            )
            .collect::<Vec<_>>(),
            vec![Ok(Suppression {
                categories: vec![
                    (category!("parse"), None, Some("wow")),
                    (category!("parse"), None, Some("fish"))
                ],
                reason: "explanation",
                kind: SuppressionKind::Classic,
                range: TextRange::new(TextSize::from(50), TextSize::from(62)),
                reason_range: TextRange::new(TextSize::from(87), TextSize::from(98))
            })],
        );
    }

    #[test]
    fn parse_multiple_suppression_categories() {
        assert_eq!(
            parse_suppression_comment("// biome-ignore format lint: explanation")
                .collect::<Vec<_>>(),
            vec![Ok(Suppression {
                categories: vec![
                    (category!("format"), None, None),
                    (category!("lint"), None, None),
                ],
                reason: "explanation",
                kind: SuppressionKind::Classic,
                range: TextRange::new(TextSize::from(3), TextSize::from(15)),
                reason_range: TextRange::new(TextSize::from(29), TextSize::from(40))
            })],
        );
    }

    #[test]
    fn parse_non_ascii_whitespace_rejected() {
        for (input, span) in [
            (
                "// biome-ignore lint\u{a0}format: explanation",
                TextRange::new(TextSize::from(20), TextSize::from(22)),
            ),
            (
                "// biome-ignore lint\u{3000}format: explanation",
                TextRange::new(TextSize::from(20), TextSize::from(23)),
            ),
            (
                "// biome-ignore lint\u{a0}: explanation",
                TextRange::new(TextSize::from(20), TextSize::from(22)),
            ),
            (
                "// biome-ignore lint\u{a0}format\u{a0}parse: explanation",
                TextRange::new(TextSize::from(20), TextSize::from(22)),
            ),
            (
                "// biome-ignore lint format\u{a0}parse: explanation",
                TextRange::new(TextSize::from(27), TextSize::from(29)),
            ),
            (
                "// biome-ignore lint \u{a0}format: explanation",
                TextRange::new(TextSize::from(21), TextSize::from(23)),
            ),
            (
                "// biome-ignore lint(format)\u{a0}parse: explanation",
                TextRange::new(TextSize::from(28), TextSize::from(30)),
            ),
            (
                "// biome-ignore lint(a)\u{a0}: explanation",
                TextRange::new(TextSize::from(23), TextSize::from(25)),
            ),
            (
                "// biome-ignore lint\u{a0}",
                TextRange::new(TextSize::from(20), TextSize::from(22)),
            ),
        ] {
            assert_eq!(
                parse_suppression_comment(input).collect::<Vec<_>>(),
                vec![Err(SuppressionDiagnostic {
                    message: SuppressionDiagnosticKind::NonAsciiWhitespace,
                    span,
                })],
                "input: {input:?}"
            );
        }

        for separator in (0x80..=0x0010_ffff)
            .filter_map(char::from_u32)
            .filter(|c| c.is_whitespace())
        {
            for template in [
                "// biome-ignore lint{}format: explanation",
                "// biome-ignore lint{}: explanation",
                "// biome-ignore lint{}format{}parse: explanation",
            ] {
                let ascii = template.replace("{}", " ");
                let parsed_ascii = parse_suppression_comment(&ascii).collect::<Vec<_>>();
                let [Ok(_)] = parsed_ascii.as_slice() else {
                    panic!("expected one parsed suppression for the ASCII-space case")
                };

                let non_ascii = template.replace("{}", &separator.to_string());
                let parsed_non_ascii = parse_suppression_comment(&non_ascii).collect::<Vec<_>>();
                let [Err(diagnostic)] = parsed_non_ascii.as_slice() else {
                    panic!("expected one diagnostic for separator {separator:?}")
                };
                assert_eq!(
                    diagnostic.message,
                    SuppressionDiagnosticKind::NonAsciiWhitespace,
                    "unexpected diagnostic for separator {separator:?}"
                );
                assert_eq!(
                    diagnostic.span,
                    TextRange::new(
                        TextSize::from(20),
                        TextSize::from(20 + separator.len_utf8() as u32)
                    ),
                    "unexpected span for separator {separator:?}"
                );
            }
        }
    }

    #[test]
    fn non_ascii_whitespace_in_content_is_accepted() {
        for input in [
            // comment prefix / directive boundary
            "//\u{a0}biome-ignore lint: reason",
            "// biome-ignore\u{a0}lint: reason",
            // reason leading, reason content, trailing
            "// biome-ignore lint:\u{a0}reason",
            "// biome-ignore lint: rea\u{a0}son",
            "// biome-ignore lint: reason\u{a0}",
            // parenthesized value
            "// biome-ignore lint(format\u{a0}): reason",
            // ASCII tab is a separator
            "// biome-ignore lint\tformat: reason",
        ] {
            let parsed = parse_suppression_comment(input).collect::<Vec<_>>();
            assert!(matches!(parsed.as_slice(), [Ok(_)]), "input: {input:?}");
        }
    }

    #[test]
    fn diagnostic_missing_category() {
        assert_eq!(
            parse_suppression_comment("// biome-ignore (value): explanation").collect::<Vec<_>>(),
            vec![Err(SuppressionDiagnostic {
                message: SuppressionDiagnosticKind::MissingCategory,
                span: TextRange::new(TextSize::from(16), TextSize::from(17))
            })],
        );
    }

    #[test]
    fn check_parse_category() {
        assert_eq!(
            parse_category("// biome-ignore: reason", ""),
            Ok((None, None))
        );

        assert_eq!(
            parse_category(
                "// biome-ignore lint/plugin/myPlugin: reason",
                "lint/plugin/myPlugin"
            ),
            Ok((Some(category!("lint/plugin")), Some("myPlugin")))
        );

        assert_eq!(
            parse_category("// biome-ignore lint/complexity: reason", "lint/complexity"),
            Ok((Some(category!("lint/complexity")), None))
        );

        let base = "// biome-ignore linx: reason";
        let category = &base[16..20];
        assert!(matches!(
            parse_category(base, category),
            Err(SuppressionDiagnostic { .. })
        ));
    }

    #[test]
    fn check_offset_from() {
        const BASE: &str = "Lorem ipsum dolor sit amet, consectetur adipiscing elit, sed do eiusmod tempor incididunt ut labore et dolore magna aliqua";

        assert_eq!(offset_from(BASE, BASE), TextSize::from(0));

        let (_, substr) = BASE.split_at(55);
        assert_eq!(offset_from(BASE, substr), TextSize::from(55));

        let (_, substr) = BASE.split_at(BASE.len());
        assert_eq!(offset_from(BASE, substr), TextSize::of(BASE));
    }

    #[test]
    fn diagnostic_missing_colon() {
        assert_eq!(
            parse_suppression_comment("// biome-ignore format explanation").collect::<Vec<_>>(),
            vec![Err(SuppressionDiagnostic {
                message: SuppressionDiagnosticKind::MissingColon,
                span: TextRange::new(TextSize::from(23), TextSize::from(34))
            })],
        );
    }

    #[test]
    fn diagnostic_missing_paren() {
        assert_eq!(
            parse_suppression_comment("// biome-ignore format(:").collect::<Vec<_>>(),
            vec![Err(SuppressionDiagnostic {
                message: SuppressionDiagnosticKind::MissingClosingParen,
                span: TextRange::new(TextSize::from(23), TextSize::from(24))
            })],
        );
    }

    #[test]
    fn diagnostic_unknown_category() {
        assert_eq!(
            parse_suppression_comment("// biome-ignore unknown: explanation").collect::<Vec<_>>(),
            vec![Err(SuppressionDiagnostic {
                message: SuppressionDiagnosticKind::ParseCategory(String::from("unknown")),
                span: TextRange::new(TextSize::from(16), TextSize::from(23))
            })],
        );
    }

    #[test]
    fn parse_case_insensitive_and_underscore_suppressions() {
        for (comment, expected_directive) in [
            ("// BIOME-IGNORE lint: explanation", "BIOME-IGNORE"),
            ("// biome_ignore lint: explanation", "biome_ignore"),
            ("// biome-ignore-ALL lint: explanation", "biome-ignore-ALL"),
            (
                "// biome-ignore-START lint: explanation",
                "biome-ignore-START",
            ),
            ("// biome-ignore-END lint: explanation", "biome-ignore-END"),
        ] {
            let parsed = parse_suppression_comment(comment).collect::<Vec<_>>();
            let [Ok(suppression)] = parsed.as_slice() else {
                panic!("expected single parsed suppression for {comment:?}, got {parsed:?}");
            };
            assert_eq!(
                &comment[suppression.range()],
                expected_directive,
                "input: {comment:?}"
            );
            assert_eq!(
                &comment[suppression.reason_range()],
                "explanation",
                "input: {comment:?}"
            );
        }
    }

    #[test]
    fn parse_multiline_block_comment_with_multiple_suppressions() {
        let comment = concat!(
            "/**\n",
            " * biome-ignore lint: first reason\n",
            " * biome-ignore format: second reason\n",
            " */",
        );
        let parsed = parse_suppression_comment(comment).collect::<Vec<_>>();
        let [Ok(first), Ok(second)] = parsed.as_slice() else {
            panic!("expected two parsed suppressions, got {parsed:?}");
        };

        assert_eq!(&comment[first.range()], "biome-ignore");
        assert_eq!(&comment[first.reason_range()], "first reason");

        assert_eq!(&comment[second.range()], "biome-ignore");
        assert!(
            second.range().start() > first.range().end(),
            "second suppression range {:?} should come after first {:?}",
            second.range(),
            first.range()
        );
        assert_eq!(&comment[second.reason_range()], "second reason");
    }

    #[test]
    fn parse_multiline_block_comment_with_prose_mentioning_biome_ignore() {
        let comment = concat!(
            "/**\n",
            " * Note: using biome-ignore below\n",
            " * biome-ignore lint: actual reason\n",
            " */",
        );
        let parsed = parse_suppression_comment(comment).collect::<Vec<_>>();
        let [Ok(suppression)] = parsed.as_slice() else {
            panic!("expected single parsed suppression, got {parsed:?}");
        };

        let expected_start = comment
            .rfind("biome-ignore")
            .expect("directive present in comment");
        assert_eq!(usize::from(suppression.range().start()), expected_start);
        assert_eq!(&comment[suppression.range()], "biome-ignore");
        assert_eq!(&comment[suppression.reason_range()], "actual reason");
    }
}

#[cfg(test)]
mod tests_biome_ignore_toplevel {
    use biome_diagnostics::category;
    use biome_rowan::{TextRange, TextSize};

    use crate::{SuppressionDiagnostic, SuppressionDiagnosticKind, SuppressionKind, offset_from};

    use super::{Suppression, parse_suppression_comment};

    #[test]
    fn parse_simple_suppression() {
        assert_eq!(
            parse_suppression_comment("// biome-ignore-all parse: explanation1")
                .collect::<Vec<_>>(),
            vec![Ok(Suppression {
                categories: vec![(category!("parse"), None, None)],
                reason: "explanation1",
                kind: SuppressionKind::All,
                range: TextRange::new(TextSize::from(3), TextSize::from(19)),
                reason_range: TextRange::new(TextSize::from(27), TextSize::from(39))
            })],
        );

        assert_eq!(
            parse_suppression_comment("/** biome-ignore-all parse: explanation2 */")
                .collect::<Vec<_>>(),
            vec![Ok(Suppression {
                categories: vec![(category!("parse"), None, None)],
                reason: "explanation2",
                kind: SuppressionKind::All,
                range: TextRange::new(TextSize::from(4), TextSize::from(20)),
                reason_range: TextRange::new(TextSize::from(28), TextSize::from(40))
            })],
        );

        assert_eq!(
            parse_suppression_comment(
                "/**
                  * biome-ignore-all parse: explanation3
                  */"
            )
            .collect::<Vec<_>>(),
            vec![Ok(Suppression {
                categories: vec![(category!("parse"), None, None)],
                reason: "explanation3",
                kind: SuppressionKind::All,
                range: TextRange::new(TextSize::from(24), TextSize::from(40)),
                reason_range: TextRange::new(TextSize::from(48), TextSize::from(60))
            })],
        );

        assert_eq!(
            parse_suppression_comment(
                "/**
                  * hello
                  * biome-ignore-all parse: explanation4
                  */"
            )
            .collect::<Vec<_>>(),
            vec![Ok(Suppression {
                categories: vec![(category!("parse"), None, None)],
                reason: "explanation4",
                kind: SuppressionKind::All,
                range: TextRange::new(TextSize::from(50), TextSize::from(66)),
                reason_range: TextRange::new(TextSize::from(74), TextSize::from(86))
            })],
        );
    }
    #[test]
    fn parse_unclosed_block_comment_suppressions() {
        assert_eq!(
            parse_suppression_comment("/* biome-ignore-all format: explanation")
                .collect::<Vec<_>>(),
            vec![Ok(Suppression {
                categories: vec![(category!("format"), None, None)],
                reason: "explanation",
                kind: SuppressionKind::All,
                range: TextRange::new(TextSize::from(3), TextSize::from(19)),
                reason_range: TextRange::new(TextSize::from(28), TextSize::from(39))
            })],
        );

        assert_eq!(
            parse_suppression_comment("/* biome-ignore-all format: explanation *")
                .collect::<Vec<_>>(),
            vec![Ok(Suppression {
                categories: vec![(category!("format"), None, None)],
                reason: "explanation",
                kind: SuppressionKind::All,
                range: TextRange::new(TextSize::from(3), TextSize::from(19)),
                reason_range: TextRange::new(TextSize::from(28), TextSize::from(39))
            })],
        );

        assert_eq!(
            parse_suppression_comment("/* biome-ignore-all format: explanation /")
                .collect::<Vec<_>>(),
            vec![Ok(Suppression {
                categories: vec![(category!("format"), None, None)],
                reason: "explanation",
                kind: SuppressionKind::All,
                range: TextRange::new(TextSize::from(3), TextSize::from(19)),
                reason_range: TextRange::new(TextSize::from(28), TextSize::from(39))
            })],
        );
    }

    #[test]
    fn parse_multiple_suppression() {
        assert_eq!(
            parse_suppression_comment("// biome-ignore-all parse(foo) parse(dog): explanation")
                .collect::<Vec<_>>(),
            vec![Ok(Suppression {
                categories: vec![
                    (category!("parse"), None, Some("foo")),
                    (category!("parse"), None, Some("dog"))
                ],
                reason: "explanation",
                kind: SuppressionKind::All,
                range: TextRange::new(TextSize::from(3), TextSize::from(19)),
                reason_range: TextRange::new(TextSize::from(43), TextSize::from(54))
            })],
        );

        assert_eq!(
            parse_suppression_comment("/** biome-ignore-all parse(bar) parse(cat): explanation */")
                .collect::<Vec<_>>(),
            vec![Ok(Suppression {
                categories: vec![
                    (category!("parse"), None, Some("bar")),
                    (category!("parse"), None, Some("cat"))
                ],
                reason: "explanation",
                kind: SuppressionKind::All,
                range: TextRange::new(TextSize::from(4), TextSize::from(20)),
                reason_range: TextRange::new(TextSize::from(44), TextSize::from(55))
            })],
        );

        assert_eq!(
            parse_suppression_comment(
                "/**
                  * biome-ignore-all parse(yes) parse(frog): explanation
                  */"
            )
            .collect::<Vec<_>>(),
            vec![Ok(Suppression {
                categories: vec![
                    (category!("parse"), None, Some("yes")),
                    (category!("parse"), None, Some("frog"))
                ],
                reason: "explanation",
                kind: SuppressionKind::All,
                range: TextRange::new(TextSize::from(24), TextSize::from(40)),
                reason_range: TextRange::new(TextSize::from(65), TextSize::from(76))
            })],
        );

        assert_eq!(
            parse_suppression_comment(
                "/**
                  * hello
                  * biome-ignore-all parse(wow) parse(fish): explanation
                  */"
            )
            .collect::<Vec<_>>(),
            vec![Ok(Suppression {
                categories: vec![
                    (category!("parse"), None, Some("wow")),
                    (category!("parse"), None, Some("fish"))
                ],
                reason: "explanation",
                kind: SuppressionKind::All,
                range: TextRange::new(TextSize::from(50), TextSize::from(66)),
                reason_range: TextRange::new(TextSize::from(91), TextSize::from(102))
            })],
        );
    }

    #[test]
    fn diagnostic_missing_category() {
        assert_eq!(
            parse_suppression_comment("// biome-ignore-all (value): explanation")
                .collect::<Vec<_>>(),
            vec![Err(SuppressionDiagnostic {
                message: SuppressionDiagnosticKind::MissingCategory,
                span: TextRange::new(TextSize::from(20), TextSize::from(21))
            })],
        );
    }

    #[test]
    fn parse_multiple_suppression_categories() {
        assert_eq!(
            parse_suppression_comment("// biome-ignore-all format lint: explanation")
                .collect::<Vec<_>>(),
            vec![Ok(Suppression {
                categories: vec![
                    (category!("format"), None, None),
                    (category!("lint"), None, None)
                ],
                reason: "explanation",
                kind: SuppressionKind::All,
                range: TextRange::new(TextSize::from(3), TextSize::from(19)),
                reason_range: TextRange::new(TextSize::from(33), TextSize::from(44))
            })],
        );
    }

    #[test]
    fn check_offset_from() {
        const BASE: &str = "Lorem ipsum dolor sit amet, consectetur adipiscing elit, sed do eiusmod tempor incididunt ut labore et dolore magna aliqua";

        assert_eq!(offset_from(BASE, BASE), TextSize::from(0));

        let (_, substr) = BASE.split_at(55);
        assert_eq!(offset_from(BASE, substr), TextSize::from(55));

        let (_, substr) = BASE.split_at(BASE.len());
        assert_eq!(offset_from(BASE, substr), TextSize::of(BASE));
    }

    #[test]
    fn diagnostic_missing_colon() {
        assert_eq!(
            parse_suppression_comment("// biome-ignore-all format explanation").collect::<Vec<_>>(),
            vec![Err(SuppressionDiagnostic {
                message: SuppressionDiagnosticKind::MissingColon,
                span: TextRange::new(TextSize::from(27), TextSize::from(38))
            })],
        );
    }

    #[test]
    fn diagnostic_missing_reason() {
        assert_eq!(
            parse_suppression_comment("// biome-ignore-all format:").collect::<Vec<_>>(),
            vec![Err(SuppressionDiagnostic {
                message: SuppressionDiagnosticKind::MissingReason,
                span: TextRange::new(TextSize::from(23), TextSize::from(23))
            })],
        );
    }

    #[test]
    fn diagnostic_missing_paren() {
        assert_eq!(
            parse_suppression_comment("// biome-ignore-all format(:").collect::<Vec<_>>(),
            vec![Err(SuppressionDiagnostic {
                message: SuppressionDiagnosticKind::MissingClosingParen,
                span: TextRange::new(TextSize::from(27), TextSize::from(28))
            })],
        );
    }

    #[test]
    fn diagnostic_unknown_category() {
        assert_eq!(
            parse_suppression_comment("// biome-ignore-all unknown: explanation")
                .collect::<Vec<_>>(),
            vec![Err(SuppressionDiagnostic {
                message: SuppressionDiagnosticKind::ParseCategory(String::from("unknown")),
                span: TextRange::new(TextSize::from(20), TextSize::from(27))
            })],
        );
    }
}

#[cfg(test)]
mod test_biome_ignore_invalid {
    use super::parse_suppression_comment;

    #[test]
    fn parse_invalid_suppression() {
        assert_eq!(
            parse_suppression_comment("// biome-ignore-all-start lint: explanation")
                .collect::<Vec<_>>(),
            vec![]
        );
        assert_eq!(
            parse_suppression_comment("// biome-ignore-all-end lint: explanation")
                .collect::<Vec<_>>(),
            vec![]
        );
    }
}
