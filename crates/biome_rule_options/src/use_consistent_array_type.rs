use biome_deserialize_macros::{Deserializable, Merge};
use biome_serialize::Serializable;
use std::str::FromStr;
#[derive(Default, Clone, Debug, Deserializable, Merge, Eq, PartialEq, Serializable)]
#[serializable(serde)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct UseConsistentArrayTypeOptions {
    #[serde(skip_serializing_if = "Option::<_>::is_none")]
    pub syntax: Option<ConsistentArrayType>,
}

#[derive(Clone, Copy, Debug, Default, Deserializable, Merge, Eq, PartialEq, Serializable)]
#[serializable(serde)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum ConsistentArrayType {
    /// `ItemType[]`
    #[default]
    Shorthand,
    /// `Array<ItemType>`
    Generic,
}

impl FromStr for ConsistentArrayType {
    type Err = &'static str;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "shorthand" => Ok(Self::Shorthand),
            "generic" => Ok(Self::Generic),
            _ => Err("Value not supported for array type syntax"),
        }
    }
}
