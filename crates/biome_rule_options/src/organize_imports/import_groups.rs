use biome_console::markup;
use biome_deserialize::{Deserializable, DeserializationContext, DeserializationDiagnostic, Text};
use biome_deserialize_macros::Deserializable;
use biome_glob::{CandidatePath, Glob};
use biome_resolver::{is_builtin_bun_module, is_builtin_node_module};
use biome_serialize::Serializable;
use biome_string_case::comparable_token::ComparableToken;

use super::import_source::{ImportSource, ImportSourceKind};

#[derive(Clone, Debug, Default, Deserializable, Eq, PartialEq, Serializable)]
#[serializable(serde)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ImportGroups(Box<[ImportGroup]>);
impl ImportGroups {
    /// Returns `true` if no explicit group is set.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Returns the index of the first group containing `candidate`.
    /// If no group contains `candidate`, then the returned value corresponds to the index of the implicit group.
    /// The index of the implicit group correspond to the number of groups.
    pub fn index(&self, candidate: &ImportCandidate<'_>) -> u16 {
        self.0
            .iter()
            .position(|group| group.contains(candidate))
            .unwrap_or(self.0.len()) as u16
    }

    /// Is there a group that match or unmatch explicitly bare imports?
    pub fn has_bare_matchers(&self) -> bool {
        self.0.iter().any(|group| group.has_bare_matchers())
    }

    /// Returns how many blank lines must separate `first_group` and `second_group`.
    pub fn separated_by_blank_line(&self, first_group: u16, second_group: u16) -> bool {
        self.0
            .get((first_group as usize)..(second_group as usize))
            .is_some_and(|groups| {
                groups
                    .iter()
                    .any(|group| matches!(group, ImportGroup::BlankLine,))
            })
    }
}
impl biome_deserialize::Merge for ImportGroups {
    fn merge_with(&mut self, other: Self) {
        *self = other;
    }
}

pub struct ImportCandidate<'a> {
    pub has_type_token: bool,
    /// Whether the underlying import is a bare (side-effect) import, e.g. `import "polyfill"`.
    pub is_bare: bool,
    pub source: Option<ImportSourceCandidate<'a>>,
}
impl ImportCandidate<'_> {
    /// Match against a list of matchers where negated matchers are handled as exceptions.
    /// Returns `default` if there is no matchers that match.
    pub fn matches_with_exceptions<'b, I>(&self, matchers: I) -> bool
    where
        I: IntoIterator<Item = &'b GroupMatcher>,
        I::IntoIter: DoubleEndedIterator,
    {
        // Iterate in reverse order to avoid unnecessary glob matching.
        for matcher in matchers.into_iter().rev() {
            if matcher.is_raw_match(self) {
                return !matcher.is_negated();
            }
        }
        false
    }
}

/// The text that stands for [ImportGroup::BlankLine] in a configuration.
const BLANK_LINE: &str = ":BLANK_LINE:";

#[derive(Clone, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", schemars(untagged))]
enum ImportGroup {
    #[cfg_attr(feature = "schema", schemars(rename = ":BLANK_LINE:"))]
    BlankLine,
    Matcher(GroupMatcher),
    MatcherList(Box<[GroupMatcher]>),
}
impl ImportGroup {
    fn contains(&self, candidate: &ImportCandidate<'_>) -> bool {
        match self {
            Self::BlankLine => false,
            Self::Matcher(matcher) => matcher.is_match(candidate),
            Self::MatcherList(matchers) => candidate.matches_with_exceptions(matchers.iter()),
        }
    }

    fn has_bare_matchers(&self) -> bool {
        match self {
            Self::BlankLine => false,
            Self::Matcher(group_matcher) => group_matcher.has_bare_matchers(),
            Self::MatcherList(group_matchers) => group_matchers
                .iter()
                .any(|group_matcher| group_matcher.has_bare_matchers()),
        }
    }
}
impl Serializable for ImportGroup {
    fn serialize<S: biome_serialize::Serializer>(
        &self,
        serializer: S,
    ) -> Result<S::Output, S::Error> {
        match self {
            Self::BlankLine => BLANK_LINE.serialize(serializer),
            Self::Matcher(matcher) => matcher.serialize(serializer),
            Self::MatcherList(matchers) => matchers.serialize(serializer),
        }
    }
}

biome_serialize::impl_serde!(ImportGroup);
impl Deserializable for ImportGroup {
    fn deserialize<V: biome_deserialize::DeserializableValue>(
        ctx: &mut dyn DeserializationContext<State = V::State>,
        value: &V,
        name: &str,
    ) -> Option<Self> {
        match value.visitable_type(ctx) {
            Some(biome_deserialize::DeserializableType::Array) => {
                Deserializable::deserialize(ctx, value, name).map(Self::MatcherList)
            }
            Some(biome_deserialize::DeserializableType::Map) => {
                Deserializable::deserialize(ctx, value, name)
                    .map(GroupMatcher::Import)
                    .map(Self::Matcher)
            }
            _ => {
                let value_text = Text::deserialize(ctx, value, name)?;
                if value_text.text() == BLANK_LINE {
                    Some(Self::BlankLine)
                } else {
                    Deserializable::deserialize(ctx, value, name)
                        .map(GroupMatcher::Source)
                        .map(Self::Matcher)
                }
            }
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serializable)]
#[serializable(serde)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(untagged)]
pub enum GroupMatcher {
    Import(ImportMatcher),
    Source(SourceMatcher),
}
impl GroupMatcher {
    pub fn is_negated(&self) -> bool {
        match self {
            Self::Import(_) => false,
            Self::Source(matcher) => matcher.is_negated(),
        }
    }

    pub fn has_bare_matchers(&self) -> bool {
        match self {
            Self::Import(import_matcher) => import_matcher
                .kind
                .is_some_and(|kind_matcher| kind_matcher.kind.is_bare()),
            Self::Source(_source_matcher) => false,
        }
    }

    pub fn is_match(&self, candidate: &ImportCandidate<'_>) -> bool {
        match self {
            Self::Import(matcher) => matcher.is_match(candidate),
            Self::Source(matcher) => candidate
                .source
                .as_ref()
                .is_some_and(|src| matcher.is_match(src)),
        }
    }

    pub fn is_raw_match(&self, candidate: &ImportCandidate<'_>) -> bool {
        match self {
            Self::Import(matcher) => matcher.is_match(candidate),
            Self::Source(matcher) => candidate
                .source
                .as_ref()
                .is_some_and(|src| matcher.is_raw_match(src)),
        }
    }
}
impl Deserializable for GroupMatcher {
    fn deserialize<V: biome_deserialize::DeserializableValue>(
        ctx: &mut dyn DeserializationContext<State = V::State>,
        value: &V,
        name: &str,
    ) -> Option<Self> {
        if value.visitable_type(ctx) == Some(biome_deserialize::DeserializableType::Map) {
            Deserializable::deserialize(ctx, value, name).map(Self::Import)
        } else {
            Deserializable::deserialize(ctx, value, name).map(Self::Source)
        }
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Deserializable, Serializable)]
#[serializable(serde, rename_all = "snake_case")]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ImportMatcher {
    kind: Option<NegatableImportKindMatcher>,
    r#type: Option<bool>,
    source: Option<SourcesMatcher>,
}
impl ImportMatcher {
    pub fn is_match(&self, candidate: &ImportCandidate<'_>) -> bool {
        let matches_kind = self
            .kind
            .as_ref()
            .is_none_or(|kind| kind.is_match(candidate));
        let matches_type = self
            .r#type
            .is_none_or(|r#type| candidate.has_type_token == r#type);
        matches_kind
            && matches_type
            && self.source.as_ref().is_none_or(|src| {
                candidate
                    .source
                    .as_ref()
                    .is_some_and(|candidate_source| src.is_match(candidate_source))
            })
    }
}

/// Kind matcher for [`ImportMatcher::kind`].
///
/// Accepts a plain kind (e.g. `"bare"`) or a negated kind (e.g. `"!bare"`).
#[derive(Clone, Copy, Eq, PartialEq, Serializable)]
#[serializable(serde)]
#[serde(try_from = "String", into = "String")]
pub struct NegatableImportKindMatcher {
    is_negated: bool,
    kind: ImportKindMatcher,
}
impl NegatableImportKindMatcher {
    pub fn is_match(&self, candidate: &ImportCandidate<'_>) -> bool {
        self.kind.is_match(candidate) != self.is_negated
    }
}
impl biome_deserialize::Deserializable for NegatableImportKindMatcher {
    fn deserialize<V: biome_deserialize::DeserializableValue>(
        ctx: &mut dyn DeserializationContext<State = V::State>,
        value: &V,
        name: &str,
    ) -> Option<Self> {
        let text = Text::deserialize(ctx, value, name)?;
        match text.text().parse() {
            Ok(matcher) => Some(matcher),
            Err(error) => {
                ctx.report(
                    biome_deserialize::DeserializationDiagnostic::new(error)
                        .with_range(value.range()),
                );
                None
            }
        }
    }
}
impl std::fmt::Display for NegatableImportKindMatcher {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let negation = if self.is_negated { "!" } else { "" };
        let kind = &self.kind;
        write!(f, "{negation}{kind}")
    }
}
impl std::fmt::Debug for NegatableImportKindMatcher {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Display::fmt(self, f)
    }
}
impl From<NegatableImportKindMatcher> for String {
    fn from(value: NegatableImportKindMatcher) -> Self {
        value.to_string()
    }
}
impl std::str::FromStr for NegatableImportKindMatcher {
    type Err = &'static str;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let (is_negated, value) = if let Some(stripped) = value.strip_prefix('!') {
            (true, stripped)
        } else {
            (false, value)
        };
        let kind = ImportKindMatcher::from_str(value)?;
        Ok(Self { is_negated, kind })
    }
}
impl TryFrom<String> for NegatableImportKindMatcher {
    type Error = &'static str;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        value.parse()
    }
}
#[cfg(feature = "schema")]
impl schemars::JsonSchema for NegatableImportKindMatcher {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        std::borrow::Cow::Borrowed("NegatableImportKindMatcher")
    }
    fn json_schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        let schema = ImportKindMatcher::json_schema(generator);
        if let Some(obj) = schema.as_object() {
            let mut new_obj = obj.clone();
            if let Some(enum_values) = new_obj.get_mut("enum").and_then(|v| v.as_array_mut()) {
                let original_len = enum_values.len();
                for index in 0..original_len {
                    if let Some(val) = enum_values[index].as_str() {
                        enum_values.push(serde_json::Value::from(format!("!{val}")));
                    }
                }
            }
            schemars::Schema::from(new_obj)
        } else {
            schema
        }
    }
}

#[derive(Clone, Copy, Debug, Deserializable, Eq, PartialEq, Serializable)]
#[serializable(serde, rename_all = "PascalCase")]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum ImportKindMatcher {
    #[serde(rename = "bare")]
    Bare,
}
impl ImportKindMatcher {
    fn is_match(&self, candidate: &ImportCandidate<'_>) -> bool {
        match self {
            Self::Bare => candidate.is_bare,
        }
    }

    pub const fn is_bare(&self) -> bool {
        matches!(self, Self::Bare)
    }
}
impl std::fmt::Display for ImportKindMatcher {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let repr = match self {
            Self::Bare => "bare",
        };
        f.write_str(repr)
    }
}
impl std::str::FromStr for ImportKindMatcher {
    type Err = &'static str;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "bare" => Ok(Self::Bare),
            _ => Err("invalid import kind matcher"),
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serializable)]
#[serializable(serde)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(untagged)]
pub enum SourcesMatcher {
    Matcher(SourceMatcher),
    MatcherList(Box<[SourceMatcher]>),
}
impl Deserializable for SourcesMatcher {
    fn deserialize<V: biome_deserialize::DeserializableValue>(
        ctx: &mut dyn DeserializationContext<State = V::State>,
        value: &V,
        name: &str,
    ) -> Option<Self> {
        if value.visitable_type(ctx) == Some(biome_deserialize::DeserializableType::Array) {
            Deserializable::deserialize(ctx, value, name).map(Self::MatcherList)
        } else {
            Deserializable::deserialize(ctx, value, name).map(Self::Matcher)
        }
    }
}
impl SourcesMatcher {
    /// Tests whether the given `candidate` matches this matcher.
    pub fn is_match(&self, candidate: &ImportSourceCandidate) -> bool {
        match self {
            Self::Matcher(matcher) => candidate.matches(matcher),
            Self::MatcherList(matchers) => candidate.matches_with_exceptions(matchers),
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serializable)]
#[serializable(serde)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(untagged)]
pub enum SourceMatcher {
    Predefined(NegatablePredefinedSourceMatcher),
    Glob(Box<ImportSourceGlob>),
}
impl SourceMatcher {
    pub fn is_negated(&self) -> bool {
        match self {
            Self::Predefined(matcher) => matcher.is_negated(),
            Self::Glob(glob) => glob.is_negated(),
        }
    }

    /// Tests whether the given `candidate` matches this matcher.
    pub fn is_match(&self, candidate: &ImportSourceCandidate) -> bool {
        match self {
            Self::Predefined(matcher) => matcher.is_match(candidate),
            Self::Glob(glob) => glob.is_match(candidate),
        }
    }

    /// Tests whether the given `candidate` matches this matcher, ignoring the negation.
    pub fn is_raw_match(&self, candidate: &ImportSourceCandidate) -> bool {
        match self {
            Self::Predefined(matcher) => matcher.is_raw_match(candidate),
            Self::Glob(glob) => glob.is_raw_match(candidate),
        }
    }
}
impl biome_deserialize::Deserializable for SourceMatcher {
    fn deserialize<V: biome_deserialize::DeserializableValue>(
        ctx: &mut dyn DeserializationContext<State = V::State>,
        value: &V,
        name: &str,
    ) -> Option<Self> {
        let text = biome_deserialize::Text::deserialize(ctx, value, name)?;
        if text.ends_with(':') && (text.starts_with(':') || text.starts_with("!:")) {
            match text.parse() {
                Ok(predefined_group) => Some(SourceMatcher::Predefined(predefined_group)),
                Err(_error) => {
                    let diagnostic = if text == ":BLANK_LINE:" {
                        DeserializationDiagnostic::new(markup! {
                            <Emphasis>{":BLANK_LINE:"}</Emphasis>
                            " isn't valid in this position. Remove it."
                        })
                    } else {
                        DeserializationDiagnostic::new(markup! {
                            "The predefined group "
                            <Emphasis>{
                                format_args!("{}", text.strip_prefix("!").unwrap_or(&text))
                            }</Emphasis>
                            " doesn't exist. Use a known predefined group."
                        })
                    };
                    ctx.report(diagnostic.with_range(value.range()));
                    None
                }
            }
        } else {
            Deserializable::deserialize(ctx, value, name).map(SourceMatcher::Glob)
        }
    }
}

#[derive(Clone, Eq, PartialEq, Serializable)]
#[serializable(serde)]
#[serde(try_from = "String", into = "String")]
pub struct NegatablePredefinedSourceMatcher {
    is_negated: bool,
    matcher: PredefinedSourceMatcher,
}
impl NegatablePredefinedSourceMatcher {
    pub fn is_negated(&self) -> bool {
        self.is_negated
    }

    /// Tests whether the given `candidate` matches this matcher.
    pub fn is_match(&self, candidate: &ImportSourceCandidate) -> bool {
        self.is_raw_match(candidate) != self.is_negated
    }

    /// Tests whether the given `candidate` matches this matcher, ignoring the negation.
    pub fn is_raw_match(&self, candidate: &ImportSourceCandidate) -> bool {
        self.matcher.is_match(candidate)
    }
}
impl std::fmt::Display for NegatablePredefinedSourceMatcher {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let negation = if self.is_negated { "!" } else { "" };
        let matcher_repr = &self.matcher;
        write!(f, "{negation}{matcher_repr}")
    }
}
impl std::fmt::Debug for NegatablePredefinedSourceMatcher {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Display::fmt(self, f)
    }
}
impl From<NegatablePredefinedSourceMatcher> for String {
    fn from(value: NegatablePredefinedSourceMatcher) -> Self {
        value.to_string()
    }
}
impl std::str::FromStr for NegatablePredefinedSourceMatcher {
    type Err = &'static str;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let (is_negated, value) = if let Some(stripped) = value.strip_prefix('!') {
            (true, stripped)
        } else {
            (false, value)
        };
        let matcher = PredefinedSourceMatcher::from_str(value)?;
        Ok(Self {
            is_negated,
            matcher,
        })
    }
}
impl TryFrom<String> for NegatablePredefinedSourceMatcher {
    type Error = &'static str;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        value.parse()
    }
}
#[cfg(feature = "schema")]
impl schemars::JsonSchema for NegatablePredefinedSourceMatcher {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        std::borrow::Cow::Borrowed("NegatablePredefinedSourceMatcher")
    }
    fn json_schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        let schema = PredefinedSourceMatcher::json_schema(generator);
        // Get the schema as a JSON object
        if let Some(obj) = schema.as_object() {
            let mut new_obj = obj.clone();
            // Add negated variants to the enum
            if let Some(enum_values) = new_obj.get_mut("enum").and_then(|v| v.as_array_mut()) {
                let original_len = enum_values.len();
                for index in 0..original_len {
                    if let Some(val) = enum_values[index].as_str() {
                        enum_values.push(serde_json::Value::from(format!("!{val}")));
                    }
                }
            }
            schemars::Schema::from(new_obj)
        } else {
            schema
        }
    }
}

#[derive(Clone, Debug, Deserializable, Eq, PartialEq, Serializable)]
#[serializable(serde, rename_all = "PascalCase")]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum PredefinedSourceMatcher {
    #[serde(rename = ":ALIAS:")]
    Alias,
    #[serde(rename = ":BUN:")]
    Bun,
    #[serde(rename = ":NODE:")]
    Node,
    #[serde(rename = ":PACKAGE:")]
    Package,
    #[serde(rename = ":PACKAGE_WITH_PROTOCOL:")]
    ProtocolPackage,
    #[serde(rename = ":PATH:")]
    Path,
    #[serde(rename = ":STYLE:")]
    Style,
    #[serde(rename = ":URL:")]
    Url,
}
impl PredefinedSourceMatcher {
    fn is_match(&self, candidate: &ImportSourceCandidate) -> bool {
        let source_kind = candidate.source_kund();
        let source = candidate.as_str();
        match self {
            Self::Alias => source_kind == ImportSourceKind::Alias,
            Self::Bun => {
                (source_kind == ImportSourceKind::ProtocolPackage && source.starts_with("bun:"))
                    || (source_kind == ImportSourceKind::Package && is_builtin_bun_module(source))
            }
            Self::Node => {
                (source_kind == ImportSourceKind::ProtocolPackage && source.starts_with("node:"))
                    || (source_kind == ImportSourceKind::Package && is_builtin_node_module(source))
            }
            Self::Package => source_kind == ImportSourceKind::Package,
            Self::Path => source_kind == ImportSourceKind::Path,
            Self::ProtocolPackage => source_kind == ImportSourceKind::ProtocolPackage,
            Self::Style => std::path::Path::new(source)
                .extension()
                .is_some_and(|extension| {
                    matches!(
                        extension.as_encoded_bytes(),
                        b"css" | b"less" | b"pcss" | b"sass" | b"scss" | b"sss" | b"styl"
                    )
                }),
            Self::Url => source_kind == ImportSourceKind::Url,
        }
    }
}
impl std::fmt::Display for PredefinedSourceMatcher {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let repr = match self {
            // Don't forget to update `impl std::str::FromStr for PredefinedSourceMatcher`
            Self::Alias => ":ALIAS:",
            Self::Bun => ":BUN:",
            Self::Node => ":NODE:",
            Self::Package => ":PACKAGE:",
            Self::ProtocolPackage => ":PACKAGE_WITH_PROTOCOL:",
            Self::Path => ":PATH:",
            Self::Style => ":STYLE:",
            Self::Url => ":URL:",
        };
        f.write_str(repr)
    }
}
impl std::str::FromStr for PredefinedSourceMatcher {
    type Err = &'static str;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            ":ALIAS:" => Ok(Self::Alias),
            ":BUN:" => Ok(Self::Bun),
            ":NODE:" => Ok(Self::Node),
            ":PACKAGE:" => Ok(Self::Package),
            ":PACKAGE_WITH_PROTOCOL:" => Ok(Self::ProtocolPackage),
            ":PATH:" => Ok(Self::Path),
            ":STYLE:" => Ok(Self::Style),
            ":URL:" => Ok(Self::Url),
            _ => Err("invalid predefined group"),
        }
    }
}

/// Glob to match against import sources.
#[derive(Clone, Debug, Deserializable, Eq, PartialEq, Serializable)]
#[serializable(serde)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ImportSourceGlob(Glob);
impl ImportSourceGlob {
    fn is_negated(&self) -> bool {
        self.0.is_negated()
    }

    /// Tests whether the given import source matches this pattern or not.
    pub fn is_match(&self, import_source: &ImportSourceCandidate) -> bool {
        import_source.path_candidate.matches(&self.0)
    }

    /// Tests whether the given import source matches this pattern or not.
    pub fn is_raw_match(&self, import_source: &ImportSourceCandidate) -> bool {
        import_source.path_candidate.matches_raw(&self.0)
    }
}

/// A candidate import source for matching.
///
/// Constructing candidates has a very small cost associated with it.
/// The cost is amortized by matching against several import source globs.
#[derive(Debug)]
pub struct ImportSourceCandidate<'a> {
    source: &'a ImportSource<ComparableToken>,
    path_candidate: CandidatePath<'a>,
}
impl<'a> ImportSourceCandidate<'a> {
    /// Create a new candidate for matching from the given path.
    pub fn new(source: &'a ImportSource<ComparableToken>) -> Self {
        Self {
            source,
            path_candidate: CandidatePath::new(source.inner().token.text()),
        }
    }

    pub fn source_kund(&self) -> ImportSourceKind {
        self.source.kind()
    }

    /// Returns the original string of this import source.
    pub fn as_str(&self) -> &'a str {
        self.source.inner().token.text()
    }

    /// Tests whether the current path matches `matcher`.
    pub fn matches(&self, matcher: &SourceMatcher) -> bool {
        matcher.is_match(self)
    }

    /// Match against a list of matchers where negated matchers are handled as exceptions.
    /// Returns `default` if there is no matchers that match.
    pub fn matches_with_exceptions<'b, I>(&self, matchers: I) -> bool
    where
        I: IntoIterator<Item = &'b SourceMatcher>,
        I::IntoIter: DoubleEndedIterator,
    {
        // Iterate in reverse order to avoid unnecessary glob matching.
        for matcher in matchers.into_iter().rev() {
            if matcher.is_raw_match(self) {
                return !matcher.is_negated();
            }
        }
        false
    }
}
