use biome_deserialize_macros::{Deserializable, Merge};
use serde::{Deserialize, Serialize};
#[derive(Default, Clone, Debug, Deserialize, Deserializable, Merge, Eq, PartialEq, Serialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct NoTailwindUnknownClassesOptions {
    /// Classes to allow, such as classes from a Tailwind CSS plugin or from a
    /// stylesheet that isn't part of the Tailwind CSS configuration. Write each
    /// class without variants or `!`. Defaults to an empty list.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub allowed_classes: Option<Box<[Box<str>]>>,
}

impl NoTailwindUnknownClassesOptions {
    /// Returns [`Self::allowed_classes`] if it is set.
    /// Otherwise, returns an empty list.
    pub fn allowed_classes(&self) -> &[Box<str>] {
        self.allowed_classes.as_deref().unwrap_or_default()
    }
}
