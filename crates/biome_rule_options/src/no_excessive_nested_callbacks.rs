use biome_deserialize_macros::{Deserializable, Merge};
use biome_serialize::Serializable;

#[derive(Default, Clone, Debug, Deserializable, Merge, Eq, PartialEq, Serializable)]
#[serializable(serde)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct NoExcessiveNestedCallbacksOptions {
    /// Maximum callback nesting depth allowed (default: 5)
    #[serde(skip_serializing_if = "Option::<_>::is_none")]
    pub max: Option<u8>,
}

impl NoExcessiveNestedCallbacksOptions {
    pub const DEFAULT_MAX: u8 = 5;

    /// Returns [`Self::max`] if it is set.
    /// Otherwise, returns [`Self::DEFAULT_MAX`].
    pub fn max(&self) -> u8 {
        self.max.unwrap_or(Self::DEFAULT_MAX)
    }
}
