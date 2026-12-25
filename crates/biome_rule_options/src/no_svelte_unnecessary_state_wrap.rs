use biome_deserialize_macros::{Deserializable, Merge};
use biome_serialize::Serializable;

#[derive(Default, Clone, Debug, Deserializable, Merge, Eq, PartialEq, Serializable)]
#[serializable(serde)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct NoSvelteUnnecessaryStateWrapOptions {
    /// Additional class names to treat as already reactive (beyond the built-in `svelte/reactivity` classes).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub additional_reactive_classes: Option<Box<[Box<str>]>>,

    /// When `true`, allows `$state()` wrapping for variables that are reassigned after declaration.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub allow_reassign: Option<bool>,
}

impl NoSvelteUnnecessaryStateWrapOptions {
    pub const DEFAULT_ALLOW_REASSIGN: bool = false;

    /// Returns [`Self::allow_reassign`] if it is set.
    /// Otherwise, returns [`Self::DEFAULT_ALLOW_REASSIGN`].
    pub fn allow_reassign(&self) -> bool {
        self.allow_reassign.unwrap_or(Self::DEFAULT_ALLOW_REASSIGN)
    }

    /// Returns the list of additional reactive classes, or an empty slice if not set.
    pub fn additional_reactive_classes(&self) -> &[Box<str>] {
        self.additional_reactive_classes
            .as_deref()
            .unwrap_or_default()
    }
}
