use biome_deserialize_macros::{Deserializable, Merge};
use serde::Serialize;
#[derive(Default, Clone, Debug, Deserializable, Merge, Eq, PartialEq, Serialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct NoSecretsOptions {
    /// Set entropy threshold (default is 41).
    #[serde(skip_serializing_if = "Option::<_>::is_none")]
    pub entropy_threshold: Option<u16>,
}
