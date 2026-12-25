use biome_deserialize_macros::{Deserializable, Merge};
use biome_serialize::Serializable;

#[derive(Clone, Debug, Default, Deserializable, Merge, Eq, PartialEq, Serializable)]
#[serializable(serde)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct UseAsyncPromiseFunctionOptions {
    /// Allows functions whose return type is `any` or `unknown` to not be
    /// `async`. When set to `false`, these functions are reported, because
    /// they might return a Promise. Enabled by default.
    #[serde(skip_serializing_if = "Option::<_>::is_none")]
    pub allow_any: Option<bool>,
}

impl UseAsyncPromiseFunctionOptions {
    pub const DEFAULT_ALLOW_ANY: bool = true;

    /// Returns [`Self::allow_any`] if it is set.
    /// Otherwise, returns [`Self::DEFAULT_ALLOW_ANY`].
    pub fn allow_any(&self) -> bool {
        self.allow_any.unwrap_or(Self::DEFAULT_ALLOW_ANY)
    }
}
