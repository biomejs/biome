use biome_deserialize_macros::Deserializable;
use biome_serialize::Serializable;
#[derive(Default, Clone, Debug, Deserializable, Eq, PartialEq, Serializable)]
#[serializable(serde, rename_all = "snake_case")]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct NoLeakedRenderOptions {}

impl biome_deserialize::Merge for NoLeakedRenderOptions {
    fn merge_with(&mut self, _other: Self) {}
}
