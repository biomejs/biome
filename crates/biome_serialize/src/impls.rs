use crate::{ErasedSerializable, Event, Number, Serializable, SerializationError, Serializer};
use biome_text_edit::{CompressedOp, DiffOp, TextEdit};
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::num::*;
use std::path::{Path, PathBuf};
use std::sync::Arc;

impl Serializable for str {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Output, S::Error> {
        serializer.emit(Event::Str(self))
    }
}

impl Serializable for () {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Output, S::Error> {
        serializer.emit(Event::Null)
    }
}

impl Serializable for bool {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Output, S::Error> {
        serializer.emit(Event::Bool(*self))
    }
}

macro_rules! numbers {
    ($variant:ident, $($ty:ty),+) => {$(
        impl Serializable for $ty {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Output, S::Error> {
                serializer.emit(Event::Number(Number::$variant((*self).into())))
            }
        }
    )+};
}

numbers!(Signed, i8, i16, i32, i64);
numbers!(Unsigned, u8, u16, u32, u64);
numbers!(I128, i128);
numbers!(U128, u128);
numbers!(F32, f32);
numbers!(F64, f64);

impl Serializable for usize {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Output, S::Error> {
        (*self as u64).serialize(serializer)
    }
}

impl Serializable for isize {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Output, S::Error> {
        (*self as i64).serialize(serializer)
    }
}

macro_rules! nonzero {
    ($($ty:ty),+) => {$(
        impl Serializable for $ty {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Output, S::Error> {
                self.get().serialize(serializer)
            }
        }
    )+};
}

nonzero!(
    NonZeroI8,
    NonZeroI16,
    NonZeroI32,
    NonZeroI64,
    NonZeroI128,
    NonZeroIsize,
    NonZeroU8,
    NonZeroU16,
    NonZeroU32,
    NonZeroU64,
    NonZeroU128,
    NonZeroUsize
);

impl Serializable for Path {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Output, S::Error> {
        self.to_str()
            .ok_or_else(|| SerializationError::new("Path is not valid UTF-8"))?
            .serialize(serializer)
    }
}

impl Serializable for biome_rowan::Text {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Output, S::Error> {
        self.text().serialize(serializer)
    }
}

impl<T: Serializable> Serializable for Option<T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Output, S::Error> {
        match self {
            Some(value) => value.serialize(serializer),
            None => serializer.emit(Event::Null),
        }
    }
}

macro_rules! deref {
    ([$($params:tt)*] $ty:ty) => {
        impl<$($params)*> Serializable for $ty {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Output, S::Error> {
                (**self).serialize(serializer)
            }
        }
    };
}

deref!([] String);
deref!([] PathBuf);
deref!([T: Serializable + ?Sized] &T);
deref!([T: Serializable + ?Sized] Box<T>);
deref!([T: Serializable + ?Sized] Arc<T>);
deref!([T: Serializable + ToOwned + ?Sized] Cow<'_, T>);
deref!([T: Serializable] Vec<T>);
#[cfg(feature = "smallvec")]
deref!([T: Serializable, const N: usize] smallvec::SmallVec<[T; N]>);

impl<T: Serializable, const N: usize> Serializable for [T; N] {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Output, S::Error> {
        self.as_slice().serialize(serializer)
    }
}

macro_rules! sequence {
    ([$($params:tt)*] $ty:ty) => {
        impl<$($params)*> Serializable for $ty {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Output, S::Error> {
                serializer.serialize_array(Some(self.len()), |array| {
                    for value in self { array.element(value)?; }
                    Ok(())
                })
            }
        }
    };
}

sequence!([T: Serializable] [T]);
sequence!([T: Serializable, H] HashSet<T, H>);
sequence!([T: Serializable] BTreeSet<T>);
#[cfg(feature = "indexmap")]
sequence!([T: Serializable, H] indexmap::IndexSet<T, H>);

macro_rules! map {
    ([$($params:tt)*] $ty:ty) => {
        impl<$($params)*> Serializable for $ty {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Output, S::Error> {
                serializer.serialize_map(Some(self.len()), |map| {
                    for (key, value) in self { map.entry(key, value)?; }
                    Ok(())
                })
            }
        }
    };
}

map!([K: Serializable, V: Serializable, H] HashMap<K, V, H>);
map!([K: Serializable, V: Serializable] BTreeMap<K, V>);
#[cfg(feature = "indexmap")]
map!([K: Serializable, V: Serializable, H] indexmap::IndexMap<K, V, H>);

macro_rules! tuple {
    ($($i:tt: $ty:ident),+) => {
        impl<$($ty: Serializable),+> Serializable for ($($ty,)+) {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Output, S::Error> {
                serializer.serialize_array(Some([$(stringify!($ty)),+].len()), |array| {
                    $(array.element(&self.$i)?;)+
                    Ok(())
                })
            }
        }
    };
}

tuple!(0: A);
tuple!(0: A, 1: B);
tuple!(0: A, 1: B, 2: C);
tuple!(0: A, 1: B, 2: C, 3: D);
tuple!(0: A, 1: B, 2: C, 3: D, 4: E);
tuple!(0: A, 1: B, 2: C, 3: D, 4: E, 5: F);
tuple!(0: A, 1: B, 2: C, 3: D, 4: E, 5: F, 6: G);
tuple!(0: A, 1: B, 2: C, 3: D, 4: E, 5: F, 6: G, 7: H);
tuple!(0: A, 1: B, 2: C, 3: D, 4: E, 5: F, 6: G, 7: H, 8: I);
tuple!(0: A, 1: B, 2: C, 3: D, 4: E, 5: F, 6: G, 7: H, 8: I, 9: J);
tuple!(0: A, 1: B, 2: C, 3: D, 4: E, 5: F, 6: G, 7: H, 8: I, 9: J, 10: K);
tuple!(0: A, 1: B, 2: C, 3: D, 4: E, 5: F, 6: G, 7: H, 8: I, 9: J, 10: K, 11: L);

#[cfg(feature = "camino")]
impl Serializable for camino::Utf8Path {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Output, S::Error> {
        self.as_str().serialize(serializer)
    }
}

#[cfg(feature = "camino")]
deref!([] camino::Utf8PathBuf);

#[cfg(feature = "serde_json")]
impl Serializable for serde_json::Value {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Output, S::Error> {
        match self {
            Self::Null => serializer.emit(Event::Null),
            Self::Bool(b) => b.serialize(serializer),
            Self::Number(n) => {
                if let Some(n) = n.as_u64() {
                    n.serialize(serializer)
                } else if let Some(n) = n.as_i64() {
                    n.serialize(serializer)
                } else if let Some(value) = n.as_f64()
                    && serde_json::Number::from_f64(value).as_ref() == Some(n)
                {
                    value.serialize(serializer)
                } else {
                    serializer.emit(Event::Number(Number::Text(&n.to_string())))
                }
            }
            Self::String(s) => s.serialize(serializer),
            Self::Array(values) => values.serialize(serializer),
            Self::Object(entries) => serializer.serialize_map(Some(entries.len()), |map| {
                for (key, value) in entries {
                    map.entry(key, value)?;
                }
                Ok(())
            }),
        }
    }
}

impl Serializable for std::time::Duration {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Output, S::Error> {
        serializer.serialize_map(Some(2), |map| {
            map.entry(&"secs", &self.as_secs())?;
            map.entry(&"nanos", &self.subsec_nanos())
        })
    }
}

impl<T: Serializable> Serializable for std::ops::Range<T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Output, S::Error> {
        serializer.serialize_map(Some(2), |map| {
            map.entry(&"start", &self.start)?;
            map.entry(&"end", &self.end)
        })
    }
}

// biome_rowan depends on biome_text_edit, so the edit types cannot depend on this crate.
impl Serializable for TextEdit {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Output, S::Error> {
        let (dictionary, ops) = self.as_parts();
        serializer.serialize_map(Some(2), |map| {
            map.entry(&"dictionary", &dictionary)?;
            map.entry(&"ops", &ops)
        })
    }
}

struct Field<'a>(&'static str, &'a dyn ErasedSerializable);

impl Serializable for Field<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Output, S::Error> {
        serializer.serialize_map(Some(1), |map| map.entry(&self.0, self.1))
    }
}

impl Serializable for CompressedOp {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Output, S::Error> {
        serializer.serialize_map(Some(1), |map| match self {
            Self::DiffOp(op) => map.entry(&"diffOp", op),
            Self::EqualLines { line_count } => {
                map.entry(&"equalLines", &Field("line_count", line_count))
            }
        })
    }
}

impl Serializable for DiffOp {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Output, S::Error> {
        let (kind, range) = match self {
            Self::Equal { range } => ("equal", range),
            Self::Insert { range } => ("insert", range),
            Self::Delete { range } => ("delete", range),
        };
        serializer.serialize_map(Some(1), |map| map.entry(&kind, &Field("range", range)))
    }
}

impl Serializable for biome_rowan::TextSize {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Output, S::Error> {
        u32::from(*self).serialize(serializer)
    }
}

impl Serializable for biome_rowan::TextRange {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Output, S::Error> {
        [self.start(), self.end()].serialize(serializer)
    }
}
