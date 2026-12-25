use biome_analyze::RulePreset;
use biome_deserialize::{
    Deserializable, DeserializableTypes, DeserializableValue, DeserializationContext,
    DeserializationDiagnostic, DeserializationVisitor, TextRange,
};
use biome_deserialize_macros::Merge;
use biome_rowan::Text;
use biome_serialize::Serializable;
use serde::{Deserialize, Deserializer};
use std::str::FromStr;

/// A preset configuration for enabling a set of rules.
#[cfg_attr(feature = "cli", derive(bpaf::Bpaf))]
#[derive(Clone, Debug, Eq, PartialEq, Merge)]
pub enum PresetConfig {
    FromAnalyzer(RulePreset),
    All,
    None,
}

impl Serializable for PresetConfig {
    fn serialize<S: biome_serialize::Serializer>(
        &self,
        serializer: S,
    ) -> Result<S::Output, S::Error> {
        let s = match self {
            Self::FromAnalyzer(RulePreset::Recommended) => "recommended",
            Self::All => "all",
            Self::None => "none",
        };
        s.serialize(serializer)
    }
}

biome_serialize::impl_serde!(PresetConfig);

impl<'de> Deserialize<'de> for PresetConfig {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let s = <String as Deserialize>::deserialize(deserializer)?;
        match s.as_str() {
            "recommended" => Ok(Self::FromAnalyzer(RulePreset::Recommended)),
            "all" => Ok(Self::All),
            "none" => Ok(Self::None),
            _ => Err(serde::de::Error::custom(format!(
                "Invalid preset value: \"{s}\". Expected \"recommended\", \"all\", or \"none\""
            ))),
        }
    }
}

impl Default for PresetConfig {
    fn default() -> Self {
        Self::FromAnalyzer(RulePreset::Recommended)
    }
}

impl PresetConfig {
    pub const fn is_all(&self) -> bool {
        matches!(self, Self::All)
    }

    pub const fn is_recommended(&self) -> bool {
        matches!(self, Self::FromAnalyzer(RulePreset::Recommended))
    }

    pub const fn is_none(&self) -> bool {
        matches!(self, Self::None)
    }
}

impl Deserializable for PresetConfig {
    fn deserialize<V: DeserializableValue>(
        ctx: &mut dyn DeserializationContext<State = V::State>,
        value: &V,
        name: &str,
    ) -> Option<Self> {
        struct Visitor;
        impl<S> DeserializationVisitor<S> for Visitor {
            type Output = PresetConfig;
            const EXPECTED_TYPE: DeserializableTypes = DeserializableTypes::STR;
            fn visit_str(
                self,
                ctx: &mut dyn DeserializationContext<State = S>,
                value: Text,
                range: TextRange,
                _name: &str,
            ) -> Option<Self::Output> {
                if value == "none" {
                    return Some(PresetConfig::None);
                } else if value == "all" {
                    return Some(PresetConfig::All);
                } else {
                    let result = RulePreset::from_str(&value);
                    match result {
                        Ok(preset) => return Some(PresetConfig::FromAnalyzer(preset)),
                        Err(err) => {
                            ctx.report(DeserializationDiagnostic::new(err).with_range(range));
                        }
                    }
                }

                None
            }
        }
        value.deserialize(ctx, Visitor, name)
    }
}

#[cfg(feature = "schema")]
impl schemars::JsonSchema for PresetConfig {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        std::borrow::Cow::Borrowed("PresetConfig")
    }

    fn json_schema(_generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({
            "type": "string",
            "enum": ["recommended", "all", "none"],
            "description": "A preset configuration for enabling a set of rules."
        })
    }
}
