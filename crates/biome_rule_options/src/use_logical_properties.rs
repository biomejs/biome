use biome_deserialize_macros::{Deserializable, Merge};
use biome_serialize::Serializable;
#[derive(Default, Clone, Debug, Deserializable, Merge, Eq, PartialEq, Serializable)]
#[serializable(serde)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct UseLogicalPropertiesOptions {
    /// The text direction used to map physical inline properties. Defaults to `"ltr"`.
    #[serde(skip_serializing_if = "Option::<_>::is_none")]
    pub direction: Option<UseLogicalPropertiesDirection>,
}

#[derive(Clone, Copy, Debug, Default, Deserializable, Merge, Eq, PartialEq, Serializable)]
#[serializable(serde)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum UseLogicalPropertiesDirection {
    #[default]
    Ltr,
    Rtl,
}

impl UseLogicalPropertiesOptions {
    pub const DEFAULT_DIRECTION: UseLogicalPropertiesDirection = UseLogicalPropertiesDirection::Ltr;

    pub fn direction(&self) -> UseLogicalPropertiesDirection {
        self.direction.unwrap_or(Self::DEFAULT_DIRECTION)
    }
}
