use biome_deserialize_macros::{Deserializable, Merge};
use serde::{Deserialize, Serialize};

#[derive(Default, Clone, Debug, Deserialize, Deserializable, Merge, Eq, PartialEq, Serialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct UseConsistentGenericConstructorsOptions {
    /// Where the type arguments of a constructor call must be written.
    #[serde(skip_serializing_if = "Option::<_>::is_none")]
    pub style: Option<GenericConstructorStyle>,
}

impl UseConsistentGenericConstructorsOptions {
    pub const DEFAULT_STYLE: GenericConstructorStyle = GenericConstructorStyle::Constructor;

    /// Returns [`Self::style`] if it is set.
    /// Otherwise, returns [`Self::DEFAULT_STYLE`].
    pub fn style(&self) -> GenericConstructorStyle {
        self.style.unwrap_or(Self::DEFAULT_STYLE)
    }
}

#[derive(
    Clone, Copy, Debug, Default, Deserialize, Deserializable, Merge, Eq, PartialEq, Serialize,
)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum GenericConstructorStyle {
    /// Write type arguments on the constructor call: `const map = new Map<string, number>();`
    #[default]
    Constructor,
    /// Write type arguments on the type annotation: `const map: Map<string, number> = new Map();`
    TypeAnnotation,
}
