//! Implementation of [DeserializableValue] for the JSON data format.
use crate::{
    DefaultDeserializationContext, Deserializable, DeserializableValue, DeserializationContext,
    Deserialized, ErasedDeserializationVisitor, TextNumber, diagnostics::DeserializableType,
};
use biome_diagnostics::{DiagnosticExt, Error};
use biome_json_parser::{JsonParserOptions, parse_json};
use biome_json_syntax::{AnyJsonValue, JsonMemberName, JsonRoot, T};
use biome_rowan::{AstNode, AstSeparatedList, Text, TokenText};

#[cfg(feature = "serde")]
use crate::{DeserializationVisitor, MapMembers};

/// It attempts to parse and deserialize a source file in JSON. Diagnostics from the parse phase
/// are consumed and joined with the diagnostics emitted during the deserialization.
///
/// The data structures that need to be deserialized have to implement the [Deserializable] trait.
/// For most data structures, this can be achieved using the
/// [biome_deserialize_macros::Deserializable] derive.
///
/// `name` corresponds to the name used in a diagnostic to designate the deserialized value.
///
/// ## Examples
///
/// ```
/// use biome_deserialize::json::deserialize_from_json_str;
/// use biome_deserialize_macros::Deserializable;
/// use biome_json_parser::JsonParserOptions;
///
/// #[derive(Debug, Default, Deserializable, Eq, PartialEq)]
/// struct NewConfiguration {
///     lorem: String
/// }
///
/// let source = r#"{ "lorem": "ipsum" }"#;
/// let deserialized = deserialize_from_json_str::<NewConfiguration>(&source, JsonParserOptions::default(), "");
/// assert!(!deserialized.has_errors());
/// assert_eq!(deserialized.into_deserialized().unwrap(), NewConfiguration { lorem: "ipsum".to_string() });
/// ```
pub fn deserialize_from_json_str<Output: Deserializable>(
    source: &str,
    options: JsonParserOptions,
    id: &str,
) -> Deserialized<Output> {
    let parse = parse_json(source, options);
    let Deserialized {
        diagnostics,
        deserialized,
    } = deserialize_from_json_ast::<Output>(&parse.tree(), id);
    let errors = parse
        .into_diagnostics()
        .into_iter()
        .map(Error::from)
        .chain(diagnostics)
        .map(|diagnostic| diagnostic.with_file_source_code(source))
        .collect::<Vec<_>>();
    Deserialized {
        diagnostics: errors,
        deserialized,
    }
}

pub fn deserialize_from_str<Output: Deserializable>(source: &str) -> Deserialized<Output> {
    deserialize_from_json_str(source, JsonParserOptions::default(), "")
}

/// Attempts to deserialize a JSON AST, given the `Output`.
///
/// `id` corresponds to the identifier of the deserialized value.
pub fn deserialize_from_json_ast<Output: Deserializable>(
    parse: &JsonRoot,
    id: &str,
) -> Deserialized<Output> {
    let mut ctx = DefaultDeserializationContext::new(id);
    let deserialized = deserialize_from_json_ast_with_context(parse, &mut ctx);
    Deserialized {
        diagnostics: ctx.diagnostics,
        deserialized,
    }
}

/// Attempts to deserialize a JSON AST using a caller-provided context.
///
/// Parse diagnostics are owned by the parser result. Deserialization diagnostics
/// are reported through `ctx`.
pub fn deserialize_from_json_ast_with_context<Output: Deserializable>(
    parse: &JsonRoot,
    ctx: &mut dyn DeserializationContext<State = ()>,
) -> Option<Output> {
    parse
        .value()
        .ok()
        .and_then(|value| Output::deserialize(ctx, &value, ""))
}

impl DeserializableValue for AnyJsonValue {
    type State = ();

    fn range(&self) -> biome_rowan::TextRange {
        AstNode::range(self)
    }

    fn deserialize_erased(
        &self,
        ctx: &mut dyn DeserializationContext<State = ()>,
        visitor: &mut dyn ErasedDeserializationVisitor<()>,
        name: &str,
    ) {
        let range = AstNode::range(self);
        match self {
            Self::JsonArrayValue(array) => {
                let mut items = array.elements().iter().map(|x| {
                    x.ok()
                        .map(|item| Box::new(item) as Box<dyn DeserializableValue<State = ()>>)
                });
                visitor.visit_array(ctx, &mut items, range, name)
            }
            Self::JsonBogusValue(_) => {
                // The parser should emit an error about this node
                // No need to emit another diagnostic.
            }
            Self::JsonMetavariable(_) => {
                // Metavariables are for GritQL pattern matching only
                // They can't be deserialized.
            }
            Self::JsonBooleanValue(value) => {
                let Ok(value) = value.value_token() else {
                    return;
                };
                visitor.visit_bool(ctx, value.kind() == T![true], range, name)
            }
            Self::JsonNullValue(_) => visitor.visit_null(ctx, range, name),
            Self::JsonNumberValue(value) => {
                let Ok(value) = value.value_token() else {
                    return;
                };
                let token_text = value.token_text_trimmed();
                visitor.visit_number(ctx, TextNumber(token_text), range, name)
            }
            Self::JsonObjectValue(object) => {
                let mut members = object.json_member_list().iter().map(|member| {
                    let member = member.ok()?;
                    // Extract JsonMemberName from AnyJsonMemberName
                    let name = match member.name().ok()? {
                        biome_json_syntax::AnyJsonMemberName::JsonMemberName(n) => n,
                        // Metavariables and bogus nodes can't be deserialized
                        _ => return None,
                    };
                    Some((
                        Box::new(name) as Box<dyn DeserializableValue<State = ()>>,
                        Box::new(member.value().ok()?) as Box<dyn DeserializableValue<State = ()>>,
                    ))
                });
                visitor.visit_map(ctx, &mut members, range, name)
            }
            Self::JsonStringValue(value) => {
                let Ok(text) = value.inner_string_text() else {
                    return;
                };
                visitor.visit_str(ctx, unescape_json_string(text), range, name)
            }
        }
    }

    fn visitable_type(
        &self,
        _ctx: &mut dyn DeserializationContext<State = ()>,
    ) -> Option<DeserializableType> {
        match self {
            Self::JsonArrayValue(_) => Some(DeserializableType::Array),
            Self::JsonBogusValue(_) => None,
            Self::JsonBooleanValue(_) => Some(DeserializableType::Bool),
            Self::JsonMetavariable(_) => None,
            Self::JsonNullValue(_) => Some(DeserializableType::Null),
            Self::JsonNumberValue(_) => Some(DeserializableType::Number),
            Self::JsonObjectValue(_) => Some(DeserializableType::Map),
            Self::JsonStringValue(_) => Some(DeserializableType::Str),
        }
    }
}

#[cfg(feature = "serde")]
impl Deserializable for serde_json::Value {
    fn deserialize<V: DeserializableValue>(
        ctx: &mut dyn DeserializationContext<State = V::State>,
        value: &V,
        name: &str,
    ) -> Option<Self> {
        struct Visitor;
        impl<S> DeserializationVisitor<S> for Visitor {
            type Output = serde_json::Value;
            const EXPECTED_TYPE: crate::DeserializableTypes = crate::DeserializableTypes::all();
            fn visit_null(
                self,
                _ctx: &mut dyn DeserializationContext<State = S>,
                _range: biome_rowan::TextRange,
                _name: &str,
            ) -> Option<Self::Output> {
                Some(serde_json::Value::Null)
            }

            fn visit_bool(
                self,
                _ctx: &mut dyn DeserializationContext<State = S>,
                value: bool,
                _range: biome_rowan::TextRange,
                _name: &str,
            ) -> Option<Self::Output> {
                Some(serde_json::Value::Bool(value))
            }

            fn visit_number(
                self,
                ctx: &mut dyn DeserializationContext<State = S>,
                value: TextNumber,
                _range: biome_rowan::TextRange,
                _name: &str,
            ) -> Option<Self::Output> {
                match serde_json::from_str(value.text()) {
                    Ok(num) => Some(serde_json::Value::Number(num)),
                    Err(err) => {
                        ctx.report(crate::DeserializationDiagnostic::new(err.to_string()));
                        None
                    }
                }
            }

            fn visit_str(
                self,
                _ctx: &mut dyn DeserializationContext<State = S>,
                value: Text,
                _range: biome_rowan::TextRange,
                _name: &str,
            ) -> Option<Self::Output> {
                Some(serde_json::Value::String(value.text().to_string()))
            }

            fn visit_array(
                self,
                ctx: &mut dyn DeserializationContext<State = S>,
                values: &mut dyn ExactSizeIterator<
                    Item = Option<Box<dyn DeserializableValue<State = S>>>,
                >,
                _range: biome_rowan::TextRange,
                _name: &str,
            ) -> Option<Self::Output> {
                let mut result = Vec::new();
                for (index, value) in values.enumerate() {
                    let Some(value) = value else {
                        continue;
                    };
                    ctx.enter_index(index, value.range());
                    let deserialized = Deserializable::deserialize(ctx, &value, "");
                    ctx.exit_index();
                    if let Some(value) = deserialized {
                        result.push(value);
                    }
                }
                Some(serde_json::Value::Array(result))
            }

            fn visit_map(
                self,
                ctx: &mut dyn DeserializationContext<State = S>,
                members: &mut MapMembers<'_, S>,
                _range: biome_rowan::TextRange,
                _name: &str,
            ) -> Option<Self::Output> {
                let mut result = serde_json::Map::new();
                for entry in members.flatten() {
                    let (key, value) = entry;
                    let Some(key_text) = Text::deserialize(ctx, &key, "") else {
                        continue;
                    };
                    ctx.enter_property(key_text.text(), key.range(), value.range());
                    let deserialized = value.deserialize(ctx, Self, "");
                    ctx.exit_property();
                    if let Some(value) = deserialized {
                        result.insert(key_text.text().to_string(), value);
                    }
                }
                Some(serde_json::Value::Object(result))
            }
        }

        value.deserialize(ctx, Visitor, name)
    }
}

impl DeserializableValue for JsonMemberName {
    type State = ();

    fn range(&self) -> biome_rowan::TextRange {
        AstNode::range(self)
    }

    fn deserialize_erased(
        &self,
        ctx: &mut dyn DeserializationContext<State = ()>,
        visitor: &mut dyn ErasedDeserializationVisitor<()>,
        name: &str,
    ) {
        let Ok(text) = self.inner_string_text() else {
            return;
        };
        visitor.visit_str(ctx, unescape_json_string(text), AstNode::range(self), name)
    }

    fn visitable_type(
        &self,
        _ctx: &mut dyn DeserializationContext<State = ()>,
    ) -> Option<DeserializableType> {
        Some(DeserializableType::Str)
    }
}

/// Returns `text` with escape sequences processed.
///
/// If nothing is escaped, `text` is returned without any allocation. If at
/// least one character is escaped, then a string is allocated and holds the
/// unescaped string.
///
/// This function must be called on the `inner_string_text()` of a token,
/// meaning the outer quotes are already expected to be trimmed.
pub fn unescape_json_string(text: TokenText) -> Text {
    enum State {
        Normal,
        Escaped,
        EscapedUnicode(u8, u16),
    }

    match text.find('\\') {
        Some(index) => {
            let mut state = State::Escaped;
            let mut string = text[..index].to_string();
            string.reserve(usize::from(text.len()) - string.len());
            let mut pending_high_surrogate: Option<u16> = None;

            for c in text[(index + 1)..].chars() {
                match state {
                    State::Escaped => {
                        if c == 'u' {
                            state = State::EscapedUnicode(0, 0);
                            continue;
                        }
                        if pending_high_surrogate.take().is_some() {
                            string.push(char::REPLACEMENT_CHARACTER);
                        }
                        let escaped = match c {
                            'b' => '\u{0008}',
                            'f' => '\u{000c}',
                            'n' => '\n',
                            'r' => '\r',
                            't' => '\t',
                            c => c,
                        };
                        string.push(escaped);
                        state = State::Normal;
                    }
                    State::EscapedUnicode(digit, code_unit) => {
                        let value = if c.is_ascii_digit() {
                            c as u16 - '0' as u16
                        } else if ('a'..='f').contains(&c) {
                            c as u16 - 'a' as u16 + 10
                        } else if ('A'..='F').contains(&c) {
                            c as u16 - 'A' as u16 + 10
                        } else {
                            if pending_high_surrogate.take().is_some() {
                                string.push(char::REPLACEMENT_CHARACTER);
                            }
                            string.push(c);
                            state = State::Normal;
                            continue;
                        };

                        let code_unit = 16 * code_unit + value;
                        if digit == 3 {
                            if (0xD800..=0xDBFF).contains(&code_unit) {
                                if pending_high_surrogate.take().is_some() {
                                    string.push(char::REPLACEMENT_CHARACTER);
                                }
                                pending_high_surrogate = Some(code_unit);
                            } else if (0xDC00..=0xDFFF).contains(&code_unit) {
                                if let Some(high) = pending_high_surrogate.take() {
                                    let scalar = 0x10000
                                        + (((high - 0xD800) as u32) << 10)
                                        + ((code_unit - 0xDC00) as u32);
                                    if let Some(ch) = char::from_u32(scalar) {
                                        string.push(ch);
                                    } else {
                                        string.push(char::REPLACEMENT_CHARACTER);
                                    }
                                } else {
                                    string.push(char::REPLACEMENT_CHARACTER);
                                }
                            } else {
                                if pending_high_surrogate.take().is_some() {
                                    string.push(char::REPLACEMENT_CHARACTER);
                                }
                                if let Some(ch) = char::from_u32(code_unit as u32) {
                                    string.push(ch);
                                }
                            }
                            state = State::Normal;
                        } else {
                            state = State::EscapedUnicode(digit + 1, code_unit);
                        }
                    }
                    State::Normal if c == '\\' => state = State::Escaped,
                    State::Normal => {
                        if pending_high_surrogate.take().is_some() {
                            string.push(char::REPLACEMENT_CHARACTER);
                        }
                        string.push(c);
                    }
                }
            }

            if pending_high_surrogate.take().is_some() {
                string.push(char::REPLACEMENT_CHARACTER);
            }

            string.into()
        }
        None => text.into(),
    }
}

#[cfg(test)]
mod tests {
    use std::{
        collections::{BTreeMap, BTreeSet, HashMap, HashSet},
        num::{NonZeroU8, NonZeroU16, NonZeroU32, NonZeroU64, NonZeroUsize},
    };

    use super::*;
    use crate as biome_deserialize;
    use crate::{DeserializationDiagnostic, TextRange};
    use biome_deserialize_macros::Deserializable;
    use biome_json_parser::JsonParserOptions;

    #[derive(Debug, Default)]
    struct RecordingContext {
        diagnostics: Vec<DeserializationDiagnostic>,
        events: Vec<String>,
        state: (),
    }

    impl DeserializationContext for RecordingContext {
        type State = ();

        fn id(&self) -> Option<&str> {
            None
        }

        fn report(&mut self, diagnostic: DeserializationDiagnostic) {
            self.diagnostics.push(diagnostic);
        }

        fn state(&self) -> &Self::State {
            &self.state
        }

        fn state_mut(&mut self) -> &mut Self::State {
            &mut self.state
        }

        fn enter_property(&mut self, name: &str, _key_range: TextRange, _value_range: TextRange) {
            self.events.push(format!("enter property {name}"));
        }

        fn exit_property(&mut self) {
            self.events.push("exit property".to_string());
        }

        fn enter_index(&mut self, index: usize, _range: TextRange) {
            self.events.push(format!("enter index {index}"));
        }

        fn exit_index(&mut self) {
            self.events.push("exit index".to_string());
        }
    }

    #[derive(Debug, Default, Deserializable, Eq, PartialEq)]
    struct ContextConfiguration {
        values: Vec<u8>,
    }

    #[derive(Debug, Default, Deserializable, Eq, PartialEq)]
    struct ContextSetConfiguration {
        values: BTreeSet<u8>,
    }

    #[test]
    fn caller_provided_context_observes_balanced_traversal() {
        let parse = parse_json(
            r#"{ "values": [1, "invalid", 2] }"#,
            JsonParserOptions::default(),
        );
        let mut context = RecordingContext::default();

        let configuration = deserialize_from_json_ast_with_context::<ContextConfiguration>(
            &parse.tree(),
            &mut context,
        );

        assert_eq!(
            configuration,
            Some(ContextConfiguration { values: vec![1, 2] })
        );
        assert_eq!(
            context.events,
            [
                "enter property values",
                "enter index 0",
                "exit index",
                "enter index 1",
                "exit index",
                "enter index 2",
                "exit index",
                "exit property",
            ]
        );
        assert_eq!(context.diagnostics.len(), 1);
    }

    #[test]
    fn caller_provided_context_balances_failed_set_elements() {
        let parse = parse_json(
            r#"{ "values": [1, "invalid", 2] }"#,
            JsonParserOptions::default(),
        );
        let mut context = RecordingContext::default();

        let configuration = deserialize_from_json_ast_with_context::<ContextSetConfiguration>(
            &parse.tree(),
            &mut context,
        );

        assert_eq!(
            configuration,
            Some(ContextSetConfiguration {
                values: BTreeSet::from([1, 2]),
            })
        );
        assert_eq!(
            context.events,
            [
                "enter property values",
                "enter index 0",
                "exit index",
                "enter index 1",
                "exit index",
                "enter index 2",
                "exit index",
                "exit property",
            ]
        );
        assert_eq!(context.diagnostics.len(), 1);
    }

    #[test]
    fn test_unit() {
        let source = "0";
        let Deserialized {
            deserialized,
            diagnostics,
        } = deserialize_from_json_str::<()>(source, JsonParserOptions::default(), "");
        assert!(!diagnostics.is_empty());
        assert!(deserialized.is_none());
    }

    #[test]
    fn test_name() {
        #[derive(Debug, Eq, PartialEq)]
        struct Name {
            name: String,
        }
        impl Deserializable for Name {
            fn deserialize<V: DeserializableValue>(
                ctx: &mut dyn DeserializationContext<State = V::State>,
                _value: &V,
                name: &str,
            ) -> Option<Self> {
                Some(Self {
                    name: ctx.id().unwrap_or(name).to_string(),
                })
            }
        }
        let source = "0";
        let Deserialized { deserialized, .. } =
            deserialize_from_json_str::<Name>(source, JsonParserOptions::default(), "root");
        assert_eq!(
            deserialized,
            Some(Name {
                name: "root".to_string()
            })
        )
    }

    #[test]
    fn test_bool() {
        let source = "true";
        let Deserialized {
            deserialized,
            diagnostics,
        } = deserialize_from_json_str::<bool>(source, JsonParserOptions::default(), "");
        assert!(diagnostics.is_empty());
        assert!(deserialized.unwrap());

        let source = "0";
        let Deserialized {
            deserialized,
            diagnostics,
        } = deserialize_from_json_str::<bool>(source, JsonParserOptions::default(), "");
        assert!(!diagnostics.is_empty());
        assert!(deserialized.is_none());
    }

    #[test]
    fn test_f32() {
        let source = "0.5";
        let Deserialized {
            deserialized,
            diagnostics,
        } = deserialize_from_json_str::<f32>(source, JsonParserOptions::default(), "");
        assert!(diagnostics.is_empty());
        assert_eq!(deserialized, Some(0.5));
    }

    #[test]
    fn test_f64() {
        let source = "0.5";
        let Deserialized {
            deserialized,
            diagnostics,
        } = deserialize_from_json_str::<f64>(source, JsonParserOptions::default(), "");
        assert!(diagnostics.is_empty());
        assert_eq!(deserialized, Some(0.5));
    }

    #[test]
    fn test_i8() {
        let source = "-1";
        let Deserialized {
            deserialized,
            diagnostics,
        } = deserialize_from_json_str::<i8>(source, JsonParserOptions::default(), "");
        assert!(diagnostics.is_empty());
        assert_eq!(deserialized, Some(-1));

        let source = u8::MAX.to_string();
        let Deserialized {
            deserialized,
            diagnostics,
        } = deserialize_from_json_str::<i8>(&source, JsonParserOptions::default(), "");
        assert!(!diagnostics.is_empty());
        assert!(deserialized.is_none());
    }

    #[test]
    fn test_i16() {
        let source = "-1";
        let Deserialized {
            deserialized,
            diagnostics,
        } = deserialize_from_json_str::<i16>(source, JsonParserOptions::default(), "");
        assert!(diagnostics.is_empty());
        assert_eq!(deserialized, Some(-1));

        let source = u16::MAX.to_string();
        let Deserialized {
            deserialized,
            diagnostics,
        } = deserialize_from_json_str::<i16>(&source, JsonParserOptions::default(), "");
        assert!(!diagnostics.is_empty());
        assert!(deserialized.is_none());
    }

    #[test]
    fn test_i32() {
        let source = "-1";
        let Deserialized {
            deserialized,
            diagnostics,
        } = deserialize_from_json_str::<i32>(source, JsonParserOptions::default(), "");
        assert!(diagnostics.is_empty());
        assert_eq!(deserialized, Some(-1));

        let source = u32::MAX.to_string();
        let Deserialized {
            deserialized,
            diagnostics,
        } = deserialize_from_json_str::<i32>(&source, JsonParserOptions::default(), "");
        assert!(!diagnostics.is_empty());
        assert!(deserialized.is_none());
    }

    #[test]
    fn test_i64() {
        let source = "-1";
        let Deserialized {
            deserialized,
            diagnostics,
        } = deserialize_from_json_str::<i64>(source, JsonParserOptions::default(), "");
        assert!(diagnostics.is_empty());
        assert_eq!(deserialized, Some(-1));

        let source = u64::MAX.to_string();
        let Deserialized {
            deserialized,
            diagnostics,
        } = deserialize_from_json_str::<i64>(&source, JsonParserOptions::default(), "");
        assert!(!diagnostics.is_empty());
        assert!(deserialized.is_none());
    }

    #[test]
    fn test_isize() {
        let source = "-1";
        let Deserialized {
            deserialized,
            diagnostics,
        } = deserialize_from_json_str::<isize>(source, JsonParserOptions::default(), "");
        assert!(diagnostics.is_empty());
        assert_eq!(deserialized, Some(-1));

        let source = usize::MAX.to_string();
        let Deserialized {
            deserialized,
            diagnostics,
        } = deserialize_from_json_str::<isize>(&source, JsonParserOptions::default(), "");
        assert!(!diagnostics.is_empty());
        assert!(deserialized.is_none());
    }

    #[test]
    fn test_u8() {
        let source = "0";
        let Deserialized {
            deserialized,
            diagnostics,
        } = deserialize_from_json_str::<u8>(source, JsonParserOptions::default(), "");
        assert!(diagnostics.is_empty());
        assert_eq!(deserialized, Some(0));

        let source = "256";
        let Deserialized {
            deserialized,
            diagnostics,
        } = deserialize_from_json_str::<u8>(source, JsonParserOptions::default(), "");
        assert!(!diagnostics.is_empty());
        assert!(deserialized.is_none());
    }

    #[test]
    fn test_u16() {
        let source = "0";
        let Deserialized {
            deserialized,
            diagnostics,
        } = deserialize_from_json_str::<u16>(source, JsonParserOptions::default(), "");
        assert!(diagnostics.is_empty());
        assert_eq!(deserialized, Some(0));

        let source = "-1";
        let Deserialized {
            deserialized,
            diagnostics,
        } = deserialize_from_json_str::<u16>(source, JsonParserOptions::default(), "");
        assert!(!diagnostics.is_empty());
        assert!(deserialized.is_none());
    }

    #[test]
    fn test_u32() {
        let source = "0";
        let Deserialized {
            deserialized,
            diagnostics,
        } = deserialize_from_json_str::<u32>(source, JsonParserOptions::default(), "");
        assert!(diagnostics.is_empty());
        assert_eq!(deserialized, Some(0));

        let source = "-1";
        let Deserialized {
            deserialized,
            diagnostics,
        } = deserialize_from_json_str::<u32>(source, JsonParserOptions::default(), "");
        assert!(!diagnostics.is_empty());
        assert!(deserialized.is_none());
    }

    #[test]
    fn test_u64() {
        let source = "0";
        let Deserialized {
            deserialized,
            diagnostics,
        } = deserialize_from_json_str::<u64>(source, JsonParserOptions::default(), "");
        assert!(diagnostics.is_empty());
        assert_eq!(deserialized, Some(0));

        let source = "-1";
        let Deserialized {
            deserialized,
            diagnostics,
        } = deserialize_from_json_str::<u64>(source, JsonParserOptions::default(), "");
        assert!(!diagnostics.is_empty());
        assert!(deserialized.is_none());
    }

    #[test]
    fn test_usize() {
        let source = "0";
        let Deserialized {
            deserialized,
            diagnostics,
        } = deserialize_from_json_str::<usize>(source, JsonParserOptions::default(), "");
        assert!(diagnostics.is_empty());
        assert_eq!(deserialized, Some(0));

        let source = "-1";
        let Deserialized {
            deserialized,
            diagnostics,
        } = deserialize_from_json_str::<usize>(source, JsonParserOptions::default(), "");
        assert!(!diagnostics.is_empty());
        assert!(deserialized.is_none());
    }

    #[test]
    fn test_non_zero_u8() {
        let source = "1";
        let Deserialized {
            deserialized,
            diagnostics,
        } = deserialize_from_json_str::<NonZeroU8>(source, JsonParserOptions::default(), "");
        assert!(diagnostics.is_empty());
        assert_eq!(deserialized, NonZeroU8::new(1));

        let source = "0";
        let Deserialized {
            deserialized,
            diagnostics,
        } = deserialize_from_json_str::<NonZeroU8>(source, JsonParserOptions::default(), "");
        assert!(!diagnostics.is_empty());
        assert!(deserialized.is_none());
    }

    #[test]
    fn test_non_zero_u16() {
        let source = "1";
        let Deserialized {
            deserialized,
            diagnostics,
        } = deserialize_from_json_str::<NonZeroU16>(source, JsonParserOptions::default(), "");
        assert!(diagnostics.is_empty());
        assert_eq!(deserialized, NonZeroU16::new(1));

        let source = "0";
        let Deserialized {
            deserialized,
            diagnostics,
        } = deserialize_from_json_str::<NonZeroU16>(source, JsonParserOptions::default(), "");
        assert!(!diagnostics.is_empty());
        assert!(deserialized.is_none());
    }

    #[test]
    fn test_non_zero_u32() {
        let source = "1";
        let Deserialized {
            deserialized,
            diagnostics,
        } = deserialize_from_json_str::<NonZeroU32>(source, JsonParserOptions::default(), "");
        assert!(diagnostics.is_empty());
        assert_eq!(deserialized, NonZeroU32::new(1));

        let source = "0";
        let Deserialized {
            deserialized,
            diagnostics,
        } = deserialize_from_json_str::<NonZeroU32>(source, JsonParserOptions::default(), "");
        assert!(!diagnostics.is_empty());
        assert!(deserialized.is_none());
    }

    #[test]
    fn test_non_zero_u64() {
        let source = "1";
        let Deserialized {
            deserialized,
            diagnostics,
        } = deserialize_from_json_str::<NonZeroU64>(source, JsonParserOptions::default(), "");
        assert!(diagnostics.is_empty());
        assert_eq!(deserialized, NonZeroU64::new(1));

        let source = "0";
        let Deserialized {
            deserialized,
            diagnostics,
        } = deserialize_from_json_str::<NonZeroU64>(source, JsonParserOptions::default(), "");
        assert!(!diagnostics.is_empty());
        assert!(deserialized.is_none());
    }

    #[test]
    fn test_non_zero_usize() {
        let source = "1";
        let Deserialized {
            deserialized,
            diagnostics,
        } = deserialize_from_json_str::<NonZeroUsize>(source, JsonParserOptions::default(), "");
        assert!(diagnostics.is_empty());
        assert_eq!(deserialized, NonZeroUsize::new(1));

        let source = "0";
        let Deserialized {
            deserialized,
            diagnostics,
        } = deserialize_from_json_str::<NonZeroUsize>(source, JsonParserOptions::default(), "");
        assert!(!diagnostics.is_empty());
        assert!(deserialized.is_none());
    }

    #[test]
    fn test_number() {
        let source = u128::MAX.to_string();
        let Deserialized {
            deserialized,
            diagnostics,
        } = deserialize_from_json_str::<TextNumber>(&source, JsonParserOptions::default(), "");
        assert!(diagnostics.is_empty());
        assert_eq!(deserialized.unwrap().text(), u128::MAX.to_string());

        let source = "true";
        let Deserialized {
            deserialized,
            diagnostics,
        } = deserialize_from_json_str::<TextNumber>(source, JsonParserOptions::default(), "");
        assert!(!diagnostics.is_empty());
        assert!(deserialized.is_none());
    }

    #[test]
    fn test_string() {
        let source = r#""string""#;
        let Deserialized {
            deserialized,
            diagnostics,
        } = deserialize_from_json_str::<String>(source, JsonParserOptions::default(), "");
        assert!(diagnostics.is_empty());
        assert_eq!(deserialized.unwrap(), "string");

        let source = "0";
        let Deserialized {
            deserialized,
            diagnostics,
        } = deserialize_from_json_str::<String>(source, JsonParserOptions::default(), "");
        assert!(!diagnostics.is_empty());
        assert!(deserialized.is_none());
    }

    #[test]
    fn test_vec() {
        let source = r#"[0, 1]"#;
        let Deserialized {
            deserialized,
            diagnostics,
        } = deserialize_from_json_str::<Vec<u8>>(source, JsonParserOptions::default(), "");
        assert!(diagnostics.is_empty());
        assert_eq!(deserialized.unwrap(), vec![0, 1]);

        let source = "0";
        let Deserialized {
            deserialized,
            diagnostics,
        } = deserialize_from_json_str::<Vec<u8>>(source, JsonParserOptions::default(), "");
        assert!(!diagnostics.is_empty());
        assert!(deserialized.is_none());
    }

    #[test]
    fn test_hash_set() {
        let source = r#"[0, 1]"#;
        let Deserialized {
            deserialized,
            diagnostics,
        } = deserialize_from_json_str::<HashSet<u8>>(source, JsonParserOptions::default(), "");
        assert!(diagnostics.is_empty());
        assert_eq!(deserialized.unwrap(), HashSet::from([0, 1]));

        let source = "0";
        let Deserialized {
            deserialized,
            diagnostics,
        } = deserialize_from_json_str::<HashSet<u8>>(source, JsonParserOptions::default(), "");
        assert!(!diagnostics.is_empty());
        assert!(deserialized.is_none());
    }

    #[test]
    #[cfg(feature = "indexmap")]
    fn test_index_set() {
        let source = r#"[0, 1]"#;
        let Deserialized {
            deserialized,
            diagnostics,
        } = deserialize_from_json_str::<indexmap::IndexSet<u8>>(
            source,
            JsonParserOptions::default(),
            "",
        );
        assert!(diagnostics.is_empty());
        assert_eq!(deserialized.unwrap(), indexmap::IndexSet::from([0, 1]));

        let source = "0";
        let Deserialized {
            deserialized,
            diagnostics,
        } = deserialize_from_json_str::<indexmap::IndexSet<u8>>(
            source,
            JsonParserOptions::default(),
            "",
        );
        assert!(!diagnostics.is_empty());
        assert!(deserialized.is_none());
    }

    #[test]
    fn test_hash_map() {
        let source = r#"{ "a": 0, "b": 1 }"#;
        let Deserialized {
            deserialized,
            diagnostics,
        } = deserialize_from_json_str::<HashMap<String, u8>>(
            source,
            JsonParserOptions::default(),
            "",
        );
        assert!(diagnostics.is_empty());
        assert_eq!(
            deserialized.unwrap(),
            HashMap::from([("a".to_string(), 0), ("b".to_string(), 1)])
        );

        let source = "0";
        let Deserialized {
            deserialized,
            diagnostics,
        } = deserialize_from_json_str::<HashMap<String, u8>>(
            source,
            JsonParserOptions::default(),
            "",
        );
        assert!(!diagnostics.is_empty());
        assert!(deserialized.is_none());
    }

    #[test]
    fn test_b_tree_map_map() {
        let source = r#"{ "a": 0, "b": 1 }"#;
        let Deserialized {
            deserialized,
            diagnostics,
        } = deserialize_from_json_str::<BTreeMap<String, u8>>(
            source,
            JsonParserOptions::default(),
            "",
        );
        assert!(diagnostics.is_empty());
        assert_eq!(
            deserialized.unwrap(),
            BTreeMap::from([("a".to_string(), 0), ("b".to_string(), 1)])
        );

        let source = "0";
        let Deserialized {
            deserialized,
            diagnostics,
        } = deserialize_from_json_str::<BTreeMap<String, u8>>(
            source,
            JsonParserOptions::default(),
            "",
        );
        assert!(!diagnostics.is_empty());
        assert!(deserialized.is_none());
    }

    #[test]
    #[cfg(feature = "indexmap")]
    fn test_index_map() {
        let source = r#"{ "a": 0, "b": 1 }"#;
        let Deserialized {
            deserialized,
            diagnostics,
        } = deserialize_from_json_str::<indexmap::IndexMap<String, u8>>(
            source,
            JsonParserOptions::default(),
            "",
        );
        assert!(diagnostics.is_empty());
        assert_eq!(
            deserialized.unwrap(),
            indexmap::IndexMap::from([("a".to_string(), 0), ("b".to_string(), 1)])
        );

        let source = "0";
        let Deserialized {
            deserialized,
            diagnostics,
        } = deserialize_from_json_str::<indexmap::IndexMap<String, u8>>(
            source,
            JsonParserOptions::default(),
            "",
        );
        assert!(!diagnostics.is_empty());
        assert!(deserialized.is_none());
    }

    #[test]
    fn test_unescape_json_string_surrogates() {
        use biome_rowan::RawSyntaxKind;

        let unescape = |text: &str| {
            let token = TokenText::new_raw(RawSyntaxKind(0), text);
            unescape_json_string(token).to_string()
        };

        assert_eq!(unescape("hello"), "hello");
        assert_eq!(
            unescape(r#"\"\\\/\b\f\n\r\t"#),
            "\"\\/\u{0008}\u{000c}\n\r\t"
        );
        assert_eq!(unescape(r#"\u0061"#), "a");
        assert_eq!(unescape(r#"\ud83d\ude00"#), "😀");
        assert_eq!(unescape(r#"\ud834\udd1e"#), "\u{1d11e}");
        assert_eq!(unescape(r#"\ud83d"#), "\u{fffd}");
        assert_eq!(unescape(r#"\ude00"#), "\u{fffd}");
    }
}
