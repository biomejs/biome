use biome_deserialize_macros::{Deserializable, Merge};
use serde::Serialize;
#[derive(Default, Clone, Debug, Deserializable, Merge, Eq, PartialEq, Serialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct NoRootTypeOptions {
    /// A list of disallowed root types (e.g. "mutation" and/or "subscription").
    /// The values of the list are case-insensitive.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub disallow: Vec<String>,
}
