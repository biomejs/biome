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
    #[serde(skip_serializing_if = "Option::<_>::is_none")]
    pub allow: Option<AllowedMediaFeatureValues>,
}

impl NoUnknownMediaFeatureValueOptions {
    /// Returns whether [`Self::allow`] contains `value` for the media feature `name`.
    pub fn allows(&self, name: &str, value: &str) -> bool {
        self.allow.iter().flatten().any(|(allowed_name, values)| {
            allowed_name.eq_ignore_ascii_case(name)
                && values
                    .iter()
                    .any(|allowed| allowed.eq_ignore_ascii_case(value))
        })
    }
}

impl biome_deserialize::Merge for NoUnknownMediaFeatureValueOptions {
    fn merge_with(&mut self, other: Self) {
        if let Some(allow) = other.allow {
            self.allow = Some(allow);
        }
    }
}
