use biome_analyze::{
    AddVisitor, Phases, QueryMatch, Queryable, Rule, RuleDiagnostic, RuleSource, ServiceBag,
    Visitor, VisitorContext, context::RuleContext, declare_lint_rule,
};
use biome_console::markup;
use biome_css_syntax::keywords::{
    MEDIA_FEATURES, MediaFeature, MediaFeatureValueType, NUMBER_MATH_FUNCTIONS, RESOLUTION_UNITS,
    TYPED_MATH_FUNCTIONS,
};
use biome_css_syntax::{
    AnyCssFunction, AnyCssQueryFeature, AnyCssRoot, AnyCssValue, CssIfMediaTest, CssLanguage,
    CssMediaFeatureInParens, CssNumber, CssSyntaxNode, CssSyntaxToken, CssValueAtRule,
    decode_css_identifier,
};
use biome_diagnostics::Severity;
use biome_languages::CssFileSource;
use biome_rowan::{AstNode, SyntaxKindSet, TextRange, WalkEvent, declare_node_union};
use biome_rule_options::no_unknown_media_feature_value::NoUnknownMediaFeatureValueOptions;
use biome_string_case::StrLikeExtension;

use crate::fonts::is_function_keyword;
use crate::utils::strip_vendor_prefix_ignore_ascii_case;

declare_lint_rule! {
    /// Disallow unknown values for media features.
    ///
    /// Each media feature accepts only certain values. For example, `hover` accepts `none` and
    /// `hover`, and `width` accepts a length. A media feature with any other value never matches,
    /// which can prevent the styles that depend on it from being applied.
    ///
    /// The rule doesn't report the following:
    ///
    /// - Unknown media features, which [`noUnknownMediaFeatureName`](https://biomejs.dev/linter/rules/no-unknown-media-feature-name/) reports.
    /// - Unknown units, which [`noUnknownUnit`](https://biomejs.dev/linter/rules/no-unknown-unit/) reports.
    /// - Unknown functions, which [`noUnknownFunction`](https://biomejs.dev/linter/rules/no-unknown-function/) reports.
    /// - Vendor-prefixed functions, such as `-webkit-calc()`, and `env()`.
    /// - The arguments of math functions such as `calc()`.
    /// - Identifiers in files that contain an `@value` rule.
    ///
    /// ## SCSS limitations
    ///
    /// Values that Sass evaluates, such as variables, interpolations, operations, and function
    /// calls, are ignored. `var()` is still reported.
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```css,expect_diagnostic
    /// @media (hover: pointer) {}
    /// ```
    ///
    /// ```css,expect_diagnostic
    /// @media (min-width: 768) {}
    /// ```
    ///
    /// Media queries can't use custom properties.
    ///
    /// ```css,expect_diagnostic
    /// @media (width >= var(--breakpoint)) {}
    /// ```
    ///
    /// ### Valid
    ///
    /// ```css
    /// @media (hover: hover) {}
    /// @media (min-width: 768px) {}
    /// @media (400px <= width <= calc(50rem + 1px)) {}
    /// @media (aspect-ratio: 16 / 9) {}
    /// ```
    ///
    /// ## Options
    ///
    /// ### `allow`
    ///
    /// Type: `Record<string, string[]>`
    ///
    /// Default: `{}`
    ///
    /// Additional values to allow for each media feature, without regard to letter case. Use this
    /// for values that a browser or tool supports but that this rule does not know yet.
    ///
    /// Each key is the name of a media feature, without a `min-`, `max-`, or vendor prefix. For
    /// example, `width` also applies to `min-width` and `max-width`.
    ///
    /// Each value is one of the following:
    ///
    /// - A keyword, such as `sepia`. A keyword without a vendor prefix also allows its prefixed forms.
    /// - A number, such as `768`, or a number with a unit, such as `10px`.
    /// - `*`, which allows any value. Use it to allow functions and ratios.
    ///
    /// ```json,options
    /// {
    ///   "options": {
    ///     "allow": {
    ///       "prefers-color-scheme": ["sepia"],
    ///       "width": ["*"]
    ///     }
    ///   }
    /// }
    /// ```
    ///
    /// #### Valid
    ///
    /// ```css,use_options
    /// @media (prefers-color-scheme: sepia) {}
    /// @media (min-width: var(--breakpoint)) {}
    /// ```
    ///
    pub NoUnknownMediaFeatureValue {
        version: "next",
        name: "noUnknownMediaFeatureValue",
        language: "css",
        recommended: false,
        severity: Severity::Error,
        sources: &[RuleSource::Stylelint("media-feature-name-value-no-unknown").inspired()],
    }
}

declare_node_union! {
    /// A node that contains a media feature. Container features use other parent nodes.
    pub AnyCssMediaFeatureLike = CssMediaFeatureInParens | CssIfMediaTest
}

impl AnyCssMediaFeatureLike {
    fn feature(&self) -> Option<AnyCssQueryFeature> {
        match self {
            Self::CssMediaFeatureInParens(node) => node.feature().ok(),
            Self::CssIfMediaTest(node) => node.test().ok()?.as_any_css_query_feature().cloned(),
        }
    }
}

/// A media feature, with the facts about its file that decide which values can be checked.
#[derive(Clone)]
pub struct MediaFeatureQuery {
    node: AnyCssMediaFeatureLike,
    /// Whether the file contains an `@value` rule.
    has_value_at_rule: bool,
}

impl QueryMatch for MediaFeatureQuery {
    fn text_range(&self) -> TextRange {
        self.node.range()
    }
}

impl Queryable for MediaFeatureQuery {
    type Input = Self;
    type Language = CssLanguage;
    type Output = Self;
    type Services = ();

    fn build_visitor(analyzer: &mut impl AddVisitor<Self::Language>, _: &AnyCssRoot) {
        analyzer.add_visitor(Phases::Syntax, MediaFeatureVisitor::default);
    }

    fn unwrap_match(_: &ServiceBag, query: &Self::Input) -> Self::Output {
        query.clone()
    }
}

#[derive(Default)]
struct MediaFeatureVisitor {
    /// Caches [`has_value_at_rule`], because it scans the whole file. Files without media features
    /// never compute it.
    has_value_at_rule: Option<bool>,
}

impl Visitor for MediaFeatureVisitor {
    type Language = CssLanguage;

    fn visited_kinds(
        &self,
        _: Option<SyntaxKindSet<CssLanguage>>,
    ) -> Option<SyntaxKindSet<CssLanguage>> {
        Some(AnyCssMediaFeatureLike::KIND_SET)
    }

    fn visit(&mut self, event: &WalkEvent<CssSyntaxNode>, mut ctx: VisitorContext<CssLanguage>) {
        let WalkEvent::Enter(node) = event else {
            return;
        };
        let Some(node) = AnyCssMediaFeatureLike::cast_ref(node) else {
            return;
        };
        let has_value_at_rule = *self
            .has_value_at_rule
            .get_or_insert_with(|| has_value_at_rule(ctx.root));
        ctx.match_query(MediaFeatureQuery {
            node,
            has_value_at_rule,
        });
    }
}

pub struct UnknownMediaFeatureValue {
    name: CssSyntaxToken,
    feature: &'static MediaFeature,
    value: AnyCssValue,
}

impl Rule for NoUnknownMediaFeatureValue {
    type Query = MediaFeatureQuery;
    type State = UnknownMediaFeatureValue;
    type Signals = Vec<Self::State>;
    type Options = NoUnknownMediaFeatureValueOptions;

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        let query = ctx.query();
        let Some(query_feature) = query.node.feature() else {
            return Vec::new();
        };
        let (name, values) = match query_feature {
            AnyCssQueryFeature::CssQueryFeaturePlain(node) => {
                (node.name(), [node.value().ok(), None])
            }
            AnyCssQueryFeature::CssQueryFeatureRange(node) => {
                (node.left(), [node.right().ok(), None])
            }
            AnyCssQueryFeature::CssQueryFeatureReverseRange(node) => {
                (node.right(), [node.left().ok(), None])
            }
            AnyCssQueryFeature::CssQueryFeatureRangeInterval(node) => {
                (node.name(), [node.left().ok(), node.right().ok()])
            }
            AnyCssQueryFeature::CssQueryFeatureBoolean(_) => return Vec::new(),
        };
        let Some(name) = name
            .ok()
            .and_then(|name| name.as_css_identifier()?.value_token().ok())
        else {
            return Vec::new();
        };
        let Some(feature) = find_media_feature(&decode_css_identifier(name.text_trimmed())) else {
            return Vec::new();
        };

        let source = ctx.source_type::<CssFileSource>();
        values
            .into_iter()
            .flatten()
            .filter_map(|value| AnyCssValue::cast(value.into_syntax()))
            .filter(|value| {
                accepts_value(feature, value, source, query.has_value_at_rule) == Some(false)
                    && !is_allowed(ctx.options(), feature, value)
            })
            .map(|value| UnknownMediaFeatureValue {
                name: name.clone(),
                feature,
                value,
            })
            .collect()
    }

    fn diagnostic(_ctx: &RuleContext<Self>, state: &Self::State) -> Option<RuleDiagnostic> {
        let name = state.name.text_trimmed();
        let diagnostic = RuleDiagnostic::new(
            rule_category!(),
            state.value.range(),
            markup! {
                "Unknown value for the media feature "<Emphasis>{name}</Emphasis>"."
            },
        )
        .note(markup! {
            "A media feature with an unknown value never matches, which can prevent the styles that depend on it from being applied."
        });

        let diagnostic = match state.feature.value_type {
            Some(MediaFeatureValueType::Boolean) => diagnostic.note(markup! {
                "Use "<Emphasis>"0"</Emphasis>" or "<Emphasis>"1"</Emphasis>" instead."
            }),
            Some(MediaFeatureValueType::Integer) => diagnostic.note(markup! {
                "Use an integer instead, such as "<Emphasis>"8"</Emphasis>"."
            }),
            Some(MediaFeatureValueType::Length) => diagnostic.note(markup! {
                "Use a length with a unit instead, such as "<Emphasis>"40rem"</Emphasis>"."
            }),
            Some(MediaFeatureValueType::Ratio) => diagnostic.note(markup! {
                "Use a ratio instead, such as "<Emphasis>"16 / 9"</Emphasis>"."
            }),
            Some(MediaFeatureValueType::Resolution) => diagnostic.note(markup! {
                "Use a resolution with a unit instead, such as "<Emphasis>"2dppx"</Emphasis>"."
            }),
            None => diagnostic,
        };

        Some(if state.feature.keywords.is_empty() {
            diagnostic
        } else {
            diagnostic.footer_list(
                markup! { "The feature accepts these keywords:" },
                state.feature.keywords,
            )
        })
    }
}

/// Returns the media feature that `name` refers to, ignoring a vendor prefix and a `min-` or
/// `max-` prefix.
fn find_media_feature(name: &str) -> Option<&'static MediaFeature> {
    let find = |name: &str| {
        MEDIA_FEATURES
            .binary_search_by(|feature| feature.name.cmp_ignore_ascii_case(name))
            .ok()
            .map(|index| &MEDIA_FEATURES[index])
    };

    let name = strip_vendor_prefix_ignore_ascii_case(name);
    find(name).or_else(|| {
        let (prefix, name) = name.split_at_checked("min-".len())?;
        if !prefix.eq_ignore_ascii_case("min-") && !prefix.eq_ignore_ascii_case("max-") {
            return None;
        }
        find(name).filter(|feature| feature.is_range)
    })
}

/// Returns whether the `allow` option accepts `value` for `feature`.
fn is_allowed(
    options: &NoUnknownMediaFeatureValueOptions,
    feature: &MediaFeature,
    value: &AnyCssValue,
) -> bool {
    options
        .allow
        .iter()
        .flatten()
        .filter(|(name, _)| name.eq_ignore_ascii_case(feature.name))
        .flat_map(|(_, allowed_values)| allowed_values)
        .any(|allowed| allowed.as_ref() == "*" || matches_allowed_value(value, allowed))
}

/// Returns whether `value` is the identifier, number, or dimension `allowed`.
fn matches_allowed_value(value: &AnyCssValue, allowed: &str) -> bool {
    if let Some(identifier) = value.identifier_text() {
        let identifier = decode_css_identifier(identifier.text());
        return identifier.eq_ignore_ascii_case(allowed)
            || strip_vendor_prefix_ignore_ascii_case(&identifier).eq_ignore_ascii_case(allowed);
    }

    match value {
        // A dimension consists of two tokens. Comparing characters avoids joining them into a
        // string.
        AnyCssValue::CssNumber(_) | AnyCssValue::AnyCssDimension(_) => value
            .syntax()
            .text_trimmed()
            .chars()
            .map(|c| c.to_ascii_lowercase())
            .eq(allowed.chars().map(|c| c.to_ascii_lowercase())),
        _ => false,
    }
}

/// Returns whether `feature` accepts `value`, or `None` if `value` can't be checked.
fn accepts_value(
    feature: &MediaFeature,
    value: &AnyCssValue,
    source: &CssFileSource,
    has_value_at_rule: bool,
) -> Option<bool> {
    if let Some(identifier) = value.identifier_text() {
        let identifier = decode_css_identifier(identifier.text());
        let keyword = strip_vendor_prefix_ignore_ascii_case(&identifier);
        if feature
            .keywords
            .binary_search_by(|item| item.cmp_ignore_ascii_case(keyword))
            .is_ok()
        {
            return Some(true);
        }
        // The identifier may be the name of a value that `@value` declares or imports.
        return (!has_value_at_rule).then_some(false);
    }

    match value {
        AnyCssValue::AnyCssFunction(function) => accepts_function(feature, function, value, source),
        AnyCssValue::CssNumber(number) => Some(match feature.value_type {
            Some(MediaFeatureValueType::Boolean) => {
                number.is_integer() && number_value(number).is_some_and(|n| n == 0.0 || n == 1.0)
            }
            Some(MediaFeatureValueType::Integer) => number.is_integer(),
            Some(MediaFeatureValueType::Length | MediaFeatureValueType::Resolution) => {
                number_value(number) == Some(0.0)
            }
            Some(MediaFeatureValueType::Ratio) => true,
            None => false,
        }),
        AnyCssValue::CssRatio(_) => Some(feature.value_type == Some(MediaFeatureValueType::Ratio)),
        AnyCssValue::AnyCssDimension(dimension) => {
            if dimension.as_css_unknown_dimension().is_some() {
                return None;
            }
            Some(match feature.value_type {
                Some(MediaFeatureValueType::Length) => value.matches_length(),
                // Negative resolutions are valid in media queries, unlike in
                // `AnyCssValue::matches_resolution`.
                Some(MediaFeatureValueType::Resolution) => value
                    .as_css_regular_dimension()
                    .is_some_and(|dimension| dimension.matches_unit(RESOLUTION_UNITS)),
                _ => false,
            })
        }
        _ => None,
    }
}

/// Returns whether `feature` accepts the function `value`, or `None` if `value` can't be checked.
fn accepts_function(
    feature: &MediaFeature,
    function: &AnyCssFunction,
    value: &AnyCssValue,
    source: &CssFileSource,
) -> Option<bool> {
    // Sass may evaluate any other function, including one that shares its name with a CSS function.
    if source.is_scss() && !value.matches_function(&["var"]) {
        return None;
    }
    if let AnyCssFunction::CssFunction(function) = function {
        let name = function
            .name()
            .ok()?
            .as_css_identifier()?
            .value_token()
            .ok()?;
        let name = decode_css_identifier(name.text_trimmed());
        // Custom and vendor-prefixed functions start with a hyphen. The value of `env()` is only
        // known to the browser.
        if name.starts_with('-') || name.eq_ignore_ascii_case("env") || !is_function_keyword(&name)
        {
            return None;
        }
    }

    Some(match feature.value_type {
        Some(MediaFeatureValueType::Length | MediaFeatureValueType::Resolution) => {
            value.matches_function(TYPED_MATH_FUNCTIONS)
        }
        Some(
            MediaFeatureValueType::Boolean
            | MediaFeatureValueType::Integer
            | MediaFeatureValueType::Ratio,
        ) => {
            value.matches_function(TYPED_MATH_FUNCTIONS)
                || value.matches_function(NUMBER_MATH_FUNCTIONS)
        }
        None => false,
    })
}

fn number_value(number: &CssNumber) -> Option<f64> {
    number.value_token().ok()?.text_trimmed().parse().ok()
}

fn has_value_at_rule(root: &AnyCssRoot) -> bool {
    root.syntax()
        .preorder_of_kinds(CssValueAtRule::KIND_SET)
        .next()
        .is_some()
}
