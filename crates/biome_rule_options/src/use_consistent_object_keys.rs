use biome_deserialize_macros::{Deserializable, Merge};
use biome_serialize::Serializable;
#[derive(Default, Clone, Debug, Deserializable, Merge, Eq, PartialEq, Serializable)]
#[serializable(serde)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct UseConsistentObjectKeysOptions {
    /// The Unicode normalization form that every object key must use so equivalent characters share one encoding. Defaults to `NFC`.
    #[serde(skip_serializing_if = "Option::<_>::is_none")]
    pub form: Option<NormalizationForm>,
}

impl UseConsistentObjectKeysOptions {
    pub const DEFAULT_FORM: NormalizationForm = NormalizationForm::NFC;

    /// Returns [`Self::form`] if it is set
    /// Otherwise, returns [`Self::DEFAULT_FORM`].
    pub fn form(&self) -> NormalizationForm {
        self.form.unwrap_or(Self::DEFAULT_FORM)
    }
}

#[derive(Clone, Copy, Debug, Default, Deserializable, Merge, Eq, Hash, PartialEq, Serializable)]
#[serializable(serde, rename_all = "PascalCase")]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub enum NormalizationForm {
    /// Canonical Decomposition followed by Canonical Composition
    #[default]
    #[serde(rename = "NFC")]
    NFC,
    /// Canonical Decomposition
    #[serde(rename = "NFD")]
    NFD,
    /// Compatibility Decomposition followed by Canonical Composition
    #[serde(rename = "NFKC")]
    NFKC,
    /// Compatibility Decomposition
    #[serde(rename = "NFKD")]
    NFKD,
}
