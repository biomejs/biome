use biome_deserialize_macros::{Deserializable, Merge};
use biome_serialize::Serializable;
use std::str::FromStr;

#[derive(Default, Clone, Debug, Deserializable, Merge, Eq, PartialEq, Serializable)]
#[serializable(serde)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct UseConsistentTypeDefinitionsOptions {
    #[serde(skip_serializing_if = "Option::<_>::is_none")]
    pub style: Option<ConsistentTypeDefinition>,
}

#[derive(Clone, Copy, Debug, Default, Deserializable, Merge, Eq, PartialEq, Serializable)]
#[serializable(serde)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum ConsistentTypeDefinition {
    /// Prefer using `interface` for object type definitions
    #[default]
    Interface,
    /// Prefer using `type` for object type definitions
    Type,
}

impl FromStr for ConsistentTypeDefinition {
    type Err = &'static str;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "interface" => Ok(Self::Interface),
            "type" => Ok(Self::Type),
            _ => Err("Value not supported for consistent type definition style"),
        }
    }
}
