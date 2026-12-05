use biome_deserialize_macros::{Deserializable, Merge};
use serde::{Deserialize, Serialize};

#[derive(Default, Clone, Debug, Deserialize, Deserializable, Merge, Eq, PartialEq, Serialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct NoArrayReverseOptions {
    /// Allow `reverse()` calls whose return value isn't used, such as `array.reverse();`.
    /// Enabled by default.
    #[serde(skip_serializing_if = "Option::<_>::is_none")]
    pub allow_expression_statement: Option<bool>,
}

impl NoArrayReverseOptions {
    pub const DEFAULT_ALLOW_EXPRESSION_STATEMENT: bool = true;

    /// Returns [`Self::allow_expression_statement`] if it is set.
    /// Otherwise, returns [`Self::DEFAULT_ALLOW_EXPRESSION_STATEMENT`].
    pub fn allow_expression_statement(&self) -> bool {
        self.allow_expression_statement
            .unwrap_or(Self::DEFAULT_ALLOW_EXPRESSION_STATEMENT)
    }
}
