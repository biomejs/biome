use biome_deserialize_macros::Deserializable;
use biome_serialize::Serializable;

#[derive(Default, Clone, Debug, Deserializable, Eq, PartialEq, Serializable)]
#[serializable(serde)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct UsePromiseParamNamesOptions {
    /// Names allowed for the first parameter of the function passed to `new Promise()`.
    /// Each name is also allowed with a leading underscore.
    ///
    /// Default: `["resolve"]`
    #[serde(skip_serializing_if = "Option::<_>::is_none")]
    pub resolve_names: Option<Box<[Box<str>]>>,

    /// Names allowed for the second parameter of the function passed to `new Promise()`.
    /// Each name is also allowed with a leading underscore.
    ///
    /// Default: `["reject"]`
    #[serde(skip_serializing_if = "Option::<_>::is_none")]
    pub reject_names: Option<Box<[Box<str>]>>,
}

impl biome_deserialize::Merge for UsePromiseParamNamesOptions {
    fn merge_with(&mut self, other: Self) {
        if let Some(resolve_names) = other.resolve_names {
            self.resolve_names = Some(resolve_names);
        }
        if let Some(reject_names) = other.reject_names {
            self.reject_names = Some(reject_names);
        }
    }
}

impl UsePromiseParamNamesOptions {
    pub const DEFAULT_RESOLVE_NAMES: &[&str] = &["resolve"];
    pub const DEFAULT_REJECT_NAMES: &[&str] = &["reject"];

    /// Returns [`Self::resolve_names`] if it is set.
    /// Otherwise, returns [`Self::DEFAULT_RESOLVE_NAMES`].
    pub fn resolve_names(&self) -> impl Iterator<Item = &str> + Clone {
        names_or_default(self.resolve_names.as_deref(), Self::DEFAULT_RESOLVE_NAMES)
    }

    /// Returns [`Self::reject_names`] if it is set.
    /// Otherwise, returns [`Self::DEFAULT_REJECT_NAMES`].
    pub fn reject_names(&self) -> impl Iterator<Item = &str> + Clone {
        names_or_default(self.reject_names.as_deref(), Self::DEFAULT_REJECT_NAMES)
    }
}

fn names_or_default<'a>(
    configured: Option<&'a [Box<str>]>,
    default: &'static [&'static str],
) -> impl Iterator<Item = &'a str> + Clone {
    let (configured, default) = match configured {
        Some(configured) => (configured, [].as_slice()),
        None => ([].as_slice(), default),
    };
    configured
        .iter()
        .map(AsRef::as_ref)
        .chain(default.iter().copied())
}
