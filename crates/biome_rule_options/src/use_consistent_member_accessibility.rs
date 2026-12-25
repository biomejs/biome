use biome_deserialize_macros::{Deserializable, Merge};
use biome_serialize::Serializable;
#[derive(Default, Clone, Debug, Deserializable, Merge, Eq, PartialEq, Serializable)]
#[serializable(serde)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct UseConsistentMemberAccessibilityOptions {
    /// The kind of accessibility you want to enforce. Default to "noPublic"
    #[serde(skip_serializing_if = "Option::<_>::is_none")]
    pub accessibility: Option<Accessibility>,
}

#[derive(Clone, Copy, Debug, Default, Deserializable, Merge, Eq, PartialEq, Serializable)]
#[serializable(serde)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub enum Accessibility {
    #[default]
    NoPublic,
    Explicit,
    None,
}
