use biome_serialize::Serializable;
use std::num::NonZeroU8;

use biome_deserialize_macros::{Deserializable, Merge};

#[derive(Default, Clone, Debug, Deserializable, Merge, Eq, PartialEq, Serializable)]
#[serializable(serde)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct NoExcessiveNestedCallsOptions {
    /// The maximum number of calls that can be nested inside each other's arguments (default: 3).
    #[serde(skip_serializing_if = "Option::<_>::is_none")]
    pub max: Option<NonZeroU8>,
}

impl NoExcessiveNestedCallsOptions {
    pub const DEFAULT_MAX: NonZeroU8 = NonZeroU8::new(3).unwrap();

    /// Returns [`Self::max`] if it is set.
    /// Otherwise, returns [`Self::DEFAULT_MAX`].
    pub fn max(&self) -> NonZeroU8 {
        self.max.unwrap_or(Self::DEFAULT_MAX)
    }
}
