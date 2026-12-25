use biome_deserialize::{
    Deserializable, DeserializableType, DeserializableValue, DeserializationContext,
};
use biome_deserialize_macros::{Deserializable, Merge};
use biome_serialize::Serializable;
use camino::Utf8Path;

#[derive(Default, Clone, Debug, Deserializable, Merge, Eq, PartialEq, Serializable)]
#[serializable(serde)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct NoUndeclaredDependenciesOptions {
    /// If set to `false`, then the rule will show an error when `devDependencies` are imported. Defaults to `true`.
    #[serde(skip_serializing_if = "Option::<_>::is_none")]
    pub dev_dependencies: Option<DependencyAvailability>,

    /// If set to `false`, then the rule will show an error when `peerDependencies` are imported. Defaults to `true`.
    #[serde(skip_serializing_if = "Option::<_>::is_none")]
    pub peer_dependencies: Option<DependencyAvailability>,

    /// If set to `false`, then the rule will show an error when `optionalDependencies` are imported. Defaults to `true`.
    #[serde(skip_serializing_if = "Option::<_>::is_none")]
    pub optional_dependencies: Option<DependencyAvailability>,

    /// If set to `false`, then the rule will show an error when `bundleDependencies` are imported. Defaults to `true`.
    #[serde(skip_serializing_if = "Option::<_>::is_none")]
    pub bundle_dependencies: Option<DependencyAvailability>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serializable)]
#[serializable(serde)]
#[serde(untagged)]
pub enum DependencyAvailability {
    /// Dependencies are always available or unavailable.
    Bool(bool),

    /// Dependencies are available in files that matches any of the globs.
    Patterns(Box<[biome_glob::Glob]>),
}

impl biome_deserialize::Merge for DependencyAvailability {
    fn merge_with(&mut self, other: Self) {
        *self = other;
    }
}

impl Default for DependencyAvailability {
    fn default() -> Self {
        Self::Bool(true)
    }
}

impl Deserializable for DependencyAvailability {
    fn deserialize<V: DeserializableValue>(
        ctx: &mut dyn DeserializationContext<State = V::State>,
        value: &V,
        name: &str,
    ) -> Option<Self> {
        Some(if value.visitable_type(ctx)? == DeserializableType::Bool {
            Self::Bool(<bool as Deserializable>::deserialize(ctx, value, name)?)
        } else {
            Self::Patterns(Deserializable::deserialize(ctx, value, name)?)
        })
    }
}

#[cfg(feature = "schema")]
impl schemars::JsonSchema for DependencyAvailability {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        std::borrow::Cow::Borrowed("DependencyAvailability")
    }

    fn json_schema(_generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({
            "oneOf": [
                {
                    "type": "boolean",
                    "description": "This type of dependency will be always available or unavailable."
                },
                {
                    "type": "array",
                    "items": {
                        "type": "string"
                    },
                    "minItems": 1,
                    "description": "This type of dependency will be available only if the linted file matches any of the globs."
                }
            ]
        })
    }
}

impl DependencyAvailability {
    pub fn is_available(&self, path: &Utf8Path) -> bool {
        match self {
            Self::Bool(b) => *b,
            Self::Patterns(globs) => {
                biome_glob::CandidatePath::new(&path).matches_with_exceptions(globs)
            }
        }
    }
}
