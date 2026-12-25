//! Implementations of [Deserializable] for common data structures.
//!
//! Tests of these implementations are available in [biome_deserialize::json::tests] module.
use crate::{
    Deserializable, DeserializableValue, DeserializationContext, DeserializationDiagnostic,
    DeserializationVisitor, MapMembers, diagnostics::DeserializableTypes,
};
use biome_rowan::{Text, TextRange, TokenText};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    hash::{BuildHasher, Hash},
    marker::PhantomData,
    num::{NonZeroU8, NonZeroU16, NonZeroU32, NonZeroU64, NonZeroUsize},
    ops::Deref,
    path::PathBuf,
};

impl Deserializable for Text {
    fn deserialize<V: DeserializableValue>(
        ctx: &mut dyn DeserializationContext<State = V::State>,
        value: &V,
        name: &str,
    ) -> Option<Self> {
        struct Visitor;
        impl<S> DeserializationVisitor<S> for Visitor {
            type Output = Text;
            const EXPECTED_TYPE: DeserializableTypes = DeserializableTypes::STR;
            fn visit_str(
                self,
                _ctx: &mut dyn DeserializationContext<State = S>,
                value: Text,
                _range: TextRange,
                _name: &str,
            ) -> Option<Self::Output> {
                Some(value)
            }
        }
        value.deserialize(ctx, Visitor, name)
    }
}

/// A string representation of an integer or a float.
/// The format should be parsable by Rust numeric types.
#[derive(Debug, Eq, PartialEq, Hash, Clone)]
pub struct TextNumber(pub(crate) TokenText);
impl TextNumber {
    pub fn text(&self) -> &str {
        self.0.text()
    }
}
impl Deref for TextNumber {
    type Target = str;
    fn deref(&self) -> &Self::Target {
        self.text()
    }
}
impl std::fmt::Display for TextNumber {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.text())
    }
}
#[cfg(feature = "serialize")]
impl biome_serialize::Serializable for TextNumber {
    fn serialize<S: biome_serialize::Serializer>(
        &self,
        serializer: S,
    ) -> Result<S::Output, S::Error> {
        serializer.emit(biome_serialize::Event::Number(
            biome_serialize::Number::Text(self.text()),
        ))
    }
}

impl Deserializable for TextNumber {
    fn deserialize<V: DeserializableValue>(
        ctx: &mut dyn DeserializationContext<State = V::State>,
        value: &V,
        name: &str,
    ) -> Option<Self> {
        struct Visitor;
        impl<S> DeserializationVisitor<S> for Visitor {
            type Output = TextNumber;
            const EXPECTED_TYPE: DeserializableTypes = DeserializableTypes::NUMBER;
            fn visit_number(
                self,
                _ctx: &mut dyn DeserializationContext<State = S>,
                value: TextNumber,
                _range: TextRange,
                _name: &str,
            ) -> Option<Self::Output> {
                Some(value)
            }
        }
        value.deserialize(ctx, Visitor, name)
    }
}

impl Deserializable for () {
    fn deserialize<V: DeserializableValue>(
        ctx: &mut dyn DeserializationContext<State = V::State>,
        value: &V,
        name: &str,
    ) -> Option<Self> {
        struct Visitor;
        impl<S> DeserializationVisitor<S> for Visitor {
            type Output = ();
            const EXPECTED_TYPE: DeserializableTypes = DeserializableTypes::empty();
        }
        value.deserialize(ctx, Visitor, name)
    }
}

impl Deserializable for bool {
    fn deserialize<V: DeserializableValue>(
        ctx: &mut dyn DeserializationContext<State = V::State>,
        value: &V,
        name: &str,
    ) -> Option<Self> {
        struct Visitor;
        impl<S> DeserializationVisitor<S> for Visitor {
            type Output = bool;
            const EXPECTED_TYPE: DeserializableTypes = DeserializableTypes::BOOL;
            fn visit_bool(
                self,
                _ctx: &mut dyn DeserializationContext<State = S>,
                value: bool,
                _range: TextRange,
                _name: &str,
            ) -> Option<Self::Output> {
                Some(value)
            }
        }
        value.deserialize(ctx, Visitor, name)
    }
}

impl Deserializable for f32 {
    fn deserialize<V: DeserializableValue>(
        ctx: &mut dyn DeserializationContext<State = V::State>,
        value: &V,
        name: &str,
    ) -> Option<Self> {
        let value_text = TextNumber::deserialize(ctx, value, name)?;
        if let Ok(value) = value_text.parse::<Self>() {
            return Some(value);
        }
        let diagnostic =
            DeserializationDiagnostic::new("The number should be a float representable on 32 bits")
                .with_range(value.range());
        ctx.report(diagnostic);
        None
    }
}

impl Deserializable for f64 {
    fn deserialize<V: DeserializableValue>(
        ctx: &mut dyn DeserializationContext<State = V::State>,
        value: &V,
        name: &str,
    ) -> Option<Self> {
        let value_text = TextNumber::deserialize(ctx, value, name)?;
        if let Ok(value) = value_text.parse::<Self>() {
            return Some(value);
        }
        let diagnostic =
            DeserializationDiagnostic::new("The number should be a float representable on 64 bits")
                .with_range(value.range());
        ctx.report(diagnostic);
        None
    }
}

impl Deserializable for i8 {
    fn deserialize<V: DeserializableValue>(
        ctx: &mut dyn DeserializationContext<State = V::State>,
        value: &V,
        name: &str,
    ) -> Option<Self> {
        let value_text = TextNumber::deserialize(ctx, value, name)?;
        if let Ok(value) = value_text.parse::<Self>() {
            return Some(value);
        }
        ctx.report(DeserializationDiagnostic::new_out_of_bound_integer(
            Self::MIN,
            Self::MAX,
            value.range(),
        ));
        None
    }
}

impl Deserializable for i16 {
    fn deserialize<V: DeserializableValue>(
        ctx: &mut dyn DeserializationContext<State = V::State>,
        value: &V,
        name: &str,
    ) -> Option<Self> {
        let value_text = TextNumber::deserialize(ctx, value, name)?;
        if let Ok(value) = value_text.parse::<Self>() {
            return Some(value);
        }
        ctx.report(DeserializationDiagnostic::new_out_of_bound_integer(
            Self::MIN,
            Self::MAX,
            value.range(),
        ));
        None
    }
}

impl Deserializable for i32 {
    fn deserialize<V: DeserializableValue>(
        ctx: &mut dyn DeserializationContext<State = V::State>,
        value: &V,
        name: &str,
    ) -> Option<Self> {
        let value_text = TextNumber::deserialize(ctx, value, name)?;
        if let Ok(value) = value_text.parse::<Self>() {
            return Some(value);
        }
        ctx.report(DeserializationDiagnostic::new_out_of_bound_integer(
            Self::MIN,
            Self::MAX,
            value.range(),
        ));
        None
    }
}

impl Deserializable for isize {
    fn deserialize<V: DeserializableValue>(
        ctx: &mut dyn DeserializationContext<State = V::State>,
        value: &V,
        name: &str,
    ) -> Option<Self> {
        let value_text = TextNumber::deserialize(ctx, value, name)?;
        if let Ok(value) = value_text.parse::<Self>() {
            return Some(value);
        }
        ctx.report(DeserializationDiagnostic::new_out_of_bound_integer(
            Self::MIN,
            Self::MAX,
            value.range(),
        ));
        None
    }
}

impl Deserializable for i64 {
    fn deserialize<V: DeserializableValue>(
        ctx: &mut dyn DeserializationContext<State = V::State>,
        value: &V,
        name: &str,
    ) -> Option<Self> {
        let value_text = TextNumber::deserialize(ctx, value, name)?;
        if let Ok(value) = value_text.parse::<Self>() {
            return Some(value);
        }
        ctx.report(DeserializationDiagnostic::new_out_of_bound_integer(
            Self::MIN,
            Self::MAX,
            value.range(),
        ));
        None
    }
}

impl Deserializable for u8 {
    fn deserialize<V: DeserializableValue>(
        ctx: &mut dyn DeserializationContext<State = V::State>,
        value: &V,
        name: &str,
    ) -> Option<Self> {
        let value_text = TextNumber::deserialize(ctx, value, name)?;
        if let Ok(value) = value_text.parse::<Self>() {
            return Some(value);
        }
        ctx.report(DeserializationDiagnostic::new_out_of_bound_integer(
            Self::MIN,
            Self::MAX,
            value.range(),
        ));
        None
    }
}

impl Deserializable for u16 {
    fn deserialize<V: DeserializableValue>(
        ctx: &mut dyn DeserializationContext<State = V::State>,
        value: &V,
        name: &str,
    ) -> Option<Self> {
        let value_text = TextNumber::deserialize(ctx, value, name)?;
        if let Ok(value) = value_text.parse::<Self>() {
            return Some(value);
        }
        ctx.report(DeserializationDiagnostic::new_out_of_bound_integer(
            Self::MIN,
            Self::MAX,
            value.range(),
        ));
        None
    }
}

impl Deserializable for u32 {
    fn deserialize<V: DeserializableValue>(
        ctx: &mut dyn DeserializationContext<State = V::State>,
        value: &V,
        name: &str,
    ) -> Option<Self> {
        let value_text = TextNumber::deserialize(ctx, value, name)?;
        if let Ok(value) = value_text.parse::<Self>() {
            return Some(value);
        }
        ctx.report(DeserializationDiagnostic::new_out_of_bound_integer(
            Self::MIN,
            Self::MAX,
            value.range(),
        ));
        None
    }
}

impl Deserializable for usize {
    fn deserialize<V: DeserializableValue>(
        ctx: &mut dyn DeserializationContext<State = V::State>,
        value: &V,
        name: &str,
    ) -> Option<Self> {
        let value_text = TextNumber::deserialize(ctx, value, name)?;
        if let Ok(value) = value_text.parse::<Self>() {
            return Some(value);
        }
        ctx.report(DeserializationDiagnostic::new_out_of_bound_integer(
            Self::MIN,
            Self::MAX,
            value.range(),
        ));
        None
    }
}

impl Deserializable for u64 {
    fn deserialize<V: DeserializableValue>(
        ctx: &mut dyn DeserializationContext<State = V::State>,
        value: &V,
        name: &str,
    ) -> Option<Self> {
        let value_text = TextNumber::deserialize(ctx, value, name)?;
        if let Ok(value) = value_text.parse::<Self>() {
            return Some(value);
        }
        ctx.report(DeserializationDiagnostic::new_out_of_bound_integer(
            Self::MIN,
            Self::MAX,
            value.range(),
        ));
        None
    }
}

impl Deserializable for NonZeroU8 {
    fn deserialize<V: DeserializableValue>(
        ctx: &mut dyn DeserializationContext<State = V::State>,
        value: &V,
        name: &str,
    ) -> Option<Self> {
        let value_text = TextNumber::deserialize(ctx, value, name)?;
        if let Ok(value) = value_text.parse::<Self>() {
            return Some(value);
        }
        ctx.report(DeserializationDiagnostic::new_out_of_bound_integer(
            Self::MIN.get(),
            Self::MAX.get(),
            value.range(),
        ));
        None
    }
}

impl Deserializable for NonZeroU16 {
    fn deserialize<V: DeserializableValue>(
        ctx: &mut dyn DeserializationContext<State = V::State>,
        value: &V,
        name: &str,
    ) -> Option<Self> {
        let value_text = TextNumber::deserialize(ctx, value, name)?;
        if let Ok(value) = value_text.parse::<Self>() {
            return Some(value);
        }
        ctx.report(DeserializationDiagnostic::new_out_of_bound_integer(
            Self::MIN.get(),
            Self::MAX.get(),
            value.range(),
        ));
        None
    }
}

impl Deserializable for NonZeroU32 {
    fn deserialize<V: DeserializableValue>(
        ctx: &mut dyn DeserializationContext<State = V::State>,
        value: &V,
        name: &str,
    ) -> Option<Self> {
        let value_text = TextNumber::deserialize(ctx, value, name)?;
        if let Ok(value) = value_text.parse::<Self>() {
            return Some(value);
        }
        ctx.report(DeserializationDiagnostic::new_out_of_bound_integer(
            Self::MIN.get(),
            Self::MAX.get(),
            value.range(),
        ));
        None
    }
}

impl Deserializable for NonZeroUsize {
    fn deserialize<V: DeserializableValue>(
        ctx: &mut dyn DeserializationContext<State = V::State>,
        value: &V,
        name: &str,
    ) -> Option<Self> {
        let value_text = TextNumber::deserialize(ctx, value, name)?;
        if let Ok(value) = value_text.parse::<Self>() {
            return Some(value);
        }
        ctx.report(DeserializationDiagnostic::new_out_of_bound_integer(
            Self::MIN.get(),
            Self::MAX.get(),
            value.range(),
        ));
        None
    }
}

impl Deserializable for NonZeroU64 {
    fn deserialize<V: DeserializableValue>(
        ctx: &mut dyn DeserializationContext<State = V::State>,
        value: &V,
        name: &str,
    ) -> Option<Self> {
        let value_text = TextNumber::deserialize(ctx, value, name)?;
        if let Ok(value) = value_text.parse::<Self>() {
            return Some(value);
        }
        ctx.report(DeserializationDiagnostic::new_out_of_bound_integer(
            Self::MIN.get(),
            Self::MAX.get(),
            value.range(),
        ));
        None
    }
}

impl Deserializable for String {
    fn deserialize<V: DeserializableValue>(
        ctx: &mut dyn DeserializationContext<State = V::State>,
        value: &V,
        name: &str,
    ) -> Option<Self> {
        Text::deserialize(ctx, value, name).map(|value| value.into())
    }
}

impl Deserializable for Box<str> {
    fn deserialize<V: DeserializableValue>(
        ctx: &mut dyn DeserializationContext<State = V::State>,
        value: &V,
        name: &str,
    ) -> Option<Self> {
        String::deserialize(ctx, value, name).map(|s| s.into_boxed_str())
    }
}

impl Deserializable for PathBuf {
    fn deserialize<V: DeserializableValue>(
        ctx: &mut dyn DeserializationContext<State = V::State>,
        value: &V,
        name: &str,
    ) -> Option<Self> {
        String::deserialize(ctx, value, name).map(Self::from)
    }
}

impl<T: Deserializable> Deserializable for Box<T> {
    fn deserialize<V: DeserializableValue>(
        ctx: &mut dyn DeserializationContext<State = V::State>,
        value: &V,
        name: &str,
    ) -> Option<Self> {
        T::deserialize(ctx, value, name).map(Self::new)
    }
}

impl<T: Deserializable> Deserializable for Option<T> {
    fn deserialize<V: DeserializableValue>(
        ctx: &mut dyn DeserializationContext<State = V::State>,
        value: &V,
        name: &str,
    ) -> Option<Self> {
        if value.visitable_type(ctx) == Some(crate::DeserializableType::Null) {
            None
        } else {
            T::deserialize(ctx, value, name).map(Option::Some)
        }
    }
}

impl<T: Deserializable> Deserializable for Vec<T> {
    fn deserialize<V: DeserializableValue>(
        ctx: &mut dyn DeserializationContext<State = V::State>,
        value: &V,
        name: &str,
    ) -> Option<Self> {
        struct Visitor<T>(PhantomData<T>);
        impl<S, T: Deserializable> DeserializationVisitor<S> for Visitor<T> {
            type Output = Vec<T>;
            const EXPECTED_TYPE: DeserializableTypes = DeserializableTypes::ARRAY;
            fn visit_array(
                self,
                ctx: &mut dyn DeserializationContext<State = S>,
                values: &mut dyn ExactSizeIterator<
                    Item = Option<Box<dyn DeserializableValue<State = S>>>,
                >,
                _range: TextRange,
                _name: &str,
            ) -> Option<Self::Output> {
                let mut result = Self::Output::with_capacity(values.len());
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
                Some(result)
            }
        }
        value.deserialize(ctx, Visitor(PhantomData), name)
    }
}

impl<T: Deserializable> Deserializable for Box<[T]> {
    fn deserialize<V: DeserializableValue>(
        ctx: &mut dyn DeserializationContext<State = V::State>,
        value: &V,
        name: &str,
    ) -> Option<Self> {
        Deserializable::deserialize(ctx, value, name).map(Vec::into_boxed_slice)
    }
}

#[cfg(feature = "smallvec")]
impl<T: Deserializable, const L: usize> Deserializable for smallvec::SmallVec<[T; L]> {
    fn deserialize<V: DeserializableValue>(
        ctx: &mut dyn DeserializationContext<State = V::State>,
        value: &V,
        name: &str,
    ) -> Option<Self> {
        struct Visitor<T, const L: usize>(PhantomData<T>);
        impl<S, T: Deserializable, const L: usize> DeserializationVisitor<S> for Visitor<T, L> {
            type Output = smallvec::SmallVec<[T; L]>;
            const EXPECTED_TYPE: DeserializableTypes = DeserializableTypes::ARRAY;
            fn visit_array(
                self,
                ctx: &mut dyn DeserializationContext<State = S>,
                values: &mut dyn ExactSizeIterator<
                    Item = Option<Box<dyn DeserializableValue<State = S>>>,
                >,
                _range: TextRange,
                _name: &str,
            ) -> Option<Self::Output> {
                let mut result = Self::Output::with_capacity(values.len());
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
                Some(result)
            }
        }
        value.deserialize(ctx, Visitor(PhantomData), name)
    }
}

impl<T: Deserializable + Eq + Hash, H: BuildHasher + Default> Deserializable for HashSet<T, H> {
    fn deserialize<V: DeserializableValue>(
        ctx: &mut dyn DeserializationContext<State = V::State>,
        value: &V,
        name: &str,
    ) -> Option<Self> {
        struct Visitor<T, H>(PhantomData<(T, H)>);
        impl<S, T: Deserializable + Eq + Hash, H: BuildHasher + Default> DeserializationVisitor<S>
            for Visitor<T, H>
        {
            type Output = HashSet<T, H>;
            const EXPECTED_TYPE: DeserializableTypes = DeserializableTypes::ARRAY;
            fn visit_array(
                self,
                ctx: &mut dyn DeserializationContext<State = S>,
                values: &mut dyn ExactSizeIterator<
                    Item = Option<Box<dyn DeserializableValue<State = S>>>,
                >,
                _range: TextRange,
                _name: &str,
            ) -> Option<Self::Output> {
                let mut result = Self::Output::with_capacity_and_hasher(values.len(), H::default());
                for (index, value) in values.enumerate() {
                    let Some(value) = value else {
                        continue;
                    };
                    ctx.enter_index(index, value.range());
                    let deserialized = Deserializable::deserialize(ctx, &value, "");
                    ctx.exit_index();
                    if let Some(value) = deserialized {
                        result.insert(value);
                    }
                }
                Some(result)
            }
        }
        value.deserialize(ctx, Visitor(PhantomData), name)
    }
}

impl<T: Ord + Deserializable> Deserializable for BTreeSet<T> {
    fn deserialize<V: DeserializableValue>(
        ctx: &mut dyn DeserializationContext<State = V::State>,
        value: &V,
        name: &str,
    ) -> Option<Self> {
        struct Visitor<T>(PhantomData<T>);
        impl<S, T: Ord + Deserializable> DeserializationVisitor<S> for Visitor<T> {
            type Output = BTreeSet<T>;
            const EXPECTED_TYPE: DeserializableTypes = DeserializableTypes::ARRAY;
            fn visit_array(
                self,
                ctx: &mut dyn DeserializationContext<State = S>,
                values: &mut dyn ExactSizeIterator<
                    Item = Option<Box<dyn DeserializableValue<State = S>>>,
                >,
                _range: TextRange,
                _name: &str,
            ) -> Option<Self::Output> {
                let mut result = Self::Output::new();
                for (index, value) in values.enumerate() {
                    let Some(value) = value else {
                        continue;
                    };
                    ctx.enter_index(index, value.range());
                    let deserialized = Deserializable::deserialize(ctx, &value, "");
                    ctx.exit_index();
                    if let Some(value) = deserialized {
                        result.insert(value);
                    }
                }
                Some(result)
            }
        }
        value.deserialize(ctx, Visitor(PhantomData), name)
    }
}

#[cfg(feature = "indexmap")]
impl<T: Hash + Eq + Deserializable> Deserializable for indexmap::IndexSet<T> {
    fn deserialize<V: DeserializableValue>(
        ctx: &mut dyn DeserializationContext<State = V::State>,
        value: &V,
        name: &str,
    ) -> Option<Self> {
        struct Visitor<T>(PhantomData<T>);
        impl<S, T: Hash + Eq + Deserializable> DeserializationVisitor<S> for Visitor<T> {
            type Output = indexmap::IndexSet<T>;
            const EXPECTED_TYPE: DeserializableTypes = DeserializableTypes::ARRAY;
            fn visit_array(
                self,
                ctx: &mut dyn DeserializationContext<State = S>,
                values: &mut dyn ExactSizeIterator<
                    Item = Option<Box<dyn DeserializableValue<State = S>>>,
                >,
                _range: TextRange,
                _name: &str,
            ) -> Option<Self::Output> {
                let mut result = Self::Output::with_capacity(values.len());
                for (index, value) in values.enumerate() {
                    let Some(value) = value else {
                        continue;
                    };
                    ctx.enter_index(index, value.range());
                    let deserialized = Deserializable::deserialize(ctx, &value, "");
                    ctx.exit_index();
                    if let Some(value) = deserialized {
                        result.insert(value);
                    }
                }
                Some(result)
            }
        }
        value.deserialize(ctx, Visitor(PhantomData), name)
    }
}

impl<K: Hash + Eq + Deserializable, T: Deserializable, H: Default + BuildHasher> Deserializable
    for HashMap<K, T, H>
{
    fn deserialize<V: DeserializableValue>(
        ctx: &mut dyn DeserializationContext<State = V::State>,
        value: &V,
        name: &str,
    ) -> Option<Self> {
        struct Visitor<K, T, H>(PhantomData<(K, T, H)>);
        impl<S, K: Hash + Eq + Deserializable, T: Deserializable, H: Default + BuildHasher>
            DeserializationVisitor<S> for Visitor<K, T, H>
        {
            type Output = HashMap<K, T, H>;
            const EXPECTED_TYPE: DeserializableTypes = DeserializableTypes::MAP;
            fn visit_map(
                self,
                ctx: &mut dyn DeserializationContext<State = S>,
                members: &mut MapMembers<'_, S>,
                _range: TextRange,
                _name: &str,
            ) -> Option<Self::Output> {
                let mut result =
                    Self::Output::with_capacity_and_hasher(members.len(), H::default());
                for (key, value) in members.flatten() {
                    let key = Deserializable::deserialize(ctx, &key, "");
                    let value = Deserializable::deserialize(ctx, &value, "");
                    if let (Some(key), Some(value)) = (key, value) {
                        result.insert(key, value);
                    }
                }
                Some(result)
            }
        }
        value.deserialize(ctx, Visitor(PhantomData), name)
    }
}

impl<K: Ord + Deserializable, T: Deserializable> Deserializable for BTreeMap<K, T> {
    fn deserialize<V: DeserializableValue>(
        ctx: &mut dyn DeserializationContext<State = V::State>,
        value: &V,
        name: &str,
    ) -> Option<Self> {
        struct Visitor<K, T>(PhantomData<(K, T)>);
        impl<S, K: Ord + Deserializable, T: Deserializable> DeserializationVisitor<S> for Visitor<K, T> {
            type Output = BTreeMap<K, T>;
            const EXPECTED_TYPE: DeserializableTypes = DeserializableTypes::MAP;
            fn visit_map(
                self,
                ctx: &mut dyn DeserializationContext<State = S>,
                members: &mut MapMembers<'_, S>,
                _range: TextRange,
                _name: &str,
            ) -> Option<Self::Output> {
                let mut result = Self::Output::default();
                for (key, value) in members.flatten() {
                    let key = Deserializable::deserialize(ctx, &key, "");
                    let value = Deserializable::deserialize(ctx, &value, "");
                    if let (Some(key), Some(value)) = (key, value) {
                        result.insert(key, value);
                    }
                }
                Some(result)
            }
        }
        value.deserialize(ctx, Visitor(PhantomData), name)
    }
}

#[cfg(feature = "indexmap")]
impl<K: Hash + Eq + Deserializable, T: Deserializable, H: Default + BuildHasher> Deserializable
    for indexmap::IndexMap<K, T, H>
{
    fn deserialize<V: DeserializableValue>(
        ctx: &mut dyn DeserializationContext<State = V::State>,
        value: &V,
        name: &str,
    ) -> Option<Self> {
        struct Visitor<K, T, H>(PhantomData<(K, T, H)>);
        impl<S, K: Hash + Eq + Deserializable, T: Deserializable, H: Default + BuildHasher>
            DeserializationVisitor<S> for Visitor<K, T, H>
        {
            type Output = indexmap::IndexMap<K, T, H>;
            const EXPECTED_TYPE: DeserializableTypes = DeserializableTypes::MAP;
            fn visit_map(
                self,
                ctx: &mut dyn DeserializationContext<State = S>,
                members: &mut MapMembers<'_, S>,
                _range: TextRange,
                _name: &str,
            ) -> Option<Self::Output> {
                let mut result =
                    Self::Output::with_capacity_and_hasher(members.len(), H::default());
                for (key, value) in members.flatten() {
                    let key = Deserializable::deserialize(ctx, &key, "");
                    let value = Deserializable::deserialize(ctx, &value, "");
                    if let (Some(key), Some(value)) = (key, value) {
                        result.insert(key, value);
                    }
                }
                Some(result)
            }
        }
        value.deserialize(ctx, Visitor(PhantomData), name)
    }
}

#[cfg(feature = "camino")]
impl Deserializable for camino::Utf8PathBuf {
    fn deserialize<V: DeserializableValue>(
        ctx: &mut dyn DeserializationContext<State = V::State>,
        value: &V,
        name: &str,
    ) -> Option<Self> {
        String::deserialize(ctx, value, name).map(Self::from)
    }
}
