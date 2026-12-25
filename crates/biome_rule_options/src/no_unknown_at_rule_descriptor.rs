use biome_deserialize_macros::{Deserializable, Merge};
use biome_serialize::Serializable;
#[derive(Default, Clone, Debug, Deserializable, Merge, Eq, PartialEq, Serializable)]
#[serializable(serde)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct NoUnknownAtRuleDescriptorOptions {
    /// Descriptor names to allow in any at-rule (case-insensitive).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub allow: Option<Box<[Box<str>]>>,
}

impl NoUnknownAtRuleDescriptorOptions {
    /// Returns [`Self::allow`] if it is set.
    /// Otherwise, returns an empty slice.
    pub fn allow(&self) -> &[Box<str>] {
        self.allow.as_deref().unwrap_or_default()
    }
}
