use biome_deserialize_macros::{Deserializable, Merge};
use serde::{Deserialize, Serialize};
#[derive(Default, Clone, Debug, Deserialize, Deserializable, Merge, Eq, PartialEq, Serialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct UseTailwindCanonicalClassesOptions {
    /// The size of `1rem` in pixels, used to compare values in `px` with theme values in `rem`
    /// (default: 16). Use `0` to never compare `px` with `rem`.
    #[serde(skip_serializing_if = "Option::<_>::is_none")]
    pub root_font_size: Option<u16>,
}

impl UseTailwindCanonicalClassesOptions {
    pub const DEFAULT_ROOT_FONT_SIZE: u16 = 16;

    /// Returns [`Self::root_font_size`] if it is set.
    /// Otherwise, returns [`Self::DEFAULT_ROOT_FONT_SIZE`].
    pub fn root_font_size(&self) -> u16 {
        self.root_font_size.unwrap_or(Self::DEFAULT_ROOT_FONT_SIZE)
    }
}
