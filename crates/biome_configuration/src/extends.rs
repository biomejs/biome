use biome_console::markup;
use biome_deserialize::{
    Deserializable, DeserializableType, DeserializableValue, DeserializationContext,
    DeserializationDiagnostic,
};
use biome_deserialize_macros::Merge;
use biome_diagnostics::Severity;
use biome_serialize::Serializable;

/// The text that stands for [Extends::ExtendsRoot] in a configuration.
const EXTENDS_ROOT: &str = "//";

/// Extends the current configuration with settings from other Biome configurations.
///
/// `"//"` extends the root configuration from any nesting depth. A list extends configurations by
/// relative path or installed package specifier. Biome merges list entries from left to right:
/// later configurations take precedence for single-value options, list entries are combined, and
/// the current configuration is applied last.
#[derive(Clone, Debug, Eq, PartialEq, Merge)]
pub enum Extends {
    List(Box<[Box<str>]>),
    ExtendsRoot,
}

impl Extends {
    pub fn as_list(&self) -> Option<&[Box<str>]> {
        match self {
            Self::List(list) => Some(list),
            Self::ExtendsRoot => None,
        }
    }

    pub const fn extends_root(&self) -> bool {
        matches!(self, Self::ExtendsRoot)
    }
}

impl Default for Extends {
    fn default() -> Self {
        Self::List(Box::new([]))
    }
}

impl Serializable for Extends {
    fn serialize<S: biome_serialize::Serializer>(
        &self,
        serializer: S,
    ) -> Result<S::Output, S::Error> {
        match self {
            Self::List(list) => list.serialize(serializer),
            Self::ExtendsRoot => EXTENDS_ROOT.serialize(serializer),
        }
    }
}

biome_serialize::impl_serde!(Extends);

impl Deserializable for Extends {
    fn deserialize<V: DeserializableValue>(
        ctx: &mut dyn DeserializationContext<State = V::State>,
        value: &V,
        name: &str,
    ) -> Option<Self> {
        Some(if value.visitable_type(ctx)? == DeserializableType::Str {
            let deserialized_value: String = Deserializable::deserialize(ctx, value, name)?;
            if deserialized_value == EXTENDS_ROOT {
                Self::ExtendsRoot
            } else {
                ctx.report(
                    DeserializationDiagnostic::new(markup! {
                        "The `extends` field must be either `//` or an array of paths."
                    })
                    .with_custom_severity(Severity::Error)
                    .with_range(value.range()),
                );
                return None;
            }
        } else {
            Self::List(Deserializable::deserialize(ctx, value, name)?)
        })
    }
}

#[cfg(feature = "schema")]
impl schemars::JsonSchema for Extends {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        std::borrow::Cow::Borrowed("Extends")
    }

    fn json_schema(_generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({
            "description": "Extends the current configuration with settings from other Biome configurations. `//` extends the root configuration from any nesting depth. A list extends configurations by relative path or installed package specifier. Biome merges list entries from left to right: later configurations take precedence for single-value options, list entries are combined, and the current configuration is applied last.",
            "oneOf": [
                {
                    "type": "array",
                    "items": {
                        "type": "string"
                    }
                },
                {
                    "type": "string",
                    "const": "//"
                }
            ]
        })
    }
}
