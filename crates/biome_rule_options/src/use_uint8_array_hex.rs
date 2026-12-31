use biome_deserialize_macros::{Deserializable, Merge};
use serde::{Deserialize, Serialize};

#[derive(Default, Clone, Debug, Deserialize, Deserializable, Merge, Eq, PartialEq, Serialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct UseUint8ArrayHexOptions {
    /// Check `Buffer.from(text, "hex")` calls. Defaults to `true`.
    #[serde(skip_serializing_if = "Option::<_>::is_none")]
    pub check_buffer_decoding: Option<bool>,
}

impl UseUint8ArrayHexOptions {
    pub const DEFAULT_CHECK_BUFFER_DECODING: bool = true;

    pub fn check_buffer_decoding(&self) -> bool {
        self.check_buffer_decoding
            .unwrap_or(Self::DEFAULT_CHECK_BUFFER_DECODING)
    }
}
