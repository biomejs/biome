use biome_deserialize_macros::Deserializable;
use serde::Serialize;

#[derive(Clone, Copy, Debug, Deserializable, Eq, PartialEq, Serialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum TailwindUtilityCategory {
    /// Sizing, positioning, margins, and other utilities that don't set appearance.
    Layout,
    Color,
    Typography,
    Spacing,
    Shape,
    Effects,
    Motion,
}
