#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    Eq,
    PartialEq,
    biome_serialize::Serializable,
    biome_deserialize_macros::Deserializable,
    biome_deserialize_macros::Merge,
)]
#[serializable(serde)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum SortOrder {
    #[default]
    Natural,
    Lexicographic,
}
