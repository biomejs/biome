use biome_deserialize_macros::Deserializable;
use indexmap::IndexMap;
use rustc_hash::FxBuildHasher;
use serde::Serialize;

/// The allowed values, keyed by media feature name.
pub type AllowedMediaFeatureValues = IndexMap<Box<str>, Box<[Box<str>]>, FxBuildHasher>;

#[derive(Default, Clone, Debug, Deserializable, Eq, PartialEq, Serialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct NoUnknownMediaFeatureValueOptions {
    /// Additional values to allow for each media feature (case-insensitive).
    /// Each key is the name of a media feature, without a `min-`, `max-`, or vendor prefix.
    /// The value `*` allows any value.
    #[serde(skip_serializing_if = "Option::<_>::is_none")]
    pub allow: Option<AllowedMediaFeatureValues>,
}

impl biome_deserialize::Merge for NoUnknownMediaFeatureValueOptions {
    fn merge_with(&mut self, other: Self) {
        if let Some(allow) = other.allow {
            self.allow = Some(allow);
        }
    }
}
