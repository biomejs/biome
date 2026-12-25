use biome_deserialize_macros::{Deserializable, Merge};
use biome_serialize::Serializable;

#[derive(Default, Clone, Debug, Deserializable, Merge, Eq, PartialEq, Serializable)]
#[serializable(serde)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct UseSetHasOptions {
    /// The smallest number of items an array must have before the rule reports it (default: 0).
    ///
    /// When this is greater than `0`, the rule only reports arrays whose number of items is
    /// written directly in the code, such as `[1, 2, 3]`, `Array.of(1, 2, 3)`, or `new Array(3)`.
    #[serde(skip_serializing_if = "Option::<_>::is_none")]
    pub minimum_items: Option<u32>,
}

impl UseSetHasOptions {
    pub const DEFAULT_MINIMUM_ITEMS: u32 = 0;

    /// Returns [`Self::minimum_items`] if it is set.
    /// Otherwise, returns [`Self::DEFAULT_MINIMUM_ITEMS`].
    pub fn minimum_items(&self) -> u32 {
        self.minimum_items.unwrap_or(Self::DEFAULT_MINIMUM_ITEMS)
    }
}
