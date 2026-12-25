use biome_deserialize_macros::{Deserializable, Merge};
use biome_serialize::Serializable;
#[derive(Clone, Debug, Deserializable, Merge, Eq, PartialEq, Serializable, Default)]
#[serializable(serde)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct UseVueMultiWordComponentNamesOptions {
    /// Component names to ignore (allowed to be single-word).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub ignores: Vec<String>,
}
