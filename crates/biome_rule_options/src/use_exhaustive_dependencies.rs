use biome_console::markup;
use biome_deserialize::{
    DeserializableTypes, DeserializableValidator, DeserializableValue, DeserializationContext,
    DeserializationDiagnostic, DeserializationVisitor, IsEmpty, TextRange, non_empty,
};
use biome_deserialize_macros::Deserializable;
use biome_diagnostics::Severity;
use biome_rowan::Text;
use biome_serialize::Serializable;

#[derive(Clone, Debug, Default, Deserializable, Eq, PartialEq, Serializable)]
#[serializable(serde)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct UseExhaustiveDependenciesOptions {
    /// Whether to report an error when a dependency is listed in the dependencies array but isn't used. Defaults to true.
    #[serde(skip_serializing_if = "Option::<_>::is_none")]
    pub report_unnecessary_dependencies: Option<bool>,

    /// Whether to report an error when a hook has no dependencies array.
    #[serde(skip_serializing_if = "Option::<_>::is_none")]
    pub report_missing_dependencies_array: Option<bool>,

    /// List of hooks of which the dependencies should be validated.
    #[serde(skip_serializing_if = "Option::<_>::is_none")]
    #[deserializable(validate = "non_empty_optional")]
    pub hooks: Option<Box<[Hook]>>,
}

fn non_empty_optional<T: IsEmpty, S>(
    ctx: &mut dyn DeserializationContext<State = S>,
    value: &Option<T>,
    name: &str,
    range: TextRange,
) -> bool {
    if let Some(value) = value {
        non_empty(ctx, value, name, range)
    } else {
        true
    }
}

impl UseExhaustiveDependenciesOptions {
    pub const DEFAULT_REPORT_UNNECESSARY_DEPENDENCIES: bool = true;
    pub const DEFAULT_REPORT_MISSING_DEPENDENCIES_ARRAY: bool = false;

    /// Returns [`Self::report_unnecessary_dependencies`] if it is set.
    /// Otherwise, returns [`Self::DEFAULT_REPORT_UNNECESSARY_DEPENDENCIES`].
    pub fn report_unnecessary_dependencies(&self) -> bool {
        self.report_unnecessary_dependencies
            .unwrap_or(Self::DEFAULT_REPORT_UNNECESSARY_DEPENDENCIES)
    }

    /// Returns [`Self::report_missing_dependencies_array`] if it is set.
    /// Otherwise, returns [`Self::DEFAULT_REPORT_MISSING_DEPENDENCIES_ARRAY`].
    pub fn report_missing_dependencies_array(&self) -> bool {
        self.report_missing_dependencies_array
            .unwrap_or(Self::DEFAULT_REPORT_MISSING_DEPENDENCIES_ARRAY)
    }
}

impl biome_deserialize::Merge for UseExhaustiveDependenciesOptions {
    fn merge_with(&mut self, other: Self) {
        self.report_unnecessary_dependencies
            .merge_with(other.report_unnecessary_dependencies);
        self.report_missing_dependencies_array
            .merge_with(other.report_missing_dependencies_array);
        if let Some(hooks) = other.hooks {
            self.hooks = Some(hooks);
        }
    }
}

#[derive(Clone, Debug, Default, Deserializable, Eq, PartialEq, Serializable)]
#[serializable(serde)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
#[deserializable(with_validator)]
pub struct Hook {
    /// The name of the hook.
    #[deserializable(validate = "non_empty")]
    pub name: Box<str>,

    /// The "position" of the closure function, starting from zero.
    ///
    /// For example, for React's `useEffect()` hook, the closure index is 0.
    pub closure_index: Option<u8>,

    /// The "position" of the array of dependencies, starting from zero.
    ///
    /// For example, for React's `useEffect()` hook, the dependencies index is 1.
    pub dependencies_index: Option<u8>,

    /// Whether the result of the hook is stable.
    ///
    /// Set to `true` to mark the identity of the hook's return value as stable,
    /// or use a number/an array of numbers to mark the "positions" in the
    /// return array as stable.
    ///
    /// For example, for React's `useRef()` hook the value would be `true`,
    /// while for `useState()` it would be `[1]`.
    pub stable_result: Option<StableHookResult>,
}

impl DeserializableValidator for Hook {
    fn validate<S>(
        &mut self,
        ctx: &mut dyn DeserializationContext<State = S>,
        _name: &str,
        range: TextRange,
    ) -> bool {
        match (self.closure_index, self.dependencies_index) {
            (Some(closure_index), Some(dependencies_index))
                if closure_index == dependencies_index =>
            {
                ctx.report(
                        DeserializationDiagnostic::new(markup! {
                        <Emphasis>"closureIndex"</Emphasis>" and "<Emphasis>"dependenciesIndex"</Emphasis>" may not be the same"
                    })
                            .with_range(range),
                    );

                self.closure_index = None;
                self.dependencies_index = None;
            }
            _ => {}
        }

        true
    }
}

#[derive(Clone, Debug, Default, Eq, Hash, PartialEq)]
pub enum StableHookResult {
    /// Used to indicate the hook does not have a stable result.
    #[default]
    None,

    /// Used to indicate the identity of the result value is stable.
    ///
    /// Note this does not imply internal stability. For instance, the ref
    /// objects returned by React's `useRef()` always have a stable identity,
    /// but their internal value may be mutable.
    Identity,

    /// Used to indicate the hook returns an array and some of its indices have
    /// stable identities.
    ///
    /// For example, React's `useState()` hook returns a stable function at
    /// index 1.
    Indices(Vec<u8>),

    /// Used to indicate the hook returns an object and some of its properties
    /// have stable identities.
    Keys(Vec<String>),
}

#[cfg(feature = "schema")]
impl schemars::JsonSchema for StableHookResult {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        std::borrow::Cow::Borrowed("StableHookResult")
    }

    fn json_schema(_generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({
            "oneOf": [
                {
                    "type": "boolean",
                    "description": "Whether the hook has a stable result."
                },
                {
                    "type": "array",
                    "items": {
                        "type": "integer",
                        "format": "uint8",
                        "minimum": 0,
                        "maximum": 255
                    },
                    "minItems": 1,
                    "description": "Used to indicate the hook returns an array and some of its indices have stable identities."
                },
                {
                    "type": "array",
                    "items": {
                        "type": "string"
                    },
                    "minItems": 1,
                    "description": "Used to indicate the hook returns an object and some of its properties have stable identities."
                }
            ]
        })
    }
}

impl Serializable for StableHookResult {
    fn serialize<S: biome_serialize::Serializer>(
        &self,
        serializer: S,
    ) -> Result<S::Output, S::Error> {
        match self {
            Self::None => false.serialize(serializer),
            Self::Identity => true.serialize(serializer),
            Self::Indices(indices) => indices.serialize(serializer),
            Self::Keys(keys) => keys.serialize(serializer),
        }
    }
}

biome_serialize::impl_serde!(StableHookResult);

impl biome_deserialize::Deserializable for StableHookResult {
    fn deserialize<V: DeserializableValue>(
        ctx: &mut dyn DeserializationContext<State = V::State>,
        value: &V,
        name: &str,
    ) -> Option<Self> {
        value.deserialize(ctx, StableResultVisitor, name)
    }
}

struct StableResultVisitor;
impl<S> DeserializationVisitor<S> for StableResultVisitor {
    type Output = StableHookResult;

    const EXPECTED_TYPE: DeserializableTypes = DeserializableTypes::ARRAY
        .union(DeserializableTypes::BOOL)
        .union(DeserializableTypes::NUMBER);

    fn visit_array(
        self,
        ctx: &mut dyn DeserializationContext<State = S>,
        items: &mut dyn ExactSizeIterator<Item = Option<Box<dyn DeserializableValue<State = S>>>>,
        range: TextRange,
        _name: &str,
    ) -> Option<Self::Output> {
        let (mut keys, mut indices) = (Vec::new(), Vec::new());

        for value in items {
            if let Some(deserialized) = value.and_then(|v| {
                DeserializableValue::deserialize(&v, ctx, StableResultArrayVisitor, "")
            }) {
                match deserialized {
                    StableResultItem::Key(key) => keys.push(key),
                    StableResultItem::Index(index) => indices.push(index),
                }
            }
        }

        if !keys.is_empty() && !indices.is_empty() {
            ctx.report(
                DeserializationDiagnostic::new(markup! {
                    "Expected either property key names or array indices, not a combination of both"
                })
                .with_range(range),
            );
        }

        if !keys.is_empty() {
            return Some(StableHookResult::Keys(keys));
        }

        if !indices.is_empty() {
            return Some(StableHookResult::Indices(indices));
        }

        Some(StableHookResult::None)
    }

    fn visit_bool(
        self,
        ctx: &mut dyn DeserializationContext<State = S>,
        value: bool,
        range: TextRange,
        _name: &str,
    ) -> Option<Self::Output> {
        match value {
            true => Some(StableHookResult::Identity),
            false => {
                ctx.report(
                    DeserializationDiagnostic::new(
                        markup! { "This hook is configured to not have a stable result" },
                    )
                    .with_custom_severity(Severity::Warning)
                    .with_range(range),
                );
                Some(StableHookResult::None)
            }
        }
    }

    fn visit_number(
        self,
        ctx: &mut dyn DeserializationContext<State = S>,
        value: biome_deserialize::TextNumber,
        range: TextRange,
        name: &str,
    ) -> Option<Self::Output> {
        StableResultIndexVisitor::visit_number(StableResultIndexVisitor, ctx, value, range, name)
            .map(|index| StableHookResult::Indices(vec![index]))
    }
}

enum StableResultItem {
    Key(String),
    Index(u8),
}

struct StableResultArrayVisitor;
impl<S> DeserializationVisitor<S> for StableResultArrayVisitor {
    type Output = StableResultItem;
    const EXPECTED_TYPE: DeserializableTypes =
        DeserializableTypes::STR.union(DeserializableTypes::NUMBER);

    fn visit_str(
        self,
        _ctx: &mut dyn DeserializationContext<State = S>,
        value: Text,
        _range: TextRange,
        _name: &str,
    ) -> Option<Self::Output> {
        Some(StableResultItem::Key(value.to_string()))
    }

    fn visit_number(
        self,
        ctx: &mut dyn DeserializationContext<State = S>,
        value: biome_deserialize::TextNumber,
        range: TextRange,
        name: &str,
    ) -> Option<Self::Output> {
        StableResultIndexVisitor::visit_number(StableResultIndexVisitor, ctx, value, range, name)
            .map(StableResultItem::Index)
    }
}

struct StableResultIndexVisitor;
impl<S> DeserializationVisitor<S> for StableResultIndexVisitor {
    type Output = u8;

    const EXPECTED_TYPE: DeserializableTypes = DeserializableTypes::NUMBER;

    fn visit_number(
        self,
        ctx: &mut dyn DeserializationContext<State = S>,
        value: biome_deserialize::TextNumber,
        range: TextRange,
        _name: &str,
    ) -> Option<Self::Output> {
        match value.parse::<u8>() {
            Ok(index) => Some(index),
            Err(_) => {
                ctx.report(DeserializationDiagnostic::new_out_of_bound_integer(
                    0, 255, range,
                ));
                None
            }
        }
    }
}
