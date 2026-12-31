use biome_analyze::{
    Ast, Rule, RuleDiagnostic, RuleSource, context::RuleContext, declare_lint_rule,
};
use biome_console::markup;
use biome_diagnostics::Severity;
use biome_json_syntax::{AnyJsonValue, JsonMember, JsonRoot, TextRange};
use biome_rowan::{AstNode, AstSeparatedList};
use biome_rule_options::use_package_json_valid_os::UsePackageJsonValidOsOptions;

use crate::utils::is_package_json;

declare_lint_rule! {
    /// Require the `os` field in `package.json` to be a valid list of operating systems.
    ///
    /// The `os` field lists the operating systems that a package can run on, such as `linux` or
    /// `win32`. Package managers compare the field with the operating system of the machine to
    /// decide whether the package can be installed there. A value that isn't an operating system
    /// never matches, so the package may be installed on, or refused by, the wrong machines.
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// The value of the `os` field must be an array:
    ///
    /// ```json,expect_diagnostic,file=package.json
    /// {
    ///     "os": "linux"
    /// }
    /// ```
    ///
    /// Every entry must be a string:
    ///
    /// ```json,expect_diagnostic,file=package.json
    /// {
    ///     "os": ["linux", 32]
    /// }
    /// ```
    ///
    /// An entry can't be empty or contain only spaces:
    ///
    /// ```json,expect_diagnostic,file=package.json
    /// {
    ///     "os": ["linux", ""]
    /// }
    /// ```
    ///
    /// Every entry must be a known operating system:
    ///
    /// ```json,expect_diagnostic,file=package.json
    /// {
    ///     "os": ["windows"]
    /// }
    /// ```
    ///
    /// ### Valid
    ///
    /// ```json,file=package.json
    /// {
    ///     "os": ["darwin", "linux", "!win32"]
    /// }
    /// ```
    ///
    pub UsePackageJsonValidOs {
        version: "2.6.11",
        name: "usePackageJsonValidOs",
        language: "json",
        recommended: true,
        severity: Severity::Warning,
        sources: &[RuleSource::EslintPackageJson("valid-os").same()],
    }
}

/// An invalid value found in an `os` field.
pub struct InvalidOs {
    /// The range of the invalid value: the whole value of the field when it isn't an array,
    /// otherwise one entry of the array.
    range: TextRange,
    kind: InvalidOsKind,
}

impl Rule for UsePackageJsonValidOs {
    type Query = Ast<JsonRoot>;
    type State = InvalidOs;
    type Signals = Box<[Self::State]>;
    type Options = UsePackageJsonValidOsOptions;

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        if !is_package_json(ctx.file_path()) {
            return Box::default();
        }
        let Ok(AnyJsonValue::JsonObjectValue(package)) = ctx.query().value() else {
            return Box::default();
        };

        let mut signals = Vec::new();
        // Every `os` member is checked, so that a duplicated field can't hide an invalid value.
        for member in package.json_member_list().iter().flatten() {
            if !is_os_member(&member) {
                continue;
            }
            match member.value() {
                Ok(AnyJsonValue::JsonArrayValue(array)) => {
                    for entry in array.elements().iter().flatten() {
                        if let Some(kind) = InvalidOsKind::from_entry(&entry) {
                            signals.push(InvalidOs {
                                range: entry.range(),
                                kind,
                            });
                        }
                    }
                }
                // The parser already reports bogus values, and metavariables only appear in
                // GritQL patterns.
                Ok(AnyJsonValue::JsonBogusValue(_) | AnyJsonValue::JsonMetavariable(_))
                | Err(_) => {}
                Ok(value) => signals.push(InvalidOs {
                    range: value.range(),
                    kind: InvalidOsKind::NotArray,
                }),
            }
        }
        signals.into_boxed_slice()
    }

    fn diagnostic(_ctx: &RuleContext<Self>, state: &Self::State) -> Option<RuleDiagnostic> {
        let diagnostic = RuleDiagnostic::new(
            rule_category!(),
            state.range,
            match state.kind {
                InvalidOsKind::NotArray => markup! {
                    "The value of the "<Emphasis>"os"</Emphasis>" field isn't an array."
                },
                InvalidOsKind::NotString => markup! {
                    "This entry of the "<Emphasis>"os"</Emphasis>" field isn't a string."
                },
                InvalidOsKind::Empty => markup! {
                    "This entry of the "<Emphasis>"os"</Emphasis>" field is empty or contains only spaces."
                },
                InvalidOsKind::Unknown => markup! {
                    "This entry of the "<Emphasis>"os"</Emphasis>" field isn't a known operating system."
                },
            },
        );

        Some(match state.kind {
            InvalidOsKind::NotArray => diagnostic
                .note(markup! {
                    "Package managers expect a list of the operating systems that the package supports. They compare the list with the operating system of the machine to decide whether the package can be installed there."
                })
                .note(markup! {
                    "List the supported operating systems in an array, for example "<Emphasis>"[\"darwin\", \"linux\"]"</Emphasis>"."
                }),
            InvalidOsKind::NotString | InvalidOsKind::Empty | InvalidOsKind::Unknown => diagnostic
                .note(markup! {
                    "Package managers compare each entry with the operating system of the machine to decide whether the package can be installed there. An entry that isn't an operating system never matches, so the package may be installed on, or refused by, the wrong machines."
                })
                .footer_list(
                    markup! {
                        "Replace the entry with one of the following operating systems, in quotes. To exclude an operating system instead, add "<Emphasis>"!"</Emphasis>" before its name."
                    },
                    KNOWN_OPERATING_SYSTEMS,
                ),
        })
    }
}

/// The reason an [`InvalidOs`] value is reported.
#[derive(Clone, Copy)]
enum InvalidOsKind {
    /// The value of the `os` field isn't an array.
    NotArray,
    /// An entry of the array isn't a string.
    NotString,
    /// An entry of the array is a string that is empty or holds only whitespace.
    Empty,
    /// An entry of the array is a string that isn't in [`KNOWN_OPERATING_SYSTEMS`].
    Unknown,
}

impl InvalidOsKind {
    /// Returns the reason `entry` is invalid as an entry of the `os` array, or `None` when the
    /// entry is valid.
    ///
    /// A valid entry is one of [`KNOWN_OPERATING_SYSTEMS`], optionally prefixed with `!`. The
    /// comparison is case-sensitive. Bogus values and metavariables return `None`.
    fn from_entry(entry: &AnyJsonValue) -> Option<Self> {
        let text = match entry {
            AnyJsonValue::JsonStringValue(string) => string.inner_string_text().ok()?,
            AnyJsonValue::JsonBogusValue(_) | AnyJsonValue::JsonMetavariable(_) => return None,
            _ => return Some(Self::NotString),
        };
        let text = text.text();
        if text.trim().is_empty() {
            return Some(Self::Empty);
        }

        let operating_system = text.strip_prefix('!').unwrap_or(text);
        KNOWN_OPERATING_SYSTEMS
            .binary_search(&operating_system)
            .is_err()
            .then_some(Self::Unknown)
    }
}

fn is_os_member(member: &JsonMember) -> bool {
    member
        .name()
        .ok()
        .and_then(|name| name.inner_string_text())
        .is_some_and(|name| name.text() == "os")
}

/// The operating systems accepted in the `os` field, sorted for binary search.
const KNOWN_OPERATING_SYSTEMS: &[&str] = &[
    "aix", "android", "darwin", "freebsd", "linux", "openbsd", "sunos", "win32",
];

#[cfg(test)]
mod tests {
    use super::KNOWN_OPERATING_SYSTEMS;

    #[test]
    fn known_operating_systems_are_sorted() {
        for pair in KNOWN_OPERATING_SYSTEMS.windows(2) {
            assert!(
                pair[0] < pair[1],
                "{:?} must come before {:?}",
                pair[1],
                pair[0]
            );
        }
    }
}
