use biome_deserialize_macros::{Deserializable, Merge};
use biome_serialize::Serializable;

#[derive(Default, Clone, Debug, Deserializable, Merge, Eq, PartialEq, Serializable)]
#[serializable(serde)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct NoDeprecatedMediaTypeOptions {
    /// Media types to allow (case-insensitive).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub allow: Option<Box<[String]>>,
}
