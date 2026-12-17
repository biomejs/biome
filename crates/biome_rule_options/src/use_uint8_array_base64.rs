use biome_deserialize_macros::{Deserializable, Merge};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Deserialize, Deserializable, Merge, Eq, PartialEq, Serialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct UseUint8ArrayBase64Options {
    /// Report Base64 decoding with `Buffer.from()`. Defaults to `true`.
    #[serde(skip_serializing_if = "Option::<_>::is_none")]
    pub check_buffer_decoding: Option<bool>,
}

impl UseUint8ArrayBase64Options {
    pub const DEFAULT_CHECK_BUFFER_DECODING: bool = true;

    pub fn check_buffer_decoding(&self) -> bool {
        self.check_buffer_decoding
            .unwrap_or(Self::DEFAULT_CHECK_BUFFER_DECODING)
    }
}
