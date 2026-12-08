use biome_deserialize::yaml::deserialize_from_yaml_ast;
use biome_deserialize::{
    Deserializable, DeserializableTypes, DeserializableValue, DeserializationContext,
    DeserializationVisitor, MapMembers, Text, TextNumber,
};
use biome_diagnostics::Error;
use biome_rowan::TextRange;
use biome_yaml_syntax::YamlRoot;

/// A YAML mapping key with its source range.
#[derive(Debug, Clone)]
pub struct SpannedKey {
    pub text: Text,
    pub range: TextRange,
}

/// A deserialized YAML value paired with its exact source range.
#[derive(Debug, Clone)]
pub struct SpannedNode {
    pub kind: NodeKind,
    pub range: TextRange,
}

/// The resolved YAML 1.2 kind of a [`SpannedNode`].
#[derive(Debug, Clone)]
pub enum NodeKind {
    Null,
    Bool(bool),
    Number(Text),
    Str(Text),
    Seq(Vec<SpannedNode>),
    Map(Vec<(SpannedKey, SpannedNode)>),
    /// Placeholder for a value that failed YAML deserialization and already emitted a diagnostic.
    Invalid,
}

impl SpannedNode {
    pub fn as_str(&self) -> Option<&str> {
        match &self.kind {
            NodeKind::Str(text) => Some(text.text()),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self.kind {
            NodeKind::Bool(value) => Some(value),
            _ => None,
        }
    }

    pub fn as_seq(&self) -> Option<&[Self]> {
        match &self.kind {
            NodeKind::Seq(items) => Some(items),
            _ => None,
        }
    }

    pub fn as_map(&self) -> Option<&[(SpannedKey, Self)]> {
        match &self.kind {
            NodeKind::Map(entries) => Some(entries),
            _ => None,
        }
    }

    pub fn is_null(&self) -> bool {
        matches!(self.kind, NodeKind::Null)
    }

    /// Returns the noun phrase for this node's kind, suitable after "Unexpected".
    pub fn kind_name(&self) -> &'static str {
        match self.kind {
            NodeKind::Null => "null value",
            NodeKind::Bool(_) => "boolean",
            NodeKind::Number(_) => "number",
            NodeKind::Str(_) => "string",
            NodeKind::Seq(_) => "sequence",
            NodeKind::Map(_) => "mapping",
            NodeKind::Invalid => "value",
        }
    }
}

impl Deserializable for SpannedNode {
    fn deserialize<V: DeserializableValue>(
        ctx: &mut dyn DeserializationContext<State = V::State>,
        value: &V,
        name: &str,
    ) -> Option<Self> {
        value.deserialize(ctx, SpannedNodeVisitor, name)
    }
}

struct SpannedNodeVisitor;

impl<S> DeserializationVisitor<S> for SpannedNodeVisitor {
    type Output = SpannedNode;
    const EXPECTED_TYPE: DeserializableTypes = DeserializableTypes::all();

    fn visit_null(
        self,
        _ctx: &mut dyn DeserializationContext<State = S>,
        range: TextRange,
        _name: &str,
    ) -> Option<Self::Output> {
        Some(SpannedNode {
            kind: NodeKind::Null,
            range,
        })
    }

    fn visit_bool(
        self,
        _ctx: &mut dyn DeserializationContext<State = S>,
        value: bool,
        range: TextRange,
        _name: &str,
    ) -> Option<Self::Output> {
        Some(SpannedNode {
            kind: NodeKind::Bool(value),
            range,
        })
    }

    fn visit_number(
        self,
        _ctx: &mut dyn DeserializationContext<State = S>,
        value: TextNumber,
        range: TextRange,
        _name: &str,
    ) -> Option<Self::Output> {
        Some(SpannedNode {
            kind: NodeKind::Number(Text::new_owned(value.text().into())),
            range,
        })
    }

    fn visit_str(
        self,
        _ctx: &mut dyn DeserializationContext<State = S>,
        value: Text,
        range: TextRange,
        _name: &str,
    ) -> Option<Self::Output> {
        Some(SpannedNode {
            kind: NodeKind::Str(value),
            range,
        })
    }

    fn visit_array(
        self,
        ctx: &mut dyn DeserializationContext<State = S>,
        items: &mut dyn ExactSizeIterator<Item = Option<Box<dyn DeserializableValue<State = S>>>>,
        range: TextRange,
        name: &str,
    ) -> Option<Self::Output> {
        let mut nodes = Vec::with_capacity(items.len());
        for item in items.flatten() {
            let item_range = item.range();
            let node = SpannedNode::deserialize(ctx, &item, name).unwrap_or(SpannedNode {
                kind: NodeKind::Invalid,
                range: item_range,
            });
            nodes.push(node);
        }
        Some(SpannedNode {
            kind: NodeKind::Seq(nodes),
            range,
        })
    }

    fn visit_map(
        self,
        ctx: &mut dyn DeserializationContext<State = S>,
        members: &mut MapMembers<'_, S>,
        range: TextRange,
        name: &str,
    ) -> Option<Self::Output> {
        let mut entries = Vec::with_capacity(members.len());
        for member in members.flatten() {
            let (key, value) = member;
            let key_range = key.range();
            let value_range = value.range();
            let Some(key_node) = SpannedNode::deserialize(ctx, &key, name) else {
                continue;
            };
            // Preserve the entry with `Invalid` when value deserialization failed so required-key
            // checks do not emit a duplicate diagnostic for a key that is already present.
            let value_node = SpannedNode::deserialize(ctx, &value, name).unwrap_or(SpannedNode {
                kind: NodeKind::Invalid,
                range: value_range,
            });
            let key_text = match key_node.kind {
                NodeKind::Str(text) | NodeKind::Number(text) => text,
                NodeKind::Bool(value) => Text::new_owned(value.to_string().into_boxed_str()),
                NodeKind::Null => Text::new_static(""),
                NodeKind::Seq(_) | NodeKind::Map(_) | NodeKind::Invalid => continue,
            };
            entries.push((
                SpannedKey {
                    text: key_text,
                    range: key_range,
                },
                value_node,
            ));
        }
        Some(SpannedNode {
            kind: NodeKind::Map(entries),
            range,
        })
    }
}

/// Deserializes `root` into a [`SpannedNode`] tree alongside any YAML deserialization diagnostics
/// (for example, undefined or cyclic aliases).
pub fn deserialize_spanned(root: &YamlRoot) -> (Option<SpannedNode>, Vec<Error>) {
    deserialize_from_yaml_ast::<SpannedNode>(root, "").consume()
}
