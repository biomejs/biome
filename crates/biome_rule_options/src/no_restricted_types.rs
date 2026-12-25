use biome_deserialize::{
    Deserializable, DeserializableType, DeserializableValue, DeserializationContext,
};
use biome_deserialize_macros::Deserializable;
use biome_serialize::Serializable;
use rustc_hash::FxHashMap;

#[derive(Default, Clone, Debug, Deserializable, Eq, PartialEq, Serializable)]
#[serializable(serde)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct NoRestrictedTypesOptions {
    #[serde(skip_serializing_if = "Option::<_>::is_none")]
    pub types: Option<FxHashMap<Box<str>, CustomRestrictedType>>,
}

impl biome_deserialize::Merge for NoRestrictedTypesOptions {
    fn merge_with(&mut self, other: Self) {
        if let Some(types) = other.types {
            self.types = Some(types);
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serializable)]
#[serializable(serde)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(untagged)]
pub enum CustomRestrictedType {
    Plain(Box<str>),
    WithOptions(CustomRestrictedTypeOptions),
}

impl From<CustomRestrictedType> for CustomRestrictedTypeOptions {
    fn from(options: CustomRestrictedType) -> Self {
        match options {
            CustomRestrictedType::Plain(message) => Self {
                message,
                use_instead: None,
            },
            CustomRestrictedType::WithOptions(options) => options,
        }
    }
}

impl Deserializable for CustomRestrictedType {
    fn deserialize<V: DeserializableValue>(
        ctx: &mut dyn DeserializationContext<State = V::State>,
        value: &V,
        name: &str,
    ) -> Option<Self> {
        if value.visitable_type(ctx)? == DeserializableType::Str {
            biome_deserialize::Deserializable::deserialize(ctx, value, name).map(Self::Plain)
        } else {
            biome_deserialize::Deserializable::deserialize(ctx, value, name).map(Self::WithOptions)
        }
    }
}

#[derive(
    Debug, Clone, Default, biome_deserialize_macros::Deserializable, Serializable, Eq, PartialEq,
)]
#[serializable(serde)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct CustomRestrictedTypeOptions {
    pub message: Box<str>,
    #[serde(rename = "use")]
    pub use_instead: Option<String>,
}
