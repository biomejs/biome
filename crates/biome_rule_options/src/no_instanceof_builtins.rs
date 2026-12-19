use biome_deserialize_macros::{Deserializable, Merge};
use rustc_hash::FxHashSet;
use serde::{Deserialize, Serialize};

#[derive(Default, Clone, Debug, Deserialize, Deserializable, Eq, PartialEq, Serialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct NoInstanceofBuiltinsOptions {
    /// Which built-in constructors to check. Defaults to `"loose"`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub strategy: Option<InstanceofBuiltinsStrategy>,

    /// Additional global constructors to check. Defaults to an empty list. The rule always skips `Array`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub include: Option<FxHashSet<Box<str>>>,

    /// Constructors to skip. Takes precedence over all other options. Defaults to an empty list.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exclude: Option<FxHashSet<Box<str>>>,

    /// Report `instanceof Error` and suggest `Error.isError()` in both strategies. Defaults to `false`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub use_error_is_error: Option<bool>,
}

#[derive(
    Default, Clone, Copy, Debug, Deserialize, Deserializable, Eq, Merge, PartialEq, Serialize,
)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum InstanceofBuiltinsStrategy {
    /// Check primitive wrappers and `Function`.
    #[default]
    Loose,
    /// Also check built-ins such as `Object`, `Map`, `Date`, and typed arrays.
    Strict,
}

impl NoInstanceofBuiltinsOptions {
    pub fn strategy(&self) -> InstanceofBuiltinsStrategy {
        self.strategy.unwrap_or_default()
    }

    pub fn use_error_is_error(&self) -> bool {
        self.use_error_is_error.unwrap_or(false)
    }
}

impl biome_deserialize::Merge for NoInstanceofBuiltinsOptions {
    fn merge_with(&mut self, other: Self) {
        self.strategy.merge_with(other.strategy);
        self.use_error_is_error.merge_with(other.use_error_is_error);
        if other.include.is_some() {
            self.include = other.include;
        }
        if other.exclude.is_some() {
            self.exclude = other.exclude;
        }
    }
}
