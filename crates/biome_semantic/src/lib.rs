//! Infrastructure shared by semantic models.
//!
//! A [`Table`] creates identifiers branded by both the semantic model and the
//! kind of row. The brands prevent identifiers from different models or row
//! kinds from being mixed while keeping each identifier a compact row index.
//!
//! [`PrepareAnalyzedModel`] binds stored semantics to one analyzed syntax tree.
//! [`EmbeddedSemanticModel`] describes how code outside an embedded snippet
//! resolves and uses names from that snippet.

#![deny(clippy::use_self)]

use biome_rowan::TextRange;
use std::any::type_name;
use std::cmp::Ordering;
use std::fmt;
use std::hash::{Hash, Hasher};
use std::marker::PhantomData;
use std::ops::{Deref, DerefMut, Index, IndexMut};
use std::slice;

/// Builds the view of a semantic model available while analyzing one tree.
///
/// `Input` carries the proof and context needed to identify the tree. Returning
/// `None` means the stored model does not describe that input.
pub trait PrepareAnalyzedModel<Input> {
    type AnalyzedModel;

    fn prepare_analyzed_model(&self, input: Input) -> Option<Self::AnalyzedModel>;
}

/// A binding written in the syntax tree of the selected snippet.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Binding<'a> {
    name: &'a str,
    range: TextRange,
}

impl<'a> Binding<'a> {
    /// Creates a binding from its source spelling and snippet-local range.
    pub fn new(name: &'a str, range: TextRange) -> Self {
        Self { name, range }
    }

    /// Returns the source spelling of the binding.
    pub fn name(self) -> &'a str {
        self.name
    }

    /// Returns the range of the binding in the selected snippet.
    pub fn range(self) -> TextRange {
        self.range
    }
}

/// The kind of external use queried for a binding name.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BindingUsageKind {
    Any,
    Value,
    Type,
}

/// How code outside a snippet uses one of its bindings.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct BindingUsage {
    any: bool,
    read: bool,
    write: bool,
    writes_known: bool,
    value: bool,
    ty: bool,
}

impl BindingUsage {
    /// Creates empty usage for which every write is known.
    pub fn new_known() -> Self {
        Self {
            writes_known: true,
            ..Self::default()
        }
    }

    /// Creates name-only usage that cannot distinguish reads from writes.
    pub fn from_name_uses(value: bool, ty: bool) -> Self {
        let mut usage = Self::default();
        if value || ty {
            usage.mark_read();
        }
        if value {
            usage.mark_value();
        }
        if ty {
            usage.mark_type();
        }
        usage
    }

    pub fn mark_read(&mut self) {
        self.any = true;
        self.read = true;
    }

    pub fn mark_write(&mut self) {
        self.any = true;
        self.write = true;
    }

    pub fn mark_value(&mut self) {
        self.any = true;
        self.value = true;
    }

    pub fn mark_type(&mut self) {
        self.any = true;
        self.ty = true;
    }

    /// Adds name-only evidence collected outside the native semantic model.
    ///
    /// A matching name proves a use but does not prove that every write is
    /// known. An absent matching name leaves the native write certainty intact.
    pub fn merge_name_usage(&mut self, usage: Self) {
        self.any |= usage.any;
        self.read |= usage.read;
        self.write |= usage.write;
        self.value |= usage.value;
        self.ty |= usage.ty;
        if usage.any && !usage.writes_known {
            self.writes_known = false;
        }
    }

    pub fn any(self) -> bool {
        self.any
    }

    pub fn is_read(self) -> bool {
        self.read
    }

    pub fn is_written(self) -> bool {
        self.write
    }

    pub fn writes_are_known(self) -> bool {
        self.writes_known
    }

    pub fn is_used_as_value(self) -> bool {
        self.value
    }

    pub fn is_used_as_type(self) -> bool {
        self.ty
    }
}

/// Answers binding questions using the framework model of one selected snippet.
pub trait EmbeddedSemanticModel {
    /// Returns whether the native model knows that the reference at `range` is
    /// unresolved. `None` means the model has no answer for that reference.
    fn is_known_unresolved_reference(&self, range: TextRange) -> Option<bool>;

    /// Returns whether the selected snippet's framework scope declares `name`
    /// or may declare it because the scope is incomplete.
    fn contains_binding(&self, name: &str) -> bool;

    /// Returns how code outside the selected snippet uses `binding`.
    ///
    /// `None` means the native model cannot enumerate every relevant use.
    fn binding_usage(&self, binding: Binding<'_>) -> Option<BindingUsage>;

    /// Returns whether code outside the selected snippet uses `name` in the
    /// requested way.
    fn is_binding_used(&self, name: &str, kind: BindingUsageKind) -> bool;
}

/// Identifies one row kind in one semantic model.
///
/// `Model` and `Kind` are type-level brands. An identifier can only index a
/// [`Table`] with the same brands.
pub struct Id<Model, Kind> {
    index: u32,
    marker: PhantomData<fn() -> (Model, Kind)>,
}

impl<Model, Kind> Id<Model, Kind> {
    fn from_index(index: usize) -> Self {
        Self {
            index: u32::try_from(index).expect("semantic row index exceeds u32::MAX"),
            marker: PhantomData,
        }
    }

    /// Returns the row index represented by this identifier.
    pub fn index(self) -> usize {
        self.index as usize
    }
}

impl<Model, Kind> Clone for Id<Model, Kind> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<Model, Kind> Copy for Id<Model, Kind> {}

impl<Model, Kind> fmt::Debug for Id<Model, Kind> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let kind = type_name::<Kind>().rsplit("::").next().unwrap_or("Row");
        f.debug_tuple(&format!("{kind}Id"))
            .field(&self.index)
            .finish()
    }
}

impl<Model, Kind> PartialEq for Id<Model, Kind> {
    fn eq(&self, other: &Self) -> bool {
        self.index == other.index
    }
}

impl<Model, Kind> Eq for Id<Model, Kind> {}

impl<Model, Kind> PartialOrd for Id<Model, Kind> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl<Model, Kind> Ord for Id<Model, Kind> {
    fn cmp(&self, other: &Self) -> Ordering {
        self.index.cmp(&other.index)
    }
}

impl<Model, Kind> Hash for Id<Model, Kind> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.index.hash(state);
    }
}

/// Stores one kind of semantic-model row and creates its identifiers.
///
/// Identifiers remain valid while rows keep their positions. Reordering or
/// removing rows through the mutable slice interface changes what existing
/// identifiers address.
///
/// ```compile_fail
/// use biome_semantic::Table;
///
/// enum Astro {}
/// enum Vue {}
/// enum Symbol {}
///
/// let mut astro = Table::<Astro, Symbol, _>::default();
/// let vue = Table::<Vue, Symbol, _>::default();
/// let astro_symbol = astro.push("symbol");
/// let _ = vue[astro_symbol];
/// ```
pub struct Table<Model, Kind, Row> {
    rows: Vec<Row>,
    marker: PhantomData<fn() -> (Model, Kind)>,
}

impl<Model, Kind, Row> Table<Model, Kind, Row> {
    /// Appends `row` and returns the identifier that addresses it.
    pub fn push(&mut self, row: Row) -> Id<Model, Kind> {
        let id = self.next_id();
        self.rows.push(row);
        id
    }

    /// Returns the identifier that the next call to [`Self::push`] returns.
    ///
    /// This supports rows that refer to their own identifier or participate in
    /// a cycle with another table. The corresponding row must be pushed before
    /// any other row is added to this table.
    pub fn next_id(&self) -> Id<Model, Kind> {
        Id::from_index(self.rows.len())
    }

    /// Returns the identifier of the row at `index`.
    ///
    /// # Panics
    ///
    /// Panics if `index` is outside the table.
    pub fn id(&self, index: usize) -> Id<Model, Kind> {
        assert!(
            index < self.rows.len(),
            "row index {index} does not address a table with {} rows",
            self.rows.len()
        );
        Id::from_index(index)
    }

    /// Returns the identifiers of all rows in order.
    pub fn ids(&self) -> impl DoubleEndedIterator<Item = Id<Model, Kind>> + ExactSizeIterator + '_ {
        (0..self.rows.len()).map(Id::from_index)
    }

    /// Returns every row together with its identifier.
    pub fn iter_enumerated(
        &self,
    ) -> impl DoubleEndedIterator<Item = (Id<Model, Kind>, &Row)> + ExactSizeIterator + '_ {
        self.ids().zip(self.rows.iter())
    }
}

impl<Model, Kind, Row> Default for Table<Model, Kind, Row> {
    fn default() -> Self {
        Self {
            rows: Vec::new(),
            marker: PhantomData,
        }
    }
}

impl<Model, Kind, Row: fmt::Debug> fmt::Debug for Table<Model, Kind, Row> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.rows.fmt(f)
    }
}

impl<Model, Kind, Row: PartialEq> PartialEq for Table<Model, Kind, Row> {
    fn eq(&self, other: &Self) -> bool {
        self.rows == other.rows
    }
}

impl<Model, Kind, Row: Eq> Eq for Table<Model, Kind, Row> {}

impl<Model, Kind, Row> Deref for Table<Model, Kind, Row> {
    type Target = [Row];

    fn deref(&self) -> &Self::Target {
        &self.rows
    }
}

impl<Model, Kind, Row> DerefMut for Table<Model, Kind, Row> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.rows
    }
}

impl<Model, Kind, Row> Index<Id<Model, Kind>> for Table<Model, Kind, Row> {
    type Output = Row;

    fn index(&self, id: Id<Model, Kind>) -> &Self::Output {
        debug_assert!(
            id.index() < self.rows.len(),
            "{id:?} does not address a table with {} rows",
            self.rows.len()
        );
        &self.rows[id.index()]
    }
}

impl<Model, Kind, Row> IndexMut<Id<Model, Kind>> for Table<Model, Kind, Row> {
    fn index_mut(&mut self, id: Id<Model, Kind>) -> &mut Self::Output {
        debug_assert!(
            id.index() < self.rows.len(),
            "{id:?} does not address a table with {} rows",
            self.rows.len()
        );
        &mut self.rows[id.index()]
    }
}

impl<Model, Kind, Row> Index<usize> for Table<Model, Kind, Row> {
    type Output = Row;

    fn index(&self, index: usize) -> &Self::Output {
        &self.rows[index]
    }
}

impl<Model, Kind, Row> IndexMut<usize> for Table<Model, Kind, Row> {
    fn index_mut(&mut self, index: usize) -> &mut Self::Output {
        &mut self.rows[index]
    }
}

impl<'a, Model, Kind, Row> IntoIterator for &'a Table<Model, Kind, Row> {
    type Item = &'a Row;
    type IntoIter = slice::Iter<'a, Row>;

    fn into_iter(self) -> Self::IntoIter {
        self.rows.iter()
    }
}

impl<'a, Model, Kind, Row> IntoIterator for &'a mut Table<Model, Kind, Row> {
    type Item = &'a mut Row;
    type IntoIter = slice::IterMut<'a, Row>;

    fn into_iter(self) -> Self::IntoIter {
        self.rows.iter_mut()
    }
}

#[cfg(test)]
mod tests {
    use super::{Id, Table};
    use std::mem::size_of;

    enum Model {}
    enum Row {}

    #[test]
    fn id_is_one_row_index() {
        assert_eq!(size_of::<Id<Model, Row>>(), size_of::<u32>());
    }

    #[test]
    fn push_returns_the_id_of_the_new_row() {
        let mut table = Table::<Model, Row, &str>::default();
        let first = table.push("first");
        let second = table.push("second");

        table[second] = "updated";

        assert_eq!(table[first], "first");
        assert_eq!(table[second], "updated");
        assert_eq!(table.ids().collect::<Vec<_>>(), [first, second]);
    }

    #[test]
    fn next_id_matches_the_next_pushed_row() {
        let mut table = Table::<Model, Row, &str>::default();
        let expected = table.next_id();
        let actual = table.push("row");

        assert_eq!(actual, expected);
        assert_eq!(format!("{actual:?}"), "RowId(0)");
    }

    #[test]
    fn name_usage_only_changes_write_certainty_when_a_name_is_used() {
        let mut usage = super::BindingUsage::new_known();
        usage.mark_read();
        usage.mark_value();
        usage.merge_name_usage(super::BindingUsage::from_name_uses(false, false));
        assert!(usage.writes_are_known());

        usage.merge_name_usage(super::BindingUsage::from_name_uses(true, false));
        assert!(!usage.writes_are_known());
        assert!(usage.any());
        assert!(usage.is_read());
        assert!(usage.is_used_as_value());
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "RowId(1) does not address a table with 1 rows")]
    fn out_of_bounds_id_reports_the_id_in_debug_builds() {
        let mut table = Table::<Model, Row, &str>::default();
        table.push("only");
        let out_of_bounds = table.next_id();

        let _ = table[out_of_bounds];
    }
}
