use biome_deserialize_macros::{Deserializable, Merge};
use biome_serialize::Serializable;

#[derive(Default, Clone, Debug, Deserializable, Merge, Eq, PartialEq, Serializable)]
#[serializable(serde)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct UseVueConsistentDefinePropsDeclarationOptions {
    #[serde(skip_serializing_if = "Option::<_>::is_none")]
    pub style: Option<DeclarationStyle>,
}

#[derive(Default, Clone, Debug, Deserializable, Merge, Eq, PartialEq, Serializable)]
#[serializable(serde)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum DeclarationStyle {
    /// defineProps<{...}>()
    #[default]
    Type,
    /// defineProps({...})
    Runtime,
}
