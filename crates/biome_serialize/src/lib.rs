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
        self.emit(Event::Array(len, &items))
    }

    /// Supplies the exact number of entries after any fields have been omitted,
    /// or `None` when deciding which fields to include during traversal.
    fn serialize_map(
        self,
        len: Option<usize>,
        entries: impl Fn(&mut dyn SerializeMap) -> Result<(), SerializationError>,
    ) -> Result<Self::Output, Self::Error> {
        self.emit(Event::Map(len, &entries))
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
    Array(Option<usize>, &'a ArrayItems<'a>),
    Map(Option<usize>, &'a MapEntries<'a>),
}

pub type ArrayItems<'a> = dyn Fn(&mut dyn SerializeArray) -> Result<(), SerializationError> + 'a;
pub type MapEntries<'a> = dyn Fn(&mut dyn SerializeMap) -> Result<(), SerializationError> + 'a;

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

// A callback may handle an entry error, but it cannot undo a partial write.
struct Checked<T> {
    inner: T,
    failure: Option<SerializationError>,
}

impl<T> Checked<T> {
    fn run(
        inner: T,
        write: impl FnOnce(&mut Self) -> Result<(), SerializationError>,
    ) -> Result<T, SerializationError> {
        let mut builder = Self {
            inner,
            failure: None,
        };
        let result = write(&mut builder);
        if let Some(error) = builder.failure {
            return Err(error);
        }
        result?;
        Ok(builder.inner)
    }

    fn push(
        &mut self,
        write: impl FnOnce(&mut T) -> Result<(), SerializationError>,
    ) -> Result<(), SerializationError> {
        if let Some(error) = &self.failure {
            return Err(error.clone());
        }
        write(&mut self.inner).inspect_err(|error| self.failure = Some(error.clone()))
    }
}

impl<T: SerializeArray> SerializeArray for Checked<T> {
    fn element(&mut self, value: &dyn ErasedSerializable) -> Result<(), SerializationError> {
        self.push(|inner| inner.element(value))
    }
}

impl<T: SerializeMap> SerializeMap for Checked<T> {
    fn matches_tag(&self, key: Event<'_>, tag: &str) -> bool {
        self.inner.matches_tag(key, tag)
    }

    fn entry(
        &mut self,
        key: &dyn ErasedSerializable,
        value: &dyn ErasedSerializable,
    ) -> Result<(), SerializationError> {
        self.push(|inner| inner.entry(key, value))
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
                Checked::run(TaggedEntries { map, tag: self.1 }, |payload| {
                    entries(payload)
                })?;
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
