use biome_deserialize_macros::{Deserializable, Merge};
use serde::Serialize;
#[derive(Default, Clone, Debug, Deserializable, Merge, Eq, PartialEq, Serialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
/// Configuration for the `useControlLabel` lint rule.
pub struct UseControlLabelOptions {}
