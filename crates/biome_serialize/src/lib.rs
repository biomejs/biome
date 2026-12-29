//! Serializes Rust values without constructing an intermediate tree.
//! Formats receive one borrowed event at a time. Children cross a type-erased
//! interface so that their traversal is shared by all output formats.

mod impls;
pub mod json;
#[cfg(feature = "serde")]
pub mod adapters {
    pub mod serde;
}
pub use biome_serialize_macros::Serializable;
use std::fmt;

/// Describes one value to a format. The derive uses camelCase names unless
/// overridden with `rename` or `rename_all`. Native `serializable` attributes
/// take precedence over equivalent `serde` attributes.
///
/// ```
/// use biome_serialize::{Serializable, json::serialize_to_json_bytes};
///
/// #[derive(Serializable)]
/// struct Options {
///     line_width: u16,
///     #[serializable(skip_serializing_if = "Option::is_none")]
///     enabled: Option<bool>,
/// }
///
/// let options = Options { line_width: 80, enabled: None };
/// assert_eq!(serialize_to_json_bytes(&options).unwrap(), br#"{"lineWidth":80}"#);
/// ```
pub trait Serializable {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Output, S::Error>;

    /// Entry point shared by formats when traversing children. Handwritten
    /// implementations only need to implement [Self::serialize].
    fn serialize_erased(&self, serializer: ErasedSerializer<'_>) -> Result<(), SerializationError> {
        self.serialize(serializer)
    }
}

/// Consumes one event and returns the format's result.
pub trait Serializer: Sized {
    type Output;
    type Error: From<SerializationError>;
    fn emit(self, event: Event<'_>) -> Result<Self::Output, Self::Error>;

    /// Supplies the exact number of elements, or `None` if it is not known in advance.
    fn serialize_array(
        self,
        len: Option<usize>,
        items: impl Fn(&mut dyn SerializeArray) -> Result<(), SerializationError>,
    ) -> Result<Self::Output, Self::Error> {
        self.emit(Event::Array(len, ArrayItems(&items)))
    }

    /// Supplies the exact number of entries after any fields have been omitted,
    /// or `None` when deciding which fields to include during traversal.
    fn serialize_map(
        self,
        len: Option<usize>,
        entries: impl Fn(&mut dyn SerializeMap) -> Result<(), SerializationError>,
    ) -> Result<Self::Output, Self::Error> {
        self.emit(Event::Map(len, MapEntries(&entries)))
    }
}

/// A single value. Compound events borrow a callback that writes the children
/// into the format's builder, without collecting them first.
#[derive(Clone, Copy)]
pub enum Event<'a> {
    Null,
    Bool(bool),
    Number(Number<'a>),
    Str(&'a str),
    Array(Option<usize>, ArrayItems<'a>),
    Map(Option<usize>, MapEntries<'a>),
}

#[derive(Clone, Copy)]
pub struct ArrayItems<'a>(&'a dyn Fn(&mut dyn SerializeArray) -> Result<(), SerializationError>);

impl ArrayItems<'_> {
    /// Writes the elements in order, stopping at the first failed write even if the callback ignores it.
    pub fn write_to<T: SerializeArray>(self, array: T) -> Result<T, SerializationError> {
        let mut output = Ok(array);
        let result = (self.0)(&mut output);
        let array = output?;
        result.map(|()| array)
    }
}

#[derive(Clone, Copy)]
pub struct MapEntries<'a>(&'a dyn Fn(&mut dyn SerializeMap) -> Result<(), SerializationError>);

impl MapEntries<'_> {
    /// Writes the entries in order, stopping at the first failed write even if the callback ignores it.
    pub fn write_to<T: SerializeMap>(self, map: T) -> Result<T, SerializationError> {
        let mut output = Ok(map);
        let result = (self.0)(&mut output);
        let map = output?;
        result.map(|()| map)
    }
}

#[derive(Clone, Copy)]
pub enum Number<'a> {
    Signed(i64),
    Unsigned(u64),
    I128(i128),
    U128(u128),
    F32(f32),
    F64(f64),
    /// Formats must validate the spelling before writing it as a numeric literal.
    Text(&'a str),
}

pub trait SerializeArray {
    fn element(&mut self, value: &dyn ErasedSerializable) -> Result<(), SerializationError>;
}

pub trait SerializeMap {
    /// Tests whether a key would overwrite the discriminator of an internally
    /// tagged value. Formats that stringify keys must compare their wire names.
    fn matches_tag(&self, key: Event<'_>, tag: &str) -> bool {
        matches!(key, Event::Str(name) if name == tag)
    }

    fn entry(
        &mut self,
        key: &dyn ErasedSerializable,
        value: &dyn ErasedSerializable,
    ) -> Result<(), SerializationError>;
}

// A callback cannot undo a partial write. Replace the output with the first
// error so later calls can neither write more data nor hide the failure.
fn write_child<T>(
    output: &mut Result<T, SerializationError>,
    write: impl FnOnce(&mut T) -> Result<(), SerializationError>,
) -> Result<(), SerializationError> {
    let target = output.as_mut().map_err(|error| error.clone())?;
    write(target).inspect_err(|error| *output = Err(error.clone()))
}

impl<T: SerializeArray> SerializeArray for Result<T, SerializationError> {
    fn element(&mut self, value: &dyn ErasedSerializable) -> Result<(), SerializationError> {
        write_child(self, |array| array.element(value))
    }
}

impl<T: SerializeMap> SerializeMap for Result<T, SerializationError> {
    fn matches_tag(&self, key: Event<'_>, tag: &str) -> bool {
        self.as_ref().is_ok_and(|map| map.matches_tag(key, tag))
    }

    fn entry(
        &mut self,
        key: &dyn ErasedSerializable,
        value: &dyn ErasedSerializable,
    ) -> Result<(), SerializationError> {
        write_child(self, |map| map.entry(key, value))
    }
}

pub type Emit<'a> = dyn FnMut(Event<'_>) -> Result<(), SerializationError> + 'a;

/// Object-safe bridge between a container and its heterogeneous children.
/// Implement [trait@Serializable] instead of implementing this trait directly.
pub trait ErasedSerializable {
    fn emit_to(&self, emit: &mut Emit<'_>) -> Result<(), SerializationError>;
}

impl<T: Serializable + ?Sized> ErasedSerializable for T {
    fn emit_to(&self, emit: &mut Emit<'_>) -> Result<(), SerializationError> {
        self.serialize_erased(ErasedSerializer(emit))
    }
}

fn emit_one(
    value: &(impl ErasedSerializable + ?Sized),
    emit: &mut Emit<'_>,
) -> Result<(), SerializationError> {
    let mut started = false;
    let mut complete = false;
    value.emit_to(&mut |event| {
        if started {
            complete = false;
            return Err(SerializationError::new(
                "Expected a single serialized value",
            ));
        }
        started = true;
        emit(event)?;
        complete = true;
        Ok(())
    })?;
    if !complete {
        return Err(SerializationError::new("Missing serialized value"));
    }
    Ok(())
}

/// Forwards a single event to the caller without specializing traversal on the format.
pub struct ErasedSerializer<'a>(&'a mut Emit<'a>);

impl Serializer for ErasedSerializer<'_> {
    type Output = ();
    type Error = SerializationError;

    fn emit(self, event: Event<'_>) -> Result<(), SerializationError> {
        (self.0)(event)
    }
}

#[derive(Clone, Debug)]
pub struct SerializationError {
    message: String,
    path: Vec<PathSegment>,
}

#[derive(Clone, Debug)]
enum PathSegment {
    Key(String),
    Index(usize),
}

impl SerializationError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            path: Vec::new(),
        }
    }

    pub fn at_key(mut self, key: &str) -> Self {
        self.path.push(PathSegment::Key(key.to_owned()));
        self
    }

    pub fn at_index(mut self, index: usize) -> Self {
        self.path.push(PathSegment::Index(index));
        self
    }
}

impl fmt::Display for SerializationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (i, segment) in self.path.iter().rev().enumerate() {
            match segment {
                PathSegment::Index(index) => write!(f, "[{index}]")?,
                PathSegment::Key(key) if key.is_empty() || key.contains(['.', '[', ']']) => {
                    write!(f, "[{key:?}]")?
                }
                PathSegment::Key(key) => {
                    if i != 0 {
                        f.write_str(".")?;
                    }
                    f.write_str(key)?;
                }
            }
        }
        if !self.path.is_empty() {
            f.write_str(": ")?;
        }
        f.write_str(&self.message)
    }
}

impl std::error::Error for SerializationError {}

#[doc(hidden)]
pub fn erased_from_fn<F>(f: F) -> impl ErasedSerializable
where
    F: Fn(ErasedSerializer<'_>) -> Result<(), SerializationError>,
{
    struct Custom<F>(F);
    impl<F: Fn(ErasedSerializer<'_>) -> Result<(), SerializationError>> ErasedSerializable
        for Custom<F>
    {
        fn emit_to(&self, emit: &mut Emit<'_>) -> Result<(), SerializationError> {
            (self.0)(ErasedSerializer(emit))
        }
    }
    Custom(f)
}

#[doc(hidden)]
pub struct Tagged<'a, S>(pub S, pub &'a str, pub &'a str);

impl<S: Serializer> Serializer for Tagged<'_, S> {
    type Output = S::Output;
    type Error = S::Error;
    fn emit(self, event: Event<'_>) -> Result<Self::Output, Self::Error> {
        let Event::Map(len, entries) = event else {
            return Err(SerializationError::new("Internally tagged newtype requires a map").into());
        };
        self.0
            .serialize_map(len.and_then(|n| n.checked_add(1)), |map| {
                map.entry(&self.1, &self.2)?;
                entries.write_to(TaggedEntries { map, tag: self.1 })?;
                Ok(())
            })
    }
}

struct TaggedEntries<'a> {
    map: &'a mut dyn SerializeMap,
    tag: &'a str,
}

impl SerializeMap for TaggedEntries<'_> {
    fn matches_tag(&self, key: Event<'_>, tag: &str) -> bool {
        self.map.matches_tag(key, tag)
    }

    fn entry(
        &mut self,
        key: &dyn ErasedSerializable,
        value: &dyn ErasedSerializable,
    ) -> Result<(), SerializationError> {
        emit_one(key, &mut |event| {
            if self.map.matches_tag(event, self.tag) {
                return Err(
                    SerializationError::new("Field conflicts with the internal tag")
                        .at_key(self.tag),
                );
            }
            self.map.entry(&erased_from_fn(|s| s.emit(event)), value)
        })
    }
}

/// Implements Serde forwarding for a type with a handwritten [trait@Serializable] implementation.
#[cfg(feature = "serde")]
#[macro_export]
macro_rules! impl_serde {
    ($ty:ty) => {
        impl ::serde::Serialize for $ty {
            fn serialize<S: ::serde::Serializer>(
                &self,
                serializer: S,
            ) -> ::core::result::Result<S::Ok, S::Error> {
                $crate::adapters::serde::serialize(self, serializer)
            }
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Default)]
    struct RejectWrites {
        attempted: bool,
    }

    impl SerializeArray for RejectWrites {
        fn element(&mut self, _: &dyn ErasedSerializable) -> Result<(), SerializationError> {
            assert!(!self.attempted, "wrote after a failed element");
            self.attempted = true;
            Err(SerializationError::new("element failed"))
        }
    }

    impl SerializeMap for RejectWrites {
        fn entry(
            &mut self,
            _: &dyn ErasedSerializable,
            _: &dyn ErasedSerializable,
        ) -> Result<(), SerializationError> {
            Err(SerializationError::new("entry failed"))
        }
    }

    #[test]
    fn callbacks_preserve_the_first_format_error() {
        let items = ArrayItems(&|array| {
            let _ = array.element(&1);
            let _ = array.element(&2);
            Ok(())
        });
        let error = items.write_to(RejectWrites::default()).unwrap_err();
        assert_eq!(error.to_string(), "element failed");

        let entries = MapEntries(&|map| {
            let _ = map.entry(&"a", &1);
            Err(SerializationError::new("callback failed"))
        });
        let error = entries.write_to(RejectWrites::default()).unwrap_err();
        assert_eq!(error.to_string(), "entry failed");
    }
}
