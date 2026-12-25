use biome_console::markup;
use biome_deserialize::{
    Deserializable, DeserializableTypes, DeserializableValue, DeserializationContext,
    DeserializationDiagnostic, DeserializationVisitor, MapMembers, TextRange,
};
use biome_deserialize_macros::Merge;
use biome_rowan::Text;
use biome_serialize::Serializable;
use rustc_hash::FxHashSet;

#[derive(Default, Clone, Debug, Merge, Eq, PartialEq, Serializable)]
#[serializable(serde)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct UseHookAtTopLevelOptions {
    /// List of function names that should not be treated as hooks.
    /// Functions in this list will be ignored by the rule even if they follow the `use*` naming convention.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ignore: Option<FxHashSet<String>>,
}

impl Deserializable for UseHookAtTopLevelOptions {
    fn deserialize<V: DeserializableValue>(
        ctx: &mut dyn DeserializationContext<State = V::State>,
        value: &V,
        name: &str,
    ) -> Option<Self> {
        value.deserialize(ctx, DeprecatedHooksOptionsVisitor, name)
    }
}

// TODO: remove in Biome 2.0
struct DeprecatedHooksOptionsVisitor;
impl<S> DeserializationVisitor<S> for DeprecatedHooksOptionsVisitor {
    type Output = UseHookAtTopLevelOptions;

    const EXPECTED_TYPE: DeserializableTypes = DeserializableTypes::MAP;

    fn visit_map(
        self,
        ctx: &mut dyn DeserializationContext<State = S>,
        members: &mut MapMembers<'_, S>,
        _range: TextRange,
        _name: &str,
    ) -> Option<Self::Output> {
        const ALLOWED_KEYS: &[&str] = &["hooks", "ignore"];
        let mut ignore = None;

        for (key, value) in members.flatten() {
            let Some(key_text) = Text::deserialize(ctx, &key, "") else {
                continue;
            };
            match key_text.text() {
                "hooks" => {
                    ctx.report(
                        DeserializationDiagnostic::new_deprecated(
                            key_text.text(),
                            value.range()
                        ).with_note(
                            markup! {
                            <Emphasis>"useHookAtTopLevel"</Emphasis>" now uses the React hook naming convention to determine hook calls."
                        })
                    );
                }
                "ignore" => {
                    ignore = Deserializable::deserialize(ctx, &value, key_text.text());
                }
                text => ctx.report(DeserializationDiagnostic::new_unknown_key(
                    text,
                    key.range(),
                    ALLOWED_KEYS,
                )),
            }
        }
        Some(Self::Output { ignore })
    }
}
