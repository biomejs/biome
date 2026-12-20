use biome_deserialize_macros::{Deserializable, Merge};
use serde::{Deserialize, Serialize};
#[derive(Clone, Debug, Default, Deserialize, Deserializable, Merge, Eq, PartialEq, Serialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct NoSkippedTestsOptions {
    /// Allow skipping a test from inside its body when the skip depends on a condition:
    /// `test.skip()` and `test.fixme()` inside an `if` block, and `test.skip(condition)`.
    /// Disabled by default.
    #[serde(skip_serializing_if = "Option::<_>::is_none")]
    pub allow_conditional: Option<bool>,
}

impl NoSkippedTestsOptions {
    pub const DEFAULT_ALLOW_CONDITIONAL: bool = false;

    /// Returns [`Self::allow_conditional`] if it is set.
    /// Otherwise, returns [`Self::DEFAULT_ALLOW_CONDITIONAL`].
    pub fn allow_conditional(&self) -> bool {
        self.allow_conditional
            .unwrap_or(Self::DEFAULT_ALLOW_CONDITIONAL)
    }
}
