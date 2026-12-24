//! AST definitions for converting untyped syntax nodes into typed AST nodes.
//!
//! Every field of every AST node is optional, this is to allow the parser to recover
//! from any error and produce an ast from any source code. If you don't want to account for
//! optionals for everything, you can use ...

use biome_text_size::TextRange;
#[cfg(feature = "serde")]
use serde::Serialize;
use std::any::TypeId;
use std::error::Error;
use std::fmt::{self, Debug, Display, Formatter};
use std::hash::{Hash, Hasher};
use std::iter::FusedIterator;
use std::marker::PhantomData;

mod mutation;

use crate::syntax::{SyntaxSlot, SyntaxSlots};
use crate::{
    Language, RawSyntaxKind, SyntaxKind, SyntaxList, SyntaxNode, SyntaxToken, SyntaxTriviaPiece,
    Text,
};
pub use mutation::*;

/// Represents a set of [SyntaxKind] as a bitfield, with each bit representing
/// whether the corresponding [RawSyntaxKind] value is contained in the set
///
/// This is similar to the `TokenSet` struct in `biome_js_parser`, with the
/// bitfield here being twice as large as it needs to cover all nodes as well
/// as all token kinds
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SyntaxKindSet<L: Language>([u128; 6], PhantomData<L>);

impl<L> SyntaxKindSet<L>
where
    L: Language,
{
    /// The empty set, containing no [SyntaxKind].
    pub const EMPTY: Self = Self([0; 6], PhantomData);

    /// Create a new [SyntaxKindSet] containing only the provided [SyntaxKind]
    pub fn of(kind: L::Kind) -> Self {
        Self::from_raw(kind.to_raw())
    }

    /// Create a new [SyntaxKindSet] containing only the provided [RawSyntaxKind]
    ///
    /// Unlike `SyntaxKindSet::of` this function can be evaluated in constants,
    /// and will result in a compile-time error if the value overflows:
    ///
    /// ```compile_fail
    /// # use biome_rowan::{SyntaxKindSet, RawSyntaxKind, raw_language::RawLanguage};
    /// const EXAMPLE: SyntaxKindSet<RawLanguage> =
    ///     SyntaxKindSet::<RawLanguage>::from_raw(RawSyntaxKind(768));
    /// # println!("{EXAMPLE:?}"); // The constant must be used to be evaluated
    /// ```
    pub const fn from_raw(kind: RawSyntaxKind) -> Self {
        let RawSyntaxKind(kind) = kind;

        let index = kind as usize / u128::BITS as usize;
        let shift = kind % u128::BITS as u16;
        let mask = 1 << shift;

        let mut bits = [0; 6];
        bits[index] = mask;

        Self(bits, PhantomData)
    }

    /// Returns the union of the two sets `self` and `other`
    pub const fn union(self, other: Self) -> Self {
        Self(
            [
                self.0[0] | other.0[0],
                self.0[1] | other.0[1],
                self.0[2] | other.0[2],
                self.0[3] | other.0[3],
                self.0[4] | other.0[4],
                self.0[5] | other.0[5],
            ],
            PhantomData,
        )
    }

    /// Returns the kinds contained in both `self` and `other`
    pub const fn intersection(self, other: Self) -> Self {
        Self(
            [
                self.0[0] & other.0[0],
                self.0[1] & other.0[1],
                self.0[2] & other.0[2],
                self.0[3] & other.0[3],
                self.0[4] & other.0[4],
                self.0[5] & other.0[5],
            ],
            PhantomData,
        )
    }

    /// Returns true if this set contains no kind
    pub fn is_empty(self) -> bool {
        self.0 == [0; 6]
    }

    /// Adds `kind` to this set
    #[inline]
    pub fn insert(&mut self, kind: L::Kind) {
        let RawSyntaxKind(kind) = kind.to_raw();
        self.0[kind as usize / u128::BITS as usize] |= 1 << (kind % u128::BITS as u16);
    }

    /// Returns true if `kind` is contained in this set
    pub fn matches(self, kind: L::Kind) -> bool {
        self.matches_raw(kind.to_raw())
    }

    /// Returns true if the raw `kind` is contained in this set
    pub(crate) fn matches_raw(self, kind: RawSyntaxKind) -> bool {
        let RawSyntaxKind(kind) = kind;

        let index = kind as usize / u128::BITS as usize;
        let shift = kind % u128::BITS as u16;
        let mask = 1 << shift;

        self.0[index] & mask != 0
    }

    /// Returns an iterator over all the [SyntaxKind] contained in this set,
    /// in ascending order of their raw value
    pub fn iter(self) -> impl Iterator<Item = L::Kind> {
        self.iter_raw().map(<L::Kind as SyntaxKind>::from_raw)
    }

    /// Returns an iterator over the raw kinds contained in this set, in
    /// ascending order
    fn iter_raw(self) -> SyntaxKindSetRawIter {
        SyntaxKindSetRawIter {
            words: self.0,
            word_index: 0,
        }
    }
}

/// A [SyntaxKindSet] that doesn't name its language in its type, like
/// [SendNode](crate::SendNode) does for nodes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SendSyntaxKindSet {
    language: TypeId,
    bits: [u128; 6],
}

impl SendSyntaxKindSet {
    /// Returns the typed set, or `None` if it holds kinds of another language
    /// than `L`.
    pub fn into_kinds<L: Language>(self) -> Option<SyntaxKindSet<L>> {
        (self.language == TypeId::of::<L>()).then_some(SyntaxKindSet(self.bits, PhantomData))
    }
}

impl<L: Language> From<SyntaxKindSet<L>> for SendSyntaxKindSet {
    fn from(kinds: SyntaxKindSet<L>) -> Self {
        Self {
            language: TypeId::of::<L>(),
            bits: kinds.0,
        }
    }
}

/// Iterator over the raw kinds of a [SyntaxKindSet], in ascending order.
///
/// Each step costs time proportional to the number of empty words skipped, not
/// to the number of bits in the set.
struct SyntaxKindSetRawIter {
    /// The bits of the set that have not been yielded yet.
    words: [u128; 6],
    /// Index of the first word of `words` that can still have a bit set.
    word_index: usize,
}

impl Iterator for SyntaxKindSetRawIter {
    type Item = RawSyntaxKind;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        while let Some(word) = self.words.get_mut(self.word_index) {
            if *word != 0 {
                let bit = word.trailing_zeros();
                // Clears the lowest set bit, the one yielded here.
                *word &= *word - 1;
                let raw = self.word_index as u32 * u128::BITS + bit;
                return Some(RawSyntaxKind(raw as u16));
            }
            self.word_index += 1;
        }
        None
    }
}

impl FusedIterator for SyntaxKindSetRawIter {}

impl<L: Language> Default for SyntaxKindSet<L> {
    fn default() -> Self {
        Self::EMPTY
    }
}

/// The main trait to go from untyped `SyntaxNode` to a typed ast. The
/// conversion itself has zero runtime cost: ast and syntax nodes have exactly
/// the same representation: a pointer to the tree root and a pointer to the
/// node itself.
///
/// The only exception to this is for Dynamic nodes, which allow the fields
/// of the AstNode to be mapped to any slot of the SyntaxNode using an additional
/// `slot_map`. This must get built every time the untyped syntax node is
/// converted into the typed ast node, and is determined by the order of fields
/// in the original grammar. Even still, this cost is relatively low and should
/// not be considered prohibitive, as the only work done is checking
/// [AstNode::can_cast] for each of the children to their respective slots.
pub trait AstNode: Clone {
    type Language: Language;

    const KIND_SET: SyntaxKindSet<Self::Language>;

    /// Returns `true` if a node with the given kind can be cased to this AST node.
    fn can_cast(kind: <Self::Language as Language>::Kind) -> bool;

    /// Tries to cast the passed syntax node to this AST node.
    ///
    /// # Returns
    ///
    /// [None] if the passed node is of a different kind. [Some] otherwise.
    fn cast(syntax: SyntaxNode<Self::Language>) -> Option<Self>
    where
        Self: Sized;

    /// Takes a reference of a syntax node and tries to cast it to this AST node.
    ///
    /// Only creates a clone of the syntax node if casting the node is possible.
    fn cast_ref(syntax: &SyntaxNode<Self::Language>) -> Option<Self>
    where
        Self: Sized,
    {
        if Self::can_cast(syntax.kind()) {
            Self::cast(syntax.clone())
        } else {
            None
        }
    }

    /// Tries to cast the passed syntax node to this AST node.
    ///
    /// # Returns
    /// * [Ok] if the passed node can be cast into this [AstNode]
    /// * [Err(syntax)](Err) If the node is of another kind.
    ///
    /// # Examples
    ///
    /// ```
    /// # use biome_rowan::AstNode;
    /// # use biome_rowan::raw_language::{LiteralExpression, RawLanguageKind, RawLanguageRoot, RawSyntaxTreeBuilder};
    ///
    /// let mut builder = RawSyntaxTreeBuilder::new();
    ///
    /// builder.start_node(RawLanguageKind::ROOT);
    /// builder.start_node(RawLanguageKind::LITERAL_EXPRESSION);
    /// builder.token(RawLanguageKind::STRING_TOKEN, "'abcd'");
    /// builder.finish_node();
    /// builder.finish_node();
    ///
    /// let root_syntax = builder.finish();
    /// let root = RawLanguageRoot::cast_ref(&root_syntax).expect("Root to be a raw language root");
    ///
    /// // Returns `OK` because syntax is a `RawLanguageRoot`
    /// assert_eq!(RawLanguageRoot::try_cast(root.syntax().clone()), Ok(root.clone()));
    /// // Returns `Err` with the syntax node passed to `try_cast` because `root` isn't a `LiteralExpression`
    /// assert_eq!(LiteralExpression::try_cast(root.syntax().clone()), Err(root_syntax));
    /// ```
    fn try_cast(syntax: SyntaxNode<Self::Language>) -> Result<Self, SyntaxNode<Self::Language>> {
        if Self::can_cast(syntax.kind()) {
            Ok(Self::unwrap_cast(syntax))
        } else {
            Err(syntax)
        }
    }

    /// Returns the underlying syntax node.
    fn syntax(&self) -> &SyntaxNode<Self::Language>;

    /// Returns the underlying syntax node.
    fn into_syntax(self) -> SyntaxNode<Self::Language>;

    /// Cast this node to this AST node
    ///
    /// # Panics
    /// Panics if the underlying node cannot be cast to this AST node
    fn unwrap_cast(syntax: SyntaxNode<Self::Language>) -> Self
    where
        Self: Sized,
    {
        let kind = syntax.kind();
        Self::cast(syntax).unwrap_or_else(|| {
            panic!(
                "Tried to cast node with kind {:?} as `{:?}` but was unable to cast",
                kind,
                std::any::type_name::<Self>()
            )
        })
    }

    /// Returns the string representation of this node without the leading and trailing trivia
    ///
    /// ## Warning
    ///
    /// This function allocates a [String]
    fn to_trimmed_string(&self) -> std::string::String {
        self.syntax().text_trimmed().to_string()
    }

    /// Returns the string representation of this node without trivia, without allocating a string, if possible
    fn to_trimmed_text(&self) -> Text {
        self.syntax().text_trimmed().into_text()
    }

    fn range(&self) -> TextRange {
        self.syntax().text_trimmed_range()
    }

    fn clone_subtree(&self) -> Self
    where
        Self: Sized,
    {
        Self::cast(self.syntax().clone_subtree()).unwrap()
    }

    fn parent<T: AstNode<Language = Self::Language>>(&self) -> Option<T> {
        self.syntax().parent().and_then(T::cast)
    }

    /// Return a new version of this node with the leading trivia of its first token replaced with `trivia`.
    fn with_leading_trivia_pieces<I>(self, trivia: I) -> Option<Self>
    where
        I: IntoIterator<Item = SyntaxTriviaPiece<Self::Language>>,
        I::IntoIter: ExactSizeIterator,
    {
        Self::cast(self.into_syntax().with_leading_trivia_pieces(trivia)?)
    }

    /// Return a new version of this node with the trailing trivia of its last token replaced with `trivia`.
    fn with_trailing_trivia_pieces<I>(self, trivia: I) -> Option<Self>
    where
        I: IntoIterator<Item = SyntaxTriviaPiece<Self::Language>>,
        I::IntoIter: ExactSizeIterator,
    {
        Self::cast(self.into_syntax().with_trailing_trivia_pieces(trivia)?)
    }

    /// Return a new version of this node with `trivia` prepended to the leading trivia of the first token.
    fn prepend_trivia_pieces<I>(self, trivia: I) -> Option<Self>
    where
        I: IntoIterator<Item = SyntaxTriviaPiece<Self::Language>>,
        I::IntoIter: ExactSizeIterator,
    {
        Self::cast(self.into_syntax().prepend_trivia_pieces(trivia)?)
    }

    /// Return a new version of this node with `trivia` appended to the trailing trivia of the last token.
    fn append_trivia_pieces<I>(self, trivia: I) -> Option<Self>
    where
        I: IntoIterator<Item = SyntaxTriviaPiece<Self::Language>>,
        I::IntoIter: ExactSizeIterator,
    {
        Self::cast(self.into_syntax().append_trivia_pieces(trivia)?)
    }

    /// Returns a new version of this node with *all* trivia stripped.
    fn trim_comments_and_trivia(self) -> Option<Self> {
        Self::cast(
            self.into_syntax()
                .with_leading_trivia_pieces([])?
                .with_trailing_trivia_pieces([])?,
        )
    }

    /// Return a new version of this node without leading and trailing newlines and whitespaces.
    fn trim_trivia(self) -> Option<Self> {
        Self::cast(
            self.into_syntax()
                .trim_leading_trivia()?
                .trim_trailing_trivia()?,
        )
    }

    /// Return a new version of this node without leading newlines and whitespaces.
    fn trim_leading_trivia(self) -> Option<Self> {
        Self::cast(self.into_syntax().trim_leading_trivia()?)
    }

    /// Return a new version of this node without trailing newlines and whitespaces.
    fn trim_trailing_trivia(self) -> Option<Self> {
        Self::cast(self.into_syntax().trim_trailing_trivia()?)
    }
}

/// An AstNode that supports dynamic ordering of the fields it contains uses a
/// `slot_map` to map the _declared_ order of fields to the _concrete_ order
/// as parsed from the source content. Implementing this trait lets consumers
///
pub trait AstNodeSlotMap<const N: usize> {
    /// Return the internal slot_map that was built when constructed from the
    /// underlying [SyntaxNode].
    fn slot_map(&self) -> &[u8; N];

    /// Invert and sort the `slot_map` for the [AstNode] to return a mapping of
    /// _concrete_ field ordering from the source to the _declared_ ordering of
    /// the [AstNode].
    ///
    /// Note that the _entire_ slot map is inverted and returned, including
    /// both the ordered and the unordered fields. Ordered fields will have
    /// their slot positions fixed in both the original and the inverted slot
    /// maps, since they can't be moved. Ordered fields also act as boundary
    /// points for unordered fields, meaning the concrete order will never
    /// allow the concrete slot of an unordered field to appear on the opposite
    /// side of an ordered field, even if the field is empty, and the ordered
    /// fields will _always_ have the same slot in both maps.
    ///
    /// Example: Given a grammar like:
    ///   MultiplyVectorsNode =
    ///     (Color
    ///     || Number
    ///     || String)
    ///     'x'
    ///     (Color
    ///     || Number
    ///     || String)
    /// There are two sets of unordered fields here (the groups combined with
    /// `||` operators). Each contains three fields, and then there is a single
    /// ordered field between them, the `x` token. This Node declares a
    /// `slot_map` with 7 indices. The first three can be mapped in any order,
    /// and the last three can be mapped in any order, but the `x` token will
    /// _always_ occupy the fourth slot (zero-based index 3).
    ///
    /// Now, given an input like `10 "hello" #fff x "bye" #000 20`, the
    /// constructed [AstNode]'s slot_map would look like
    /// `[2, 0, 1, 3, 6, 4, 5]`. The first `Color` field, declared as index 0,
    /// appears at the 2nd index in the concrete source, so the value at index
    /// 0 is 2, and so on for the rest of the fields.
    ///
    /// The inversion of this slot map, then, is `[1, 2, 0, 3, 5, 6, 4]`. To
    /// compare these, think: the value 0 in the original `slot_map` appeared
    /// at index 1, so index 0 in the inverted map has the _value_ 1, then
    /// apply that for of the slots. As you can see `3` is still in the same
    /// position, because it is an ordered field.
    ///
    /// ## Optional Fields
    ///
    /// It's also possible for unordered fields to be _optional_, meaning they
    /// are not present in the concrete source. In this case, the sentinel
    /// value of `255` ([`std::u8::MAX`]) is placed in the slot map. When
    /// inverting the map, if a slot index cannot be found in the map, it is
    /// preserved as the same sentinel value in the inverted map.
    ///
    /// Using the same grammar as before, the input `10 x #000` is also valid,
    /// but is missing many of the optional fields. The `slot_map` for this
    /// node would include sentinel values for all of the missing fields, like:
    /// `[255, 0, 255, 3, 4, 255, 255]`. Inverting this map would then yield:
    /// `[1, 255, 255, 3, 4, 255, 255]`. Each declared slot is still
    /// represented in the inverted map, but only the fields that exist in the
    /// concrete source have usable values.
    fn concrete_order_slot_map(&self) -> [u8; N] {
        let mut inverted = [u8::MAX; N];
        for (declared_slot, concrete_slot) in self.slot_map().iter().enumerate() {
            if *concrete_slot != u8::MAX {
                inverted[*concrete_slot as usize] = declared_slot as u8;
            }
        }

        inverted
    }
}

pub trait SyntaxNodeCast<L: Language> {
    /// Tries to cast the current syntax node to specified AST node.
    ///
    /// # Returns
    ///
    /// [None] if the current node is of a different kind. [Some] otherwise.
    fn cast<T: AstNode<Language = L>>(self) -> Option<T>;
}

impl<L: Language> SyntaxNodeCast<L> for SyntaxNode<L> {
    fn cast<T: AstNode<Language = L>>(self) -> Option<T> {
        T::cast(self)
    }
}

/// List of homogenous nodes
pub trait AstNodeList {
    type Language: Language;
    type Node: AstNode<Language = Self::Language>;

    /// Returns the underlying syntax list
    fn syntax_list(&self) -> &SyntaxList<Self::Language>;

    /// Returns the underlying syntax list
    fn into_syntax_list(self) -> SyntaxList<Self::Language>;

    fn iter(&self) -> AstNodeListIterator<Self::Language, Self::Node> {
        AstNodeListIterator {
            inner: self.syntax_list().iter(),
            ph: PhantomData,
        }
    }

    #[inline]
    fn len(&self) -> usize {
        self.syntax_list().len()
    }

    /// Returns the first node from this list or None
    #[inline]
    fn first(&self) -> Option<Self::Node> {
        self.iter().next()
    }

    /// Returns the last node from this list or None
    fn last(&self) -> Option<Self::Node> {
        self.iter().last()
    }

    #[inline]
    fn is_empty(&self) -> bool {
        self.syntax_list().is_empty()
    }
}

#[derive(Debug, Clone)]
pub struct AstNodeListIterator<L, N>
where
    L: Language,
{
    inner: SyntaxSlots<L>,
    ph: PhantomData<N>,
}

impl<L: Language, N: AstNode<Language = L>> AstNodeListIterator<L, N> {
    fn slot_to_node(slot: &SyntaxSlot<L>) -> N {
        match slot {
            SyntaxSlot::Empty { .. } => panic!("Node isn't permitted to contain empty slots"),
            SyntaxSlot::Node(node) => N::unwrap_cast(node.clone()),
            SyntaxSlot::Token(token) => panic!(
                "Expected node of type `{:?}` but found token `{:?}` instead.",
                std::any::type_name::<N>(),
                token
            ),
        }
    }
}

impl<L: Language, N: AstNode<Language = L>> Iterator for AstNodeListIterator<L, N> {
    type Item = N;

    fn next(&mut self) -> Option<Self::Item> {
        Some(Self::slot_to_node(&self.inner.next()?))
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.inner.size_hint()
    }

    fn last(self) -> Option<Self::Item>
    where
        Self: Sized,
    {
        Some(Self::slot_to_node(&self.inner.last()?))
    }

    fn nth(&mut self, n: usize) -> Option<Self::Item> {
        Some(Self::slot_to_node(&self.inner.nth(n)?))
    }
}

impl<L: Language, N: AstNode<Language = L>> ExactSizeIterator for AstNodeListIterator<L, N> {}

impl<L: Language, N: AstNode<Language = L>> FusedIterator for AstNodeListIterator<L, N> {}

impl<L: Language, N: AstNode<Language = L>> DoubleEndedIterator for AstNodeListIterator<L, N> {
    fn next_back(&mut self) -> Option<Self::Item> {
        Some(Self::slot_to_node(&self.inner.next_back()?))
    }
}

#[derive(Clone, Eq, PartialEq)]
#[cfg_attr(feature = "serde", derive(Serialize))]
pub struct AstSeparatedElement<L: Language, N> {
    pub node: SyntaxResult<N>,
    pub trailing_separator: SyntaxResult<Option<SyntaxToken<L>>>,
}

impl<L: Language, N: AstNode<Language = L>> AstSeparatedElement<L, N> {
    pub fn node(&self) -> SyntaxResult<&N> {
        match &self.node {
            Ok(node) => Ok(node),
            Err(err) => Err(*err),
        }
    }

    pub fn into_node(self) -> SyntaxResult<N> {
        self.node
    }

    pub fn trailing_separator(&self) -> SyntaxResult<Option<&SyntaxToken<L>>> {
        match &self.trailing_separator {
            Ok(Some(sep)) => Ok(Some(sep)),
            Ok(_) => Ok(None),
            Err(err) => Err(*err),
        }
    }

    pub fn into_trailing_separator(self) -> SyntaxResult<Option<SyntaxToken<L>>> {
        self.trailing_separator
    }
}

impl<L: Language, N: Debug> Debug for AstSeparatedElement<L, N> {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match &self.node {
            Ok(node) => N::fmt(node, f)?,
            Err(_) => f.write_str("missing element")?,
        };
        match &self.trailing_separator {
            Ok(Some(separator)) => {
                f.write_str(",\n")?;
                Debug::fmt(&separator, f)
            }
            Err(_) => f.write_str(",\nmissing separator"),
            Ok(None) => Ok(()),
        }
    }
}

/// List of nodes where every two nodes are separated by a token.
/// For example, the elements of an array where every two elements are separated by a comma token.
/// The list expects that the underlying syntax node has a slot for every node and separator
/// even if they are missing from the source code. For example, a list for `a b` where the `,` separator
/// is missing contains the slots `Node(a), Empty, Node(b)`. This also applies for missing nodes:
/// the list for `, b,` must have the slots `Empty, Token(,), Node(b), Token(,)`.
pub trait AstSeparatedList {
    type Language: Language;
    type Node: AstNode<Language = Self::Language>;

    /// Returns the underlying syntax list
    fn syntax_list(&self) -> &SyntaxList<Self::Language>;

    /// Returns the underlying syntax list
    fn into_syntax_list(self) -> SyntaxList<Self::Language>;

    /// Returns an iterator over all nodes with their trailing separator
    fn elements(&self) -> AstSeparatedListElementsIterator<Self::Language, Self::Node> {
        AstSeparatedListElementsIterator::new(self.syntax_list())
    }

    /// Returns an iterator over all separator tokens
    fn separators(&self) -> AstSeparatorIterator<Self::Language, Self::Node> {
        AstSeparatorIterator {
            inner: self.elements(),
        }
    }

    /// Returns an iterator over all nodes
    fn iter(&self) -> AstSeparatedListNodesIterator<Self::Language, Self::Node> {
        AstSeparatedListNodesIterator {
            inner: self.elements(),
        }
    }

    /// Returns the first node
    fn first(&self) -> Option<SyntaxResult<Self::Node>> {
        self.iter().next()
    }

    /// Returns the last node
    fn last(&self) -> Option<SyntaxResult<Self::Node>> {
        self.iter().next_back()
    }

    #[inline]
    fn is_empty(&self) -> bool {
        self.len() == 0
    }

    fn len(&self) -> usize {
        self.syntax_list().len().div_ceil(2)
    }

    fn trailing_separator(&self) -> Option<SyntaxToken<Self::Language>> {
        match self.syntax_list().last()? {
            SyntaxSlot::Token(token) => Some(token),
            _ => None,
        }
    }
}

pub struct AstSeparatorIterator<L: Language, N> {
    inner: AstSeparatedListElementsIterator<L, N>,
}

impl<L, N> Iterator for AstSeparatorIterator<L, N>
where
    L: Language,
    N: AstNode<Language = L>,
{
    type Item = SyntaxResult<SyntaxToken<L>>;

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            let element = self.inner.next()?;

            match element.trailing_separator {
                Ok(Some(separator)) => return Some(Ok(separator)),
                Err(missing) => return Some(Err(missing)),
                _ => {}
            }
        }
    }
}

impl<L, N> DoubleEndedIterator for AstSeparatorIterator<L, N>
where
    L: Language,
    N: AstNode<Language = L>,
{
    fn next_back(&mut self) -> Option<Self::Item> {
        loop {
            let element = self.inner.next_back()?;

            match element.trailing_separator {
                Ok(Some(separator)) => return Some(Ok(separator)),
                Err(missing) => return Some(Err(missing)),
                _ => {}
            }
        }
    }
}

#[derive(Debug, Clone)]
pub struct AstSeparatedListElementsIterator<L: Language, N> {
    slots: SyntaxSlots<L>,
    ph: PhantomData<N>,
}

impl<L: Language, N: AstNode<Language = L>> AstSeparatedListElementsIterator<L, N> {
    fn new(list: &SyntaxList<L>) -> Self {
        Self {
            slots: list.iter(),
            ph: PhantomData,
        }
    }
}

impl<L: Language, N: AstNode<Language = L>> Iterator for AstSeparatedListElementsIterator<L, N> {
    type Item = AstSeparatedElement<L, N>;

    fn next(&mut self) -> Option<Self::Item> {
        let slot = self.slots.next()?;

        let node = match slot {
            // The node for this element is missing if the next child is a token instead of a node.
            SyntaxSlot::Token(token) => panic!(
                "Malformed list, node expected but found token {token:?} instead. You must add missing markers for missing elements."
            ),
            // Missing element
            SyntaxSlot::Empty { .. } => Err(SyntaxError::MissingRequiredChild),
            SyntaxSlot::Node(node) => Ok(N::unwrap_cast(node)),
        };

        let separator = match self.slots.next() {
            Some(SyntaxSlot::Empty { .. }) => Err(SyntaxError::MissingRequiredChild),
            Some(SyntaxSlot::Token(token)) => Ok(Some(token)),
            // End of list, no trailing separator
            None => Ok(None),
            Some(SyntaxSlot::Node(node)) => panic!(
                "Malformed separated list, separator expected but found node {node:?} instead. You must add missing markers for missing separators."
            ),
        };

        Some(AstSeparatedElement {
            node,
            trailing_separator: separator,
        })
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let len = self.slots.len();
        // Each element typically consumes 2 slots (node + separator),
        // but the last element may have only 1 slot (node without trailing separator)
        let len = len.div_ceil(2);
        (len, Some(len))
    }
}

impl<L: Language, N: AstNode<Language = L>> ExactSizeIterator
    for AstSeparatedListElementsIterator<L, N>
{
}

impl<L: Language, N: AstNode<Language = L>> FusedIterator
    for AstSeparatedListElementsIterator<L, N>
{
}

impl<L: Language, N: AstNode<Language = L>> DoubleEndedIterator
    for AstSeparatedListElementsIterator<L, N>
{
    fn next_back(&mut self) -> Option<Self::Item> {
        let first_slot = self.slots.next_back()?;

        let separator = match first_slot {
            SyntaxSlot::Node(node) => {
                // if we fallback here, it means that we are at the end of the iterator
                // which means that we don't have the optional separator and
                // we have only a node, we bail early.
                return Some(AstSeparatedElement {
                    node: Ok(N::unwrap_cast(node)),
                    trailing_separator: Ok(None),
                });
            }
            SyntaxSlot::Token(token) => Ok(Some(token)),
            SyntaxSlot::Empty { .. } => Ok(None),
        };

        let node = match self.slots.next_back() {
            None => panic!("Malformed separated list, expected a node but found none"),
            Some(SyntaxSlot::Empty { .. }) => Err(SyntaxError::MissingRequiredChild),
            Some(SyntaxSlot::Token(token)) => panic!(
                "Malformed list, node expected but found token {token:?} instead. You must add missing markers for missing elements."
            ),
            Some(SyntaxSlot::Node(node)) => Ok(N::unwrap_cast(node)),
        };

        Some(AstSeparatedElement {
            node,
            trailing_separator: separator,
        })
    }
}

#[derive(Debug, Clone)]
pub struct AstSeparatedListNodesIterator<L: Language, N> {
    inner: AstSeparatedListElementsIterator<L, N>,
}

impl<L: Language, N: AstNode<Language = L>> Iterator for AstSeparatedListNodesIterator<L, N> {
    type Item = SyntaxResult<N>;
    fn next(&mut self) -> Option<Self::Item> {
        self.inner.next().map(|element| element.node)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.inner.size_hint()
    }
}

impl<L: Language, N: AstNode<Language = L>> ExactSizeIterator
    for AstSeparatedListNodesIterator<L, N>
{
}

impl<L: Language, N: AstNode<Language = L>> FusedIterator for AstSeparatedListNodesIterator<L, N> {}

impl<L: Language, N: AstNode<Language = L>> DoubleEndedIterator
    for AstSeparatedListNodesIterator<L, N>
{
    fn next_back(&mut self) -> Option<Self::Item> {
        self.inner.next_back().map(|element| element.node)
    }
}

/// Specific result used when navigating nodes using AST APIs
pub type SyntaxResult<ResultType> = Result<ResultType, SyntaxError>;

#[derive(Debug, Eq, PartialEq, Clone, Copy)]
#[cfg_attr(feature = "serde", derive(Serialize))]
pub enum SyntaxError {
    /// Error thrown when a mandatory node is not found
    MissingRequiredChild,

    /// Error thrown when a bogus node is encountered in an unexpected position
    UnexpectedBogusNode,

    /// Error thrown when a metavariable node is found in an unexpected context
    UnexpectedMetavariable,
}

impl Display for SyntaxError {
    fn fmt(&self, fmt: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingRequiredChild => fmt.write_str("missing required child"),
            Self::UnexpectedBogusNode => fmt.write_str("unexpected bogus node"),
            Self::UnexpectedMetavariable => fmt.write_str("unexpected metavariable node"),
        }
    }
}

impl Error for SyntaxError {}

/// A "pointer" to a [`SyntaxNode`], via location in the source code.
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub struct SyntaxNodePtr<L: Language> {
    kind: L::Kind,
    range: TextRange,
}

impl<L: Language> SyntaxNodePtr<L> {
    /// Returns a [`SyntaxNodePtr`] for the node.
    pub fn new(node: &SyntaxNode<L>) -> Self {
        Self {
            kind: node.kind(),
            range: node.text_range_with_trivia(),
        }
    }

    /// Like [`Self::try_to_node`] but panics instead of returning `None` on
    /// failure.
    pub fn to_node(&self, root: &SyntaxNode<L>) -> SyntaxNode<L> {
        self.try_to_node(root)
            .unwrap_or_else(|| panic!("can't resolve {self:?} with {root:?}"))
    }

    /// "Dereferences" the pointer to get the [`SyntaxNode`] it points to.
    ///
    /// Returns `None` if the node is not found, so make sure that the `root`
    /// syntax tree is equivalent to (i.e. is build from the same text from) the
    /// tree which was originally used to get this [`SyntaxNodePtr`].
    ///
    /// Also returns `None` if `root` is not actually a root (i.e. it has a
    /// parent).
    ///
    /// For non-empty ranges, the complexity is linear in the depth of the tree
    /// and logarithmic in tree width. Empty ranges may require a linear scan
    /// because multiple slots can occupy the same source boundary.
    pub fn try_to_node(&self, root: &SyntaxNode<L>) -> Option<SyntaxNode<L>> {
        if root.parent().is_some() {
            return None;
        }
        let node = root.descendant_at_range_with_kind(self.range, self.kind);

        if node.is_some() || !self.range.is_empty() {
            node
        } else {
            root.pruned_descendents(|it| it.text_range_with_trivia().contains_range(self.range))
                .find(|it| it.text_range_with_trivia() == self.range && it.kind() == self.kind)
        }
    }

    /// Like [Self::as_node_near], but returns the node directly.
    ///
    /// ## Panics
    ///
    /// Panics if the pointer doesn't resolve in the tree of `node`, which is
    /// when [Self::as_node_near] returns `None`.
    pub fn unwrap_node_near(&self, node: &SyntaxNode<L>) -> SyntaxNode<L> {
        self.as_node_near(node)
            .unwrap_or_else(|| panic!("can't resolve {self:?} near {node:?}"))
    }

    /// Returns the same node as [Self::try_to_node] called with the root of
    /// `node`'s tree, but starts the search at the closest ancestor of `node`
    /// (`node` included) whose range strictly contains the pointer's range.
    ///
    /// Only the nodes below that ancestor are created, so this is cheaper
    /// than [Self::try_to_node] when `node` is close to the pointed-to node,
    /// such as a sibling or a parent. `node` must belong to a tree equivalent
    /// to the one the pointer was created from.
    ///
    /// Pointers with an empty range are resolved from the root, because
    /// several nodes can share an empty range at a boundary.
    pub fn as_node_near(&self, node: &SyntaxNode<L>) -> Option<SyntaxNode<L>> {
        if self.range.is_empty() {
            return self.try_to_node(&node.tree_top());
        }

        // Every node whose range contains a non-empty range lies on the path
        // from the root to that range, so the search can start at any of
        // them. A strict container cannot be the match itself, and neither can
        // any of its ancestors, so no earlier match on the path is skipped.
        let mut start = node.clone();
        loop {
            let range = start.text_range_with_trivia();
            if range != self.range && range.contains_range(self.range) {
                break;
            }
            match start.parent() {
                Some(parent) => start = parent,
                None => break,
            }
        }
        start.descendant_at_range_with_kind(self.range, self.kind)
    }

    /// Casts this to an [`AstPtr`] to the given node type if possible.
    pub fn cast<N: AstNode<Language = L>>(self) -> Option<AstPtr<N>> {
        if !N::can_cast(self.kind) {
            return None;
        }
        Some(AstPtr { raw: self })
    }

    /// Returns the kind of the syntax node this points to.
    pub fn kind(&self) -> L::Kind {
        self.kind
    }

    /// Returns the range of the syntax node this points to.
    pub fn text_range(&self) -> TextRange {
        self.range
    }
}

/// Like [`SyntaxNodePtr`], but remembers the type of node.
pub struct AstPtr<N: AstNode> {
    raw: SyntaxNodePtr<N::Language>,
}

impl<N: AstNode> AstPtr<N> {
    /// Returns an [`AstPtr`] for the node.
    pub fn new(node: &N) -> Self {
        Self {
            raw: SyntaxNodePtr::new(node.syntax()),
        }
    }

    /// Like `Self::try_to_node` but panics on failure.
    pub fn to_node(&self, root: &SyntaxNode<N::Language>) -> N {
        self.try_to_node(root)
            .unwrap_or_else(|| panic!("can't resolve {self:?} with {root:?}"))
    }

    /// Given the root node containing the node `n` that `self` is a pointer to,
    /// returns `n` if possible. See [`SyntaxNodePtr::try_to_node`].
    pub fn try_to_node(&self, root: &SyntaxNode<N::Language>) -> Option<N> {
        N::cast(self.raw.try_to_node(root)?)
    }

    /// Returns the underlying [`SyntaxNodePtr`].
    pub fn syntax_node_ptr(&self) -> SyntaxNodePtr<N::Language> {
        self.raw
    }

    /// Casts this to an [`AstPtr`] to the given node type if possible.
    pub fn cast<U: AstNode<Language = N::Language>>(self) -> Option<AstPtr<U>> {
        if !U::can_cast(self.raw.kind) {
            return None;
        }
        Some(AstPtr { raw: self.raw })
    }
}

impl<N: AstNode> fmt::Debug for AstPtr<N> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AstPtr").field("raw", &self.raw).finish()
    }
}

impl<N: AstNode> Clone for AstPtr<N> {
    fn clone(&self) -> Self {
        Self { raw: self.raw }
    }
}

impl<N: AstNode> PartialEq for AstPtr<N> {
    fn eq(&self, other: &Self) -> bool {
        self.raw == other.raw
    }
}

impl<N: AstNode> Eq for AstPtr<N> {}

impl<N: AstNode> Hash for AstPtr<N>
where
    <N::Language as Language>::Kind: std::hash::Hash,
{
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.raw.hash(state)
    }
}

impl<N: AstNode> From<AstPtr<N>> for SyntaxNodePtr<N::Language> {
    fn from(ptr: AstPtr<N>) -> Self {
        ptr.raw
    }
}

pub mod support {
    use super::{AstNode, SyntaxNode, SyntaxToken};

    use super::{Language, SyntaxError, SyntaxResult};
    use crate::SyntaxElementChildren;
    use crate::syntax::SyntaxSlot;
    use std::fmt::{Debug, Formatter};

    pub fn node<L: Language, N: AstNode<Language = L>>(
        parent: &SyntaxNode<L>,
        slot_index: usize,
    ) -> Option<N> {
        match parent.slot(slot_index)? {
            SyntaxSlot::Empty { .. } => None,
            SyntaxSlot::Node(node) => Some(N::unwrap_cast(node)),
            SyntaxSlot::Token(token) => {
                panic!("expected a node in the slot {slot_index} but found token {token:?}")
            }
        }
    }

    pub fn required_node<L: Language, N: AstNode<Language = L>>(
        parent: &SyntaxNode<L>,
        slot_index: usize,
    ) -> SyntaxResult<N> {
        self::node(parent, slot_index).ok_or(SyntaxError::MissingRequiredChild)
    }

    pub fn elements<L: Language>(parent: &SyntaxNode<L>) -> SyntaxElementChildren<L> {
        parent.children_with_tokens()
    }

    pub fn list<L: Language, N: AstNode<Language = L>>(
        parent: &SyntaxNode<L>,
        slot_index: usize,
    ) -> N {
        required_node(parent, slot_index)
            .unwrap_or_else(|_| panic!("expected a list in slot {slot_index} of {parent:?}"))
    }

    pub fn token<L: Language>(parent: &SyntaxNode<L>, slot_index: usize) -> Option<SyntaxToken<L>> {
        match parent.slot(slot_index)? {
            SyntaxSlot::Empty { .. } => None,
            SyntaxSlot::Token(token) => Some(token),
            SyntaxSlot::Node(node) => {
                panic!("expected a token in the slot {slot_index} but found node {node:?}")
            }
        }
    }

    pub fn required_token<L: Language>(
        parent: &SyntaxNode<L>,
        slot_index: usize,
    ) -> SyntaxResult<SyntaxToken<L>> {
        token(parent, slot_index).ok_or(SyntaxError::MissingRequiredChild)
    }

    /// Describes how [debug_any_node] prints the nodes of a language.
    ///
    /// The shape of a kind is a line of [Self::SHAPES]. Its first character
    /// tells what the node is, and the name of its AST node follows:
    ///
    /// - `n`: a node whose children are named after the comma-separated
    ///   fields that follow the name, in slot order. A field that starts with
    ///   `?` is optional.
    /// - `l`: a list of nodes.
    /// - `s`: a list of nodes separated by tokens.
    /// - `b`: a bogus node.
    pub trait DebugNodeShapes: Sized + 'static {
        type Language: Language;

        /// The shapes of all the kinds, one per line.
        const SHAPES: &'static str;

        /// Returns the offset in [Self::SHAPES] of the shape of `kind`, or
        /// [u32::MAX] if the kind has no shape.
        fn shape_offset(kind: <Self::Language as Language>::Kind) -> u32;

        /// Calls `f` with the number of nodes of the given raw kind that are
        /// being printed on the current thread.
        fn with_depth<R>(raw_kind: usize, f: impl FnOnce(&std::cell::Cell<u8>) -> R) -> R;

        /// Prints a node whose kind has no shape.
        fn debug_unshaped(
            node: &SyntaxNode<Self::Language>,
            f: &mut Formatter<'_>,
        ) -> std::fmt::Result;
    }

    /// Prints `node` the way the AST node of its kind is printed.
    ///
    /// A node is printed as a struct whose fields are the children in its
    /// slots: a child node is printed recursively, a token with its own
    /// [Debug] implementation, and a missing child as `missing (required)` or
    /// `missing (optional)`. The children are omitted when 16 nodes of the
    /// same kind are already being printed.
    pub fn debug_any_node<P: DebugNodeShapes>(
        node: &SyntaxNode<P::Language>,
        f: &mut Formatter<'_>,
    ) -> std::fmt::Result {
        let kind = node.kind();
        let offset = P::shape_offset(kind);
        let Some(shape) = P::SHAPES
            .get(offset as usize..)
            .and_then(|shapes| shapes.lines().next())
            .filter(|_| offset != u32::MAX)
        else {
            return P::debug_unshaped(node, f);
        };
        let (tag, shape) = shape.split_at(1);
        let mut fields = shape.split(',');
        let name = fields.next().unwrap_or_default();
        match tag {
            "n" if fields.clone().next().is_none() => f.debug_struct(name).finish(),
            "n" => P::with_depth(usize::from(crate::SyntaxKind::to_raw(&kind).0), |depth| {
                let current_depth = depth.get();
                let result = if current_depth < 16 {
                    depth.set(current_depth + 1);
                    let mut debug = f.debug_struct(name);
                    for (slot_index, field) in fields.enumerate() {
                        let is_optional = field.starts_with('?');
                        debug.field(
                            field.trim_start_matches('?'),
                            &DebugSlot::<P> {
                                slot: node.slot(slot_index),
                                is_optional,
                            },
                        );
                    }
                    debug.finish()
                } else {
                    f.debug_struct(name).finish()
                };
                depth.set(current_depth);
                result
            }),
            "l" => {
                f.write_str(name)?;
                f.write_str(" ")?;
                f.debug_list()
                    .entries(super::AstNodeListIterator::<P::Language, DebugAnyNode<P>> {
                        inner: node.clone().into_list().iter(),
                        ph: std::marker::PhantomData,
                    })
                    .finish()
            }
            "s" => {
                f.write_str(name)?;
                f.write_str(" ")?;
                f.debug_list()
                    .entries(super::AstSeparatedListElementsIterator::<
                        P::Language,
                        DebugAnyNode<P>,
                    >::new(&node.clone().into_list()))
                    .finish()
            }
            _ => f
                .debug_struct(name)
                .field("items", &DebugChildren::<P>(node.children_with_tokens()))
                .finish(),
        }
    }

    /// A node of any kind, printed by [debug_any_node].
    struct DebugAnyNode<P: DebugNodeShapes>(SyntaxNode<P::Language>);

    impl<P: DebugNodeShapes> Clone for DebugAnyNode<P> {
        fn clone(&self) -> Self {
            Self(self.0.clone())
        }
    }

    impl<P: DebugNodeShapes> AstNode for DebugAnyNode<P> {
        type Language = P::Language;

        // The nodes are only printed, never matched by their kind.
        const KIND_SET: super::SyntaxKindSet<P::Language> =
            super::SyntaxKindSet::from_raw(crate::RawSyntaxKind(0));

        fn can_cast(_: <P::Language as Language>::Kind) -> bool {
            true
        }

        fn cast(syntax: SyntaxNode<P::Language>) -> Option<Self> {
            Some(Self(syntax))
        }

        fn syntax(&self) -> &SyntaxNode<P::Language> {
            &self.0
        }

        fn into_syntax(self) -> SyntaxNode<P::Language> {
            self.0
        }
    }

    impl<P: DebugNodeShapes> Debug for DebugAnyNode<P> {
        fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
            debug_any_node::<P>(&self.0, f)
        }
    }

    struct DebugSlot<P: DebugNodeShapes> {
        slot: Option<SyntaxSlot<P::Language>>,
        is_optional: bool,
    }

    impl<P: DebugNodeShapes> Debug for DebugSlot<P> {
        fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
            match &self.slot {
                Some(SyntaxSlot::Node(node)) => debug_any_node::<P>(node, f),
                Some(SyntaxSlot::Token(token)) => Debug::fmt(token, f),
                Some(SyntaxSlot::Empty { .. }) | None if self.is_optional => {
                    f.write_str("missing (optional)")
                }
                Some(SyntaxSlot::Empty { .. }) | None => f.write_str("missing (required)"),
            }
        }
    }

    /// The children of a bogus node.
    struct DebugChildren<P: DebugNodeShapes>(SyntaxElementChildren<P::Language>);

    impl<P: DebugNodeShapes> Debug for DebugChildren<P> {
        fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
            f.debug_list()
                .entries(self.0.clone().map(DebugElement::<P>))
                .finish()
        }
    }

    struct DebugElement<P: DebugNodeShapes>(crate::SyntaxElement<P::Language>);

    impl<P: DebugNodeShapes> Debug for DebugElement<P> {
        fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
            match &self.0 {
                crate::SyntaxElement::Node(node) => debug_any_node::<P>(node, f),
                crate::SyntaxElement::Token(token) => Debug::fmt(token, f),
            }
        }
    }

    /// New-type wrapper to flatten the debug output of syntax result fields when printing [AstNode]s.
    /// Omits the [Ok] if the node is present and prints `missing (required)` if the child is missing
    pub struct DebugSyntaxResult<N>(pub SyntaxResult<N>);

    impl<N: Debug> Debug for DebugSyntaxResult<N> {
        fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
            match &self.0 {
                Ok(node) => std::fmt::Debug::fmt(node, f),
                Err(SyntaxError::MissingRequiredChild) => f.write_str("missing (required)"),
                Err(SyntaxError::UnexpectedBogusNode) => f.write_str("bogus node"),
                Err(SyntaxError::UnexpectedMetavariable) => f.write_str("metavariable"),
            }
        }
    }

    /// New-type wrapper to flatten the debug output of optional children when printing [AstNode]s.
    /// Omits the [Some] if the node is present and prints `missing (optional)` if the child is missing
    pub struct DebugOptionalElement<N>(pub Option<N>);

    impl<N: Debug> Debug for DebugOptionalElement<N> {
        fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
            match &self.0 {
                Some(node) => std::fmt::Debug::fmt(node, f),
                None => f.write_str("missing (optional)"),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::green::GreenElement;
    use crate::raw_language::{
        LiteralExpression, RawLanguage, RawLanguageKind, RawSyntaxTreeBuilder,
        SeparatedExpressionList,
    };
    use crate::{
        AstNode, AstPtr, AstSeparatedElement, AstSeparatedList, GreenNode, GreenToken,
        RawSyntaxKind, SyntaxKind, SyntaxNode, SyntaxResult, TextRange,
    };
    use std::marker::PhantomData;

    use super::{SyntaxKindSet, SyntaxNodePtr};

    /// Creates a ast separated list over a sequence of numbers separated by ",".
    /// The elements are pairs of: (value, separator).
    fn build_list<'a>(
        elements: impl IntoIterator<Item = (Option<i32>, Option<&'a str>)>,
    ) -> SeparatedExpressionList {
        let mut builder = RawSyntaxTreeBuilder::new();

        builder.start_node(RawLanguageKind::SEPARATED_EXPRESSION_LIST);

        for (node, separator) in elements {
            if let Some(node) = node {
                builder.start_node(RawLanguageKind::LITERAL_EXPRESSION);
                builder.token(RawLanguageKind::NUMBER_TOKEN, node.to_string().as_str());
                builder.finish_node();
            }

            if let Some(separator) = separator {
                builder.token(RawLanguageKind::COMMA_TOKEN, separator);
            }
        }

        builder.finish_node();

        let node = builder.finish();

        SeparatedExpressionList::new(node.into_list())
    }

    type MappedElement = Vec<(Option<f64>, Option<String>)>;

    fn map_elements<'a>(
        actual: impl DoubleEndedIterator<Item = AstSeparatedElement<RawLanguage, LiteralExpression>>,
        expected: impl IntoIterator<Item = (Option<f64>, Option<&'a str>)>,
        revert: bool,
    ) -> (MappedElement, MappedElement) {
        let actual: Vec<_> = if revert {
            actual.rev().collect()
        } else {
            actual.collect()
        };
        let actual = actual
            .into_iter()
            .map(|element| {
                (
                    element
                        .node
                        .ok()
                        .map(|n| n.to_trimmed_string().parse::<f64>().unwrap()),
                    element
                        .trailing_separator
                        .ok()
                        .flatten()
                        .map(|separator| separator.text().to_string()),
                )
            })
            .collect::<Vec<_>>();

        let expected = expected
            .into_iter()
            .map(|(value, separator)| (value, separator.map(|sep| sep.to_string())))
            .collect::<Vec<_>>();

        (actual, expected)
    }

    fn assert_elements<'a>(
        actual: impl DoubleEndedIterator<Item = AstSeparatedElement<RawLanguage, LiteralExpression>>,
        expected: impl IntoIterator<Item = (Option<f64>, Option<&'a str>)>,
    ) {
        let (actual, expected) = map_elements(actual, expected, false);

        assert_eq!(actual, expected);
    }

    fn assert_rev_elements<'a>(
        actual: impl DoubleEndedIterator<Item = AstSeparatedElement<RawLanguage, LiteralExpression>>,
        expected: impl IntoIterator<Item = (Option<f64>, Option<&'a str>)>,
    ) {
        let (actual, expected) = map_elements(actual, expected, true);

        assert_eq!(actual, expected);
    }

    fn assert_nodes(
        actual: impl Iterator<Item = SyntaxResult<LiteralExpression>>,
        expected: impl IntoIterator<Item = f64>,
    ) {
        assert_eq!(
            actual
                .map(|literal| literal.unwrap().to_trimmed_string().parse::<f64>().unwrap())
                .collect::<Vec<_>>(),
            expected.into_iter().collect::<Vec<_>>()
        );
    }

    #[test]
    fn empty() {
        let list = build_list(vec![]);

        assert_eq!(list.len(), 0);
        assert!(list.is_empty());
        assert_eq!(list.separators().count(), 0);

        assert_nodes(list.iter(), vec![]);
        assert_elements(list.elements(), vec![]);
        assert_rev_elements(list.elements(), vec![]);
        assert_eq!(list.trailing_separator(), None);
    }

    #[test]
    fn separated_list() {
        let list = build_list(vec![
            (Some(1), Some(",")),
            (Some(2), Some(",")),
            (Some(3), Some(",")),
            (Some(4), None),
        ]);

        assert_eq!(list.len(), 4);
        assert!(!list.is_empty());
        assert_eq!(list.separators().count(), 3);

        assert_nodes(list.iter(), vec![1., 2., 3., 4.]);
        assert_elements(
            list.elements(),
            vec![
                (Some(1.), Some(",")),
                (Some(2.), Some(",")),
                (Some(3.), Some(",")),
                (Some(4.), None),
            ],
        );
        assert_rev_elements(
            list.elements(),
            vec![
                (Some(4.), None),
                (Some(3.), Some(",")),
                (Some(2.), Some(",")),
                (Some(1.), Some(",")),
            ],
        );
        assert_eq!(list.trailing_separator(), None);
    }

    #[test]
    fn double_iterator_meet_at_middle() {
        let list = build_list(vec![
            (Some(1), Some(",")),
            (Some(2), Some(",")),
            (Some(3), Some(",")),
            (Some(4), None),
        ]);

        let mut iter = list.elements();

        let element = iter.next().unwrap();
        assert_eq!(element.node().unwrap().to_trimmed_string(), "1");
        let element = iter.next_back().unwrap();
        assert_eq!(element.node().unwrap().to_trimmed_string(), "4");

        let element = iter.next().unwrap();
        assert_eq!(element.node().unwrap().to_trimmed_string(), "2");
        let element = iter.next_back().unwrap();
        assert_eq!(element.node().unwrap().to_trimmed_string(), "3");

        assert!(iter.next().is_none());
        assert!(iter.next_back().is_none());
    }

    #[test]
    fn separated_with_trailing() {
        // list(1, 2, 3, 4,)
        let list = build_list(vec![
            (Some(1), Some(",")),
            (Some(2), Some(",")),
            (Some(3), Some(",")),
            (Some(4), Some(",")),
        ]);

        assert_eq!(list.len(), 4);
        assert!(!list.is_empty());
        assert_nodes(list.iter(), vec![1., 2., 3., 4.]);
        assert_eq!(list.separators().count(), 4);

        assert_elements(
            list.elements(),
            vec![
                (Some(1.), Some(",")),
                (Some(2.), Some(",")),
                (Some(3.), Some(",")),
                (Some(4.), Some(",")),
            ],
        );
        assert_rev_elements(
            list.elements(),
            vec![
                (Some(4.), Some(",")),
                (Some(3.), Some(",")),
                (Some(2.), Some(",")),
                (Some(1.), Some(",")),
            ],
        );
        assert!(list.trailing_separator().is_some());
    }

    #[test]
    fn separated_with_two_successive_separators() {
        // list([1,,])
        let list = build_list(vec![(Some(1), Some(",")), (None, Some(","))]);

        assert_eq!(list.len(), 2);
        assert!(!list.is_empty());
        assert_eq!(list.separators().count(), 2);

        assert_elements(
            list.elements(),
            vec![(Some(1.), Some(",")), (None, Some(","))],
        );

        assert_rev_elements(
            list.elements(),
            vec![(None, Some(",")), (Some(1.), Some(","))],
        );
    }

    #[test]
    fn separated_with_leading_separator() {
        // list([,3])
        let list = build_list(vec![(None, Some(",")), (Some(3), None)]);

        assert_eq!(list.len(), 2);
        assert!(!list.is_empty());
        assert_eq!(list.separators().count(), 1);

        assert_elements(
            list.elements(),
            vec![
                // missing first element
                (None, Some(",")),
                (Some(3.), None),
            ],
        );

        assert_rev_elements(
            list.elements(),
            vec![
                // missing first element
                (Some(3.), None),
                (None, Some(",")),
            ],
        );
    }

    #[test]
    fn separated_with_two_successive_nodes() {
        // list([1 2,])
        let list = build_list(vec![(Some(1), None), (Some(2), Some(","))]);

        assert_eq!(list.len(), 2);
        assert!(!list.is_empty());
        assert_eq!(list.separators().count(), 2);

        assert_elements(
            list.elements(),
            vec![(Some(1.), None), (Some(2.), Some(","))],
        );

        assert_rev_elements(
            list.elements(),
            vec![(Some(2.), Some(",")), (Some(1.), None)],
        );
    }

    #[test]
    fn ok_typed_parent_navigation() {
        use crate::ast::SyntaxNodeCast;
        use crate::raw_language::{RawLanguage, RawLanguageKind, RawSyntaxTreeBuilder};
        use crate::*;

        // This test creates the following tree
        // Root
        //     Condition
        //         Let
        // then selects the CONDITION node, cast it,
        // then navigate upwards to its parent.
        // All casts are fake and implemented below

        let tree = RawSyntaxTreeBuilder::wrap_with_node(RawLanguageKind::ROOT, |builder| {
            builder.start_node(RawLanguageKind::CONDITION);
            builder.token(RawLanguageKind::LET_TOKEN, "let");
            builder.finish_node();
        });
        let typed = tree.first_child().unwrap().cast::<RawRoot>().unwrap();
        let _ = typed.parent::<RawRoot>().unwrap();

        #[derive(Clone)]
        struct RawRoot(SyntaxNode<RawLanguage>);
        impl AstNode for RawRoot {
            type Language = RawLanguage;

            const KIND_SET: SyntaxKindSet<Self::Language> =
                SyntaxKindSet::from_raw(RawSyntaxKind(RawLanguageKind::ROOT as u16));

            fn can_cast(_: <Self::Language as Language>::Kind) -> bool {
                todo!()
            }

            fn cast(syntax: SyntaxNode<Self::Language>) -> Option<Self>
            where
                Self: Sized,
            {
                Some(Self(syntax))
            }

            fn syntax(&self) -> &SyntaxNode<Self::Language> {
                &self.0
            }

            fn into_syntax(self) -> SyntaxNode<Self::Language> {
                todo!()
            }
        }
    }

    #[test]
    fn syntax_ptr_roundtrip() {
        // list(1, 2, 3, 4,)
        let list = build_list(vec![
            (Some(1), Some(",")),
            (Some(2), Some(",")),
            (Some(3), Some(",")),
            (Some(4), Some(",")),
        ]);

        let third = list.iter().nth(2).unwrap().unwrap();
        let third_ptr = SyntaxNodePtr::new(third.syntax());
        assert_eq!(
            *third.syntax(),
            third_ptr.to_node(list.syntax_list().node())
        );
    }

    #[test]
    fn syntax_ptr_roundtrip_nested_empty_node() {
        let tree = RawSyntaxTreeBuilder::wrap_with_node(RawLanguageKind::ROOT, |builder| {
            builder.token(RawLanguageKind::LET_TOKEN, "let");
            builder.start_node(RawLanguageKind::CONDITION);
            builder.start_node(RawLanguageKind::LITERAL_EXPRESSION);
            builder.finish_node();
            builder.finish_node();
        });
        let empty = tree.first_child().unwrap().first_child().unwrap();
        let empty_ptr = SyntaxNodePtr::new(&empty);

        assert_eq!(empty, empty_ptr.to_node(&tree));
    }

    /// Resolves `pointer` the way [SyntaxNodePtr::try_to_node] is specified:
    /// the first node with the pointer's range and kind on the path of
    /// `child_or_token_at_range` calls from the root, with a scan of the whole
    /// tree as the fallback for empty ranges.
    fn to_node_by_child_steps(
        pointer: &SyntaxNodePtr<RawLanguage>,
        root: &SyntaxNode<RawLanguage>,
    ) -> Option<SyntaxNode<RawLanguage>> {
        let matches = |node: &SyntaxNode<RawLanguage>| {
            node.text_range_with_trivia() == pointer.text_range() && node.kind() == pointer.kind()
        };
        std::iter::successors(Some(root.clone()), |node| {
            node.child_or_token_at_range(pointer.text_range())?
                .into_node()
        })
        .find(matches)
        .or_else(|| {
            pointer
                .text_range()
                .is_empty()
                .then(|| root.descendants().find(matches))
                .flatten()
        })
    }

    /// The kind, range, and slot index of the node and of each of its
    /// ancestors.
    fn node_and_ancestors(
        node: &SyntaxNode<RawLanguage>,
    ) -> Vec<(RawLanguageKind, TextRange, usize)> {
        node.ancestors()
            .map(|ancestor| {
                (
                    ancestor.kind(),
                    ancestor.text_range_with_trivia(),
                    ancestor.index(),
                )
            })
            .collect()
    }

    /// Builds a random tree of up to `depth` levels below the root. Nodes
    /// with a single child share their range with it, sometimes with the same
    /// kind, and empty tokens, empty nodes, and missing slots put several
    /// slots on the same boundary.
    fn random_tree(seed: u64, depth: u32) -> SyntaxNode<RawLanguage> {
        struct Rng(u64);
        impl Rng {
            fn below(&mut self, n: u64) -> u64 {
                self.0 = self
                    .0
                    .wrapping_mul(6_364_136_223_846_793_005)
                    .wrapping_add(1_442_695_040_888_963_407);
                (self.0 >> 33) % n
            }
        }

        fn node(rng: &mut Rng, depth: u32) -> GreenNode {
            const KINDS: [RawLanguageKind; 3] = [
                RawLanguageKind::LITERAL_EXPRESSION,
                RawLanguageKind::CONDITION,
                RawLanguageKind::BOGUS,
            ];
            let kind = KINDS[rng.below(3) as usize];
            let slots: Vec<_> = (0..rng.below(4))
                .map(|_| match rng.below(if depth == 0 { 4 } else { 7 }) {
                    0 => None,
                    1 => Some(GreenElement::Token(GreenToken::new_raw(
                        RawLanguageKind::STRING_TOKEN.to_raw(),
                        "",
                    ))),
                    2 | 3 => Some(GreenElement::Token(GreenToken::new_raw(
                        RawLanguageKind::NUMBER_TOKEN.to_raw(),
                        if rng.below(2) == 0 { "1" } else { "23" },
                    ))),
                    _ => Some(GreenElement::Node(node(rng, depth - 1))),
                })
                .collect();
            GreenNode::new(kind.to_raw(), slots)
        }

        let mut rng = Rng(seed);
        let child = node(&mut rng, depth);
        SyntaxNode::new_root(GreenNode::new(
            RawLanguageKind::ROOT.to_raw(),
            [Some(GreenElement::Node(child))],
        ))
    }

    // Skipped under Miri. Resolving a pointer for every range and kind in 300
    // random trees takes tens of minutes there.
    #[cfg_attr(miri, ignore)]
    #[test]
    fn syntax_ptr_resolves_like_child_steps_from_root() {
        let kinds = [
            RawLanguageKind::ROOT,
            RawLanguageKind::LITERAL_EXPRESSION,
            RawLanguageKind::CONDITION,
            RawLanguageKind::BOGUS,
        ];

        for seed in 0..300 {
            let root = random_tree(seed, 4);
            let nodes: Vec<_> = root.descendants().collect();
            let len = u32::from(root.text_range_with_trivia().len()) + 1;

            // Pointers to every node, and pointers with every range and kind
            // that may or may not resolve.
            let mut pointers: Vec<_> = nodes.iter().map(SyntaxNodePtr::new).collect();
            for start in 0..=len {
                for end in start..=len {
                    for kind in kinds {
                        pointers.push(SyntaxNodePtr {
                            kind,
                            range: TextRange::new(start.into(), end.into()),
                        });
                    }
                }
            }

            for pointer in &pointers {
                let expected = to_node_by_child_steps(pointer, &root);
                let expected = expected.as_ref().map(node_and_ancestors);

                let actual = pointer.try_to_node(&root);
                assert_eq!(
                    actual.as_ref().map(node_and_ancestors),
                    expected,
                    "try_to_node({pointer:?}), seed {seed}"
                );

                for near in &nodes {
                    let actual = pointer.as_node_near(near);
                    assert_eq!(
                        actual.as_ref().map(node_and_ancestors),
                        expected,
                        "as_node_near({pointer:?}, {near:?}), seed {seed}"
                    );
                }
            }

            for node in &nodes[1..] {
                assert!(pointers[0].try_to_node(node).is_none());
            }
        }
    }

    #[test]
    fn syntax_ptr_near_resolves_node_sharing_range_with_ancestor() {
        // ROOT > CONDITION > CONDITION > LITERAL_EXPRESSION > "1", all with
        // range 0..1. The pointer to the inner CONDITION resolves to the outer
        // one, as from the root, even when starting from inside it.
        let wrap = |kind: RawLanguageKind, child: GreenElement| {
            GreenElement::Node(GreenNode::new(kind.to_raw(), [Some(child)]))
        };
        let token = GreenElement::Token(GreenToken::new_raw(
            RawLanguageKind::NUMBER_TOKEN.to_raw(),
            "1",
        ));
        let literal = wrap(RawLanguageKind::LITERAL_EXPRESSION, token);
        let condition = wrap(
            RawLanguageKind::CONDITION,
            wrap(RawLanguageKind::CONDITION, literal),
        );
        let tree: SyntaxNode<RawLanguage> = SyntaxNode::new_root(GreenNode::new(
            RawLanguageKind::ROOT.to_raw(),
            [Some(condition)],
        ));
        let outer = tree.first_child().unwrap();
        let inner = outer.first_child().unwrap();
        let literal = inner.first_child().unwrap();
        let pointer = SyntaxNodePtr::new(&inner);

        assert_eq!(pointer.to_node(&tree), outer);
        assert_eq!(pointer.unwrap_node_near(&literal), outer);
        assert_eq!(pointer.unwrap_node_near(&inner), outer);
        assert_eq!(SyntaxNodePtr::new(&tree).unwrap_node_near(&literal), tree);
    }

    #[test]
    fn ast_ptr_roundtrip() {
        // list(1, 2, 3, 4,)
        let list = build_list(vec![
            (Some(1), Some(",")),
            (Some(2), Some(",")),
            (Some(3), Some(",")),
            (Some(4), Some(",")),
        ]);

        let third = list.iter().nth(2).unwrap().unwrap();
        let third_ptr = AstPtr::new(&third);
        assert_eq!(third, third_ptr.to_node(list.syntax_list().node()));
    }

    /// Reference for `SyntaxKindSet::iter_raw` that tests each of the 768 bits
    /// of the set in ascending order.
    fn iter_raw_every_bit(set: SyntaxKindSet<RawLanguage>) -> Vec<u16> {
        set.0
            .into_iter()
            .enumerate()
            .flat_map(|(index, item)| {
                let index = index as u16 * u128::BITS as u16;
                (0..u128::BITS)
                    .filter(move |bit| item & (1 << bit) != 0)
                    .map(move |bit| index + bit as u16)
            })
            .collect()
    }

    fn assert_iter_raw(set: SyntaxKindSet<RawLanguage>) {
        let actual: Vec<_> = set.iter_raw().map(|RawSyntaxKind(raw)| raw).collect();
        assert_eq!(actual, iter_raw_every_bit(set));
    }

    fn set_of(raw: &[u16]) -> SyntaxKindSet<RawLanguage> {
        raw.iter().fold(SyntaxKindSet::EMPTY, |set, &raw| {
            set.union(SyntaxKindSet::from_raw(RawSyntaxKind(raw)))
        })
    }

    #[test]
    fn syntax_kind_set_iter_raw_empty() {
        assert_eq!(SyntaxKindSet::<RawLanguage>::EMPTY.iter_raw().next(), None);
        assert_iter_raw(SyntaxKindSet::EMPTY);
    }

    #[test]
    fn syntax_kind_set_iter_raw_single_kinds() {
        for raw in [
            0, 1, 63, 64, 126, 127, 128, 129, 255, 256, 383, 384, 511, 512, 639, 640, 766, 767,
        ] {
            let set = set_of(&[raw]);
            let actual: Vec<_> = set.iter_raw().collect();
            assert_eq!(actual, [RawSyntaxKind(raw)]);
            assert_iter_raw(set);
        }
    }

    #[test]
    fn syntax_kind_set_iter_raw_word_boundaries() {
        assert_iter_raw(set_of(&[0, 127, 128, 767]));
        assert_iter_raw(set_of(&[127, 128, 255, 256, 383, 384, 511, 512, 639, 640]));
        // Empty words between and after set bits.
        assert_iter_raw(set_of(&[5, 700]));
        assert_iter_raw(set_of(&[300]));
    }

    #[test]
    fn syntax_kind_set_iter_raw_full() {
        let full = SyntaxKindSet::<RawLanguage>([u128::MAX; 6], PhantomData);
        let actual: Vec<_> = full.iter_raw().map(|RawSyntaxKind(raw)| raw).collect();
        assert_eq!(actual, (0..768).collect::<Vec<_>>());
        assert_iter_raw(full);
    }

    #[test]
    fn syntax_kind_set_iter_raw_pseudo_random() {
        // xorshift64, so the sets are the same on every run.
        let mut state = 0x9e37_79b9_7f4a_7c15_u64;
        let mut next = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        for _ in 0..1000 {
            let mut words = [0; 6];
            for word in &mut words {
                // Leaves about a third of the words empty.
                if next() % 3 != 0 {
                    *word = (u128::from(next()) << 64) | u128::from(next());
                    // Thins out some words to a few bits.
                    if next() % 2 == 0 {
                        *word &= (u128::from(next()) << 64) | u128::from(next());
                        *word &= (u128::from(next()) << 64) | u128::from(next());
                    }
                }
            }
            assert_iter_raw(SyntaxKindSet(words, PhantomData));
        }
    }

    #[test]
    fn syntax_kind_set_iter_maps_raw_kinds() {
        let set = SyntaxKindSet::<RawLanguage>::of(RawLanguageKind::CONDITION)
            .union(SyntaxKindSet::of(RawLanguageKind::ROOT))
            .union(SyntaxKindSet::of(RawLanguageKind::LITERAL_EXPRESSION));
        let kinds: Vec<_> = set.iter().collect();
        assert_eq!(
            kinds,
            [
                RawLanguageKind::ROOT,
                RawLanguageKind::LITERAL_EXPRESSION,
                RawLanguageKind::CONDITION
            ]
        );
    }
}
