use biome_deserialize_macros::Deserializable;
use biome_serialize::Serializable;
#[derive(Default, Clone, Debug, Deserializable, Eq, PartialEq, Serializable)]
#[serializable(serde)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct NoBitwiseOperatorsOptions {
    /// Allows a list of bitwise operators to be used as exceptions.
    #[serde(default, skip_serializing_if = "Option::<_>::is_none")]
    pub allow: Option<Box<[Box<str>]>>,
}

impl biome_deserialize::Merge for NoBitwiseOperatorsOptions {
    fn merge_with(&mut self, other: Self) {
        if let Some(allow) = other.allow {
            self.allow = Some(allow);
        }
    }
}
