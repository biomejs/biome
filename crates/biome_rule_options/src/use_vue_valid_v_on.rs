use biome_deserialize_macros::{Deserializable, Merge};
use serde::Serialize;
#[derive(Clone, Debug, Default, Deserializable, Merge, Eq, PartialEq, Serialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct UseVueValidVOnOptions {
    /// Additional modifiers that should be considered valid
    pub modifiers: Option<Vec<String>>,
}
