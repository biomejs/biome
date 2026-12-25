use biome_console::markup;
use biome_deserialize::{
    DeserializableValidator, DeserializationContext, DeserializationDiagnostic, TextRange,
};
use biome_deserialize_macros::Deserializable;
use biome_serialize::Serializable;
use rustc_hash::FxHashSet;

#[derive(Default, Clone, Debug, Deserializable, Eq, PartialEq, Serializable)]
#[serializable(serde)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
#[deserializable(with_validator)]
pub struct UseUniqueElementIdsOptions {
    /// Component names that accept an `id` prop that does not translate
    /// to a DOM element id.
    #[serde(skip_serializing_if = "Option::<_>::is_none")]
    pub excluded_components: Option<FxHashSet<Box<str>>>,
}

impl biome_deserialize::Merge for UseUniqueElementIdsOptions {
    fn merge_with(&mut self, other: Self) {
        if let Some(excluded_components) = other.excluded_components {
            self.excluded_components = Some(excluded_components);
        }
    }
}

impl DeserializableValidator for UseUniqueElementIdsOptions {
    fn validate<S>(
        &mut self,
        ctx: &mut dyn DeserializationContext<State = S>,
        _name: &str,
        range: TextRange,
    ) -> bool {
        for name in self.excluded_components.iter().flatten() {
            let msg = if name.is_empty() {
                "empty values"
            } else if name.contains('.') {
                "values with dots"
            } else {
                continue;
            };
            ctx.report(
                DeserializationDiagnostic::new(markup!(
                    <Emphasis>"'excludedComponents'"</Emphasis>" does not accept "{msg}"."
                ))
                .with_range(range),
            );
            return false;
        }

        true
    }
}
