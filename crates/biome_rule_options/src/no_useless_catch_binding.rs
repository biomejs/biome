use biome_deserialize_macros::{Deserializable, Merge};
use biome_serialize::Serializable;
#[derive(Default, Clone, Debug, Deserializable, Merge, Eq, PartialEq, Serializable)]
#[serializable(serde)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
/// Options for the `noUselessCatchBinding` rule.
/// Currently empty; reserved for future extensions (e.g. allowlist of names).
pub struct NoUselessCatchBindingOptions {}
