pub use crate::shared::tailwind_utility_category::TailwindUtilityCategory;
use biome_deserialize::{
    Deserializable, DeserializableType, DeserializableValue, DeserializationContext,
};
use biome_deserialize_macros::{Deserializable, Merge};
use biome_serialize::Serializable;

#[derive(Default, Clone, Debug, Deserializable, Merge, Eq, PartialEq, Serializable)]
#[serializable(serde)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct NoTailwindRestyledComponentsOptions {
    /// Additional component-specific exceptions. Defaults to an empty list.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub allow: Option<Box<[TailwindComponentAllowance]>>,
}

impl NoTailwindRestyledComponentsOptions {
    /// Returns [`Self::allow`] if it is set.
    /// Otherwise, returns an empty list.
    pub fn allow(&self) -> &[TailwindComponentAllowance] {
        self.allow.as_deref().unwrap_or_default()
    }
}

#[derive(Default, Clone, Debug, Deserializable, Eq, PartialEq, Serializable)]
#[serializable(serde)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TailwindComponentAllowance {
    /// An exact component name, an array of names, or `"*"` for all components.
    #[deserializable(required)]
    pub components: TailwindAllowedComponents,
    /// Categories allowed on the matching components. Defaults to an empty list.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub categories: Vec<TailwindUtilityCategory>,
    /// Exact classes, including variants and modifiers. Defaults to an empty list.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub classes: Vec<Box<str>>,
    /// Instructions on how to fix the problem, shown in diagnostics for the matching
    /// components in place of the default advice.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub advice: Option<Box<str>>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serializable)]
#[serializable(serde)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(untagged)]
pub enum TailwindAllowedComponents {
    Name(Box<str>),
    Names(Box<[Box<str>]>),
}

impl Default for TailwindAllowedComponents {
    fn default() -> Self {
        Self::Names(Box::default())
    }
}

impl Deserializable for TailwindAllowedComponents {
    fn deserialize<V: DeserializableValue>(
        ctx: &mut dyn DeserializationContext<State = V::State>,
        value: &V,
        name: &str,
    ) -> Option<Self> {
        if value.visitable_type(ctx)? == DeserializableType::Str {
            Deserializable::deserialize(ctx, value, name).map(Self::Name)
        } else {
            Deserializable::deserialize(ctx, value, name).map(Self::Names)
        }
    }
}

impl TailwindAllowedComponents {
    pub fn matches(&self, matches_name: impl Fn(&str) -> bool) -> bool {
        match self {
            Self::Name(name) => name.as_ref() == "*" || matches_name(name),
            Self::Names(names) => names.iter().any(|name| matches_name(name)),
        }
    }
}
