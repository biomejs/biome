//! Vendored and stripped down version of triomphe, with support for elements allocated in a
//! [GreenArena]: their count field holds [ARENA_TAG] and the address of the arena, and cloning or
//! dropping them counts references to the arena instead.
use crate::green::{ARENA_TAG, GreenArena, release_tagged, retain_tagged};
use std::{
    alloc::{self, Layout},
    cmp::Ordering,
    hash::{Hash, Hasher},
    marker::PhantomData,
    mem::{self, ManuallyDrop, offset_of},
    ops::Deref,
    ptr::{self, NonNull},
    slice,
    sync::atomic::{
        self,
        Ordering::{Acquire, Relaxed, Release},
    },
};

/// A soft limit on the amount of references that may be made to an `Arc`.
///
/// Going above this limit will abort your program (although not
/// necessarily) at _exactly_ `MAX_REFCOUNT + 1` references.
const MAX_REFCOUNT: usize = (isize::MAX) as usize;

/// The object allocated by an Arc<T>
#[repr(C)]
pub(crate) struct ArcInner<T: ?Sized> {
    pub(crate) count: atomic::AtomicUsize,
    pub(crate) data: T,
}

unsafe impl<T: ?Sized + Sync + Send> Send for ArcInner<T> {}
unsafe impl<T: ?Sized + Sync + Send> Sync for ArcInner<T> {}

/// An atomically reference counted shared pointer
///
/// See the documentation for [`Arc`] in the standard library. Unlike the
/// standard library `Arc`, this `Arc` does not support weak reference counting.
///
/// [`Arc`]: https://doc.rust-lang.org/stable/std/sync/struct.Arc.html
#[repr(transparent)]
pub(crate) struct Arc<T: ?Sized> {
    pub(crate) p: ptr::NonNull<ArcInner<T>>,
    pub(crate) phantom: PhantomData<T>,
}

unsafe impl<T: ?Sized + Sync + Send> Send for Arc<T> {}
unsafe impl<T: ?Sized + Sync + Send> Sync for Arc<T> {}

impl<T: ?Sized> Arc<T> {
    #[inline]
    fn inner(&self) -> &ArcInner<T> {
        // This unsafety is ok because while this arc is alive we're guaranteed
        // that the inner pointer is valid. Furthermore, we know that the
        // `ArcInner` structure itself is `Sync` because the inner data is
        // `Sync` as well, so we're ok loaning out an immutable pointer to these
        // contents.
        unsafe { &*self.ptr() }
    }

    // Non-inlined part of `drop`. Just invokes the destructor.
    #[inline(never)]
    unsafe fn drop_slow(&mut self) {
        let _ = unsafe { Box::from_raw(self.ptr()) };
    }

    /// Test pointer equality between the two Arcs, i.e. they must be the _same_
    /// allocation
    #[inline]
    pub(crate) fn ptr_eq(this: &Self, other: &Self) -> bool {
        std::ptr::addr_eq(this.ptr(), other.ptr())
    }

    pub(crate) fn ptr(&self) -> *mut ArcInner<T> {
        self.p.as_ptr()
    }
}

impl<T: ?Sized> Clone for Arc<T> {
    #[inline]
    fn clone(&self) -> Self {
        let count = self.inner().count.load(Relaxed);
        if count & ARENA_TAG != 0 {
            // SAFETY: `count` is the count field of this live element.
            unsafe { retain_tagged(count) };
            return Self {
                p: self.p,
                phantom: PhantomData,
            };
        }

        // Using a relaxed ordering is alright here, as knowledge of the
        // original reference prevents other threads from erroneously deleting
        // the object.
        //
        // As explained in the [Boost documentation][1], Increasing the
        // reference counter can always be done with memory_order_relaxed: New
        // references to an object can only be formed from an existing
        // reference, and passing an existing reference from one thread to
        // another must already provide any required synchronization.
        //
        // [1]: (www.boost.org/doc/libs/1_55_0/doc/html/atomic/usage_examples.html)
        let old_size = self.inner().count.fetch_add(1, Relaxed);

        // However we need to guard against massive refcounts in case someone
        // is `mem::forget`ing Arcs. If we don't do this the count can overflow
        // and users will use-after free. We racily saturate to `isize::MAX` on
        // the assumption that there aren't ~2 billion threads incrementing
        // the reference count at once. This branch will never be taken in
        // any realistic program.
        //
        // We abort because such a program is incredibly degenerate, and we
        // don't care to support it.
        if old_size > MAX_REFCOUNT {
            std::process::abort();
        }

        unsafe {
            Self {
                p: ptr::NonNull::new_unchecked(self.ptr()),
                phantom: PhantomData,
            }
        }
    }
}

impl<T: ?Sized> Deref for Arc<T> {
    type Target = T;

    #[inline]
    fn deref(&self) -> &T {
        &self.inner().data
    }
}

impl<T: ?Sized> Drop for Arc<T> {
    #[inline]
    fn drop(&mut self) {
        let count = self.inner().count.load(Relaxed);
        if count & ARENA_TAG != 0 {
            // SAFETY: `count` is the count field of this live element, whose handle is dropped.
            unsafe { release_tagged(count) };
            return;
        }

        // Because `fetch_sub` is already atomic, we do not need to synchronize
        // with other threads unless we are going to delete the object.
        if self.inner().count.fetch_sub(1, Release) != 1 {
            return;
        }

        // FIXME(bholley): Use the updated comment when [2] is merged.
        //
        // This load is needed to prevent reordering of use of the data and
        // deletion of the data.  Because it is marked `Release`, the decreasing
        // of the reference count synchronizes with this `Acquire` load. This
        // means that use of the data happens before decreasing the reference
        // count, which happens before this load, which happens before the
        // deletion of the data.
        //
        // As explained in the [Boost documentation][1],
        //
        // > It is important to enforce any possible access to the object in one
        // > thread (through an existing reference) to *happen before* deleting
        // > the object in a different thread. This is achieved by a "release"
        // > operation after dropping a reference (any access to the object
        // > through this reference must obviously happened before), and an
        // > "acquire" operation before deleting the object.
        //
        // [1]: (www.boost.org/doc/libs/1_55_0/doc/html/atomic/usage_examples.html)
        // [2]: https://github.com/rust-lang/rust/pull/41714
        self.inner().count.load(Acquire);

        unsafe {
            self.drop_slow();
        }
    }
}

impl<T: ?Sized + PartialEq> PartialEq for Arc<T> {
    fn eq(&self, other: &Self) -> bool {
        Self::ptr_eq(self, other) || *(*self) == *(*other)
    }
}

impl<T: ?Sized + PartialOrd> PartialOrd for Arc<T> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        (**self).partial_cmp(&**other)
    }

    fn lt(&self, other: &Self) -> bool {
        *(*self) < *(*other)
    }

    fn le(&self, other: &Self) -> bool {
        *(*self) <= *(*other)
    }

    fn gt(&self, other: &Self) -> bool {
        *(*self) > *(*other)
    }

    fn ge(&self, other: &Self) -> bool {
        *(*self) >= *(*other)
    }
}

impl<T: ?Sized + Ord> Ord for Arc<T> {
    fn cmp(&self, other: &Self) -> Ordering {
        (**self).cmp(&**other)
    }
}

impl<T: ?Sized + Eq> Eq for Arc<T> {}

impl<T: ?Sized + Hash> Hash for Arc<T> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        (**self).hash(state)
    }
}

#[derive(Debug, Eq, PartialEq, Hash, PartialOrd)]
#[repr(C)]
pub(crate) struct HeaderSlice<H, T: ?Sized> {
    pub(crate) header: H,
    length: usize,
    slice: T,
}

impl<H, T> HeaderSlice<H, [T]> {
    pub(crate) fn slice(&self) -> &[T] {
        &self.slice
    }

    /// Returns the number of items
    pub(crate) fn len(&self) -> usize {
        self.length
    }
}

/// A "thin" `Arc` containing dynamically sized data
///
/// This is functionally equivalent to `Arc<(H, [T])>`
///
/// When you create an `Arc` containing a dynamically sized type
/// like `HeaderSlice<H, [T]>`, the `Arc` is represented on the stack
/// as a "fat pointer", where the length of the slice is stored
/// alongside the `Arc`'s pointer. In some situations you may wish to
/// have a thin pointer instead, perhaps for FFI compatibility
/// or space efficiency.
///
/// Note that we use `[T; 0]` in order to have the right alignment for `T`.
///
/// `ThinArc` solves this by storing the length in the allocation itself,
/// via `HeaderSlice`.
#[repr(transparent)]
pub(crate) struct ThinArc<H, T> {
    ptr: ptr::NonNull<ArcInner<HeaderSlice<H, [T; 0]>>>,
    phantom: PhantomData<(H, T)>,
}

unsafe impl<H: Sync + Send, T: Sync + Send> Send for ThinArc<H, T> {}
unsafe impl<H: Sync + Send, T: Sync + Send> Sync for ThinArc<H, T> {}

// Synthesize a fat pointer from a thin pointer.
fn thin_to_thick<H, T>(
    thin: *mut ArcInner<HeaderSlice<H, [T; 0]>>,
) -> *mut ArcInner<HeaderSlice<H, [T]>> {
    let len = unsafe { (*thin).data.length };
    let fake_slice: *mut [T] = ptr::slice_from_raw_parts_mut(thin as *mut T, len);
    // Transplants metadata.
    fake_slice as *mut ArcInner<HeaderSlice<H, [T]>>
}

impl<H, T> ThinArc<H, T> {
    /// Temporarily converts |self| into a bonafide Arc and exposes it to the
    /// provided callback. The refcount is not modified.
    #[inline]
    pub(crate) fn with_arc<F, U>(&self, f: F) -> U
    where
        F: FnOnce(&Arc<HeaderSlice<H, [T]>>) -> U,
    {
        // Synthesize transient Arc, which never touches the refcount of the ArcInner.
        let transient = unsafe {
            ManuallyDrop::new(Arc {
                p: ptr::NonNull::new_unchecked(thin_to_thick(self.ptr.as_ptr())),
                phantom: PhantomData,
            })
        };

        // Expose the transient Arc to the callback, which may clone it if it wants.
        // Forward the result.
        f(&transient)
    }

    /// Returns a handle to this allocation that doesn't own a reference.
    #[inline]
    pub(crate) fn borrow_arc(&self) -> ThinArcBorrow<'_, H, T> {
        ThinArcBorrow {
            ptr: self.ptr,
            phantom: PhantomData,
        }
    }

    /// Returns the count field of the element: its reference count, or [ARENA_TAG] and the
    /// address of its arena.
    #[inline]
    pub(crate) fn count_field(&self) -> usize {
        // SAFETY: the handle keeps the element alive.
        unsafe { (*self.ptr.as_ptr()).count.load(Relaxed) }
    }

    /// Converts the `ThinArc` into a pointer to its allocation. The reference
    /// count isn't modified, so the reference leaks unless the pointer is
    /// passed to [Self::from_raw].
    #[inline]
    pub(crate) fn into_raw(self) -> NonNull<()> {
        let ptr = self.ptr.cast();
        mem::forget(self);
        ptr
    }

    /// Reconstructs the `ThinArc` from a pointer returned by [Self::into_raw].
    ///
    /// # Safety
    ///
    /// `ptr` must come from [Self::into_raw] of a `ThinArc<H, T>`, and each
    /// call to [Self::into_raw] allows a single call to this function.
    #[inline]
    pub(crate) unsafe fn from_raw(ptr: NonNull<()>) -> Self {
        Self {
            ptr: ptr.cast(),
            phantom: PhantomData,
        }
    }

    /// Allocates a `ThinArc` for `num_items` items, in `arena` if there is one
    /// and on its own otherwise, and writes its count field and length. The
    /// header and the items are left uninitialized.
    ///
    /// # Safety
    ///
    /// As [GreenArena::alloc], if there is an arena.
    #[inline]
    unsafe fn allocate(
        num_items: usize,
        arena: Option<&GreenArena>,
    ) -> ptr::NonNull<ArcInner<HeaderSlice<H, [T; 0]>>> {
        assert_ne!(mem::size_of::<T>(), 0, "Need to think about ZST");

        // Offset of the start of the slice in the allocation.
        let inner_to_data_offset = offset_of!(ArcInner<HeaderSlice<H, [T; 0]>>, data);
        let data_to_slice_offset = offset_of!(HeaderSlice<H, [T; 0]>, slice);
        let slice_offset = inner_to_data_offset + data_to_slice_offset;

        // Compute the size of the real payload.
        let slice_size = mem::size_of::<T>()
            .checked_mul(num_items)
            .expect("size overflows");
        let usable_size = slice_offset
            .checked_add(slice_size)
            .expect("size overflows");

        // Round up size to alignment.
        let align = mem::align_of::<ArcInner<HeaderSlice<H, [T; 0]>>>();
        let size = usable_size.wrapping_add(align - 1) & !(align - 1);
        assert!(size >= usable_size, "size overflows");
        let layout = Layout::from_size_align(size, align).expect("invalid layout");

        unsafe {
            let (buffer, count) = match arena {
                // SAFETY: the caller upholds the requirements of the arena.
                Some(arena) => (arena.alloc(layout).as_ptr(), arena.tag()),
                None => (alloc::alloc(layout), 1),
            };

            if buffer.is_null() {
                alloc::handle_alloc_error(layout);
            }

            let ptr = buffer as *mut ArcInner<HeaderSlice<H, [T; 0]>>;
            debug_assert_eq!(
                ptr::addr_of_mut!((*ptr).data.slice) as usize - buffer as usize,
                slice_offset
            );
            ptr::write(
                ptr::addr_of_mut!((*ptr).count),
                atomic::AtomicUsize::new(count),
            );
            ptr::write(ptr::addr_of_mut!((*ptr).data.length), num_items);
            ptr::NonNull::new_unchecked(ptr)
        }
    }

    /// Creates a `ThinArc` whose slice holds `map(header, item)` for each item
    /// of `items`, in order. It's allocated in `arena` if there is one.
    ///
    /// `map` can update the header from each item, for example to sum lengths.
    /// The header is stored after the last item has been mapped.
    ///
    /// # Panics
    ///
    /// Panics if `items` yields more or fewer items than its `len()`. On any
    /// panic, including one from `map` or the iterator, the items already written
    /// are leaked, and so is the allocation if it isn't in an arena.
    ///
    /// # Safety
    ///
    /// As [GreenArena::alloc], if there is an arena.
    #[inline]
    pub(crate) unsafe fn from_header_and_iter_with_in<I, F>(
        mut header: H,
        mut items: I,
        mut map: F,
        arena: Option<&GreenArena>,
    ) -> Self
    where
        I: ExactSizeIterator,
        F: FnMut(&mut H, I::Item) -> T,
    {
        let num_items = items.len();
        // SAFETY: the caller upholds the requirements of the arena.
        let ptr = unsafe { Self::allocate(num_items, arena) };

        unsafe {
            let ptr = ptr.as_ptr();
            let mut current = ptr::addr_of_mut!((*ptr).data.slice) as *mut T;
            for _ in 0..num_items {
                let item = items
                    .next()
                    .expect("ExactSizeIterator over-reported length");
                ptr::write(current, map(&mut header, item));
                current = current.add(1);
            }
            assert!(
                items.next().is_none(),
                "ExactSizeIterator under-reported length"
            );
            ptr::write(ptr::addr_of_mut!((*ptr).data.header), header);
        }

        Self {
            ptr,
            phantom: PhantomData,
        }
    }

    /// Creates a `ThinArc` whose slice is a copy of `items`. It's allocated in
    /// `arena` if there is one.
    ///
    /// # Safety
    ///
    /// As [GreenArena::alloc], if there is an arena.
    #[inline]
    pub(crate) unsafe fn from_header_and_slice_in(
        header: H,
        items: &[T],
        arena: Option<&GreenArena>,
    ) -> Self
    where
        T: Copy,
    {
        // SAFETY: the caller upholds the requirements of the arena.
        let ptr = unsafe { Self::allocate(items.len(), arena) };

        unsafe {
            let ptr = ptr.as_ptr();
            ptr::write(ptr::addr_of_mut!((*ptr).data.header), header);
            ptr::copy_nonoverlapping(
                items.as_ptr(),
                ptr::addr_of_mut!((*ptr).data.slice) as *mut T,
                items.len(),
            );
        }

        Self {
            ptr,
            phantom: PhantomData,
        }
    }
}

impl<H, T> Deref for ThinArc<H, T> {
    type Target = HeaderSlice<H, [T]>;

    #[inline]
    fn deref(&self) -> &Self::Target {
        unsafe { &(*thin_to_thick(self.ptr.as_ptr())).data }
    }
}

impl<H, T> Clone for ThinArc<H, T> {
    #[inline]
    fn clone(&self) -> Self {
        Self::with_arc(self, |a| Arc::into_thin(a.clone()))
    }
}

impl<H, T> Drop for ThinArc<H, T> {
    #[inline]
    fn drop(&mut self) {
        let _ = Arc::from_thin(Self {
            ptr: self.ptr,
            phantom: PhantomData,
        });
    }
}

/// A [ThinArc] borrowed for `'a`.
///
/// Stands in for a `&'a ThinArc<H, T>` and is `Copy` like one. A copy is
/// another borrow of the same allocation, not a new owner: it leaves the
/// reference count alone and can't outlive `'a`. [Self::to_owned] returns an
/// owned `ThinArc`.
///
/// A `&HeaderSlice<H, [T; 0]>` can't replace it. A reference only grants
/// access to the bytes of the type it points to, which leaves out the items
/// after the header and the reference count before it. Reading the items or
/// creating a new `ThinArc` through such a reference is undefined behavior.
pub(crate) struct ThinArcBorrow<'a, H, T> {
    ptr: ptr::NonNull<ArcInner<HeaderSlice<H, [T; 0]>>>,
    phantom: PhantomData<&'a ThinArc<H, T>>,
}

// SAFETY: A `ThinArcBorrow` gives the same access as a `&ThinArc`.
unsafe impl<H: Sync + Send, T: Sync + Send> Send for ThinArcBorrow<'_, H, T> {}
// SAFETY: See `Send`.
unsafe impl<H: Sync + Send, T: Sync + Send> Sync for ThinArcBorrow<'_, H, T> {}

impl<H, T> Clone for ThinArcBorrow<'_, H, T> {
    #[inline]
    fn clone(&self) -> Self {
        *self
    }
}

impl<H, T> Copy for ThinArcBorrow<'_, H, T> {}

impl<'a, H, T> ThinArcBorrow<'a, H, T> {
    #[inline]
    pub(crate) fn header(self) -> &'a H {
        // SAFETY: The borrowed `ThinArc` keeps the allocation alive for `'a`.
        unsafe { &(*self.ptr.as_ptr()).data.header }
    }

    #[inline]
    pub(crate) fn slice(self) -> &'a [T] {
        // SAFETY: The borrowed `ThinArc` keeps the allocation alive for `'a`,
        // and `length` initialized items follow the header.
        unsafe {
            let inner = self.ptr.as_ptr();
            let items = ptr::addr_of!((*inner).data.slice).cast::<T>();
            slice::from_raw_parts(items, (*inner).data.length)
        }
    }

    /// Returns a new `ThinArc` to the allocation, incrementing its reference
    /// count.
    #[inline]
    pub(crate) fn to_owned(self) -> ThinArc<H, T> {
        // The transient `ThinArc` is never dropped, so it doesn't release the
        // reference of the borrowed `ThinArc`.
        let transient = ManuallyDrop::new(ThinArc {
            ptr: self.ptr,
            phantom: PhantomData,
        });
        ThinArc::clone(&transient)
    }

    /// Returns the pointer to the allocation: the same pointer that
    /// [ThinArc::into_raw] returns for the borrowed `ThinArc`.
    #[inline]
    pub(crate) fn as_ptr(self) -> NonNull<()> {
        self.ptr.cast()
    }

    /// Creates a borrow from a pointer returned by [Self::as_ptr] or
    /// [ThinArc::into_raw].
    ///
    /// # Safety
    ///
    /// `ptr` must point to the allocation of a `ThinArc<H, T>`. The borrow
    /// doesn't own a reference, so the caller must keep the allocation alive
    /// for `'a`. Nothing may access the allocation exclusively during `'a`,
    /// because the borrow hands out shared references to the header and the
    /// items for that long.
    #[inline]
    pub(crate) unsafe fn from_ptr(ptr: NonNull<()>) -> Self {
        Self {
            ptr: ptr.cast(),
            phantom: PhantomData,
        }
    }
}

impl<H, T> Arc<HeaderSlice<H, [T]>> {
    /// Converts an `Arc` into a `ThinArc`. This consumes the `Arc`, so the refcount
    /// is not modified.
    #[inline]
    pub(crate) fn into_thin(a: Self) -> ThinArc<H, T> {
        assert_eq!(
            a.length,
            a.slice.len(),
            "Length needs to be correct for ThinArc to work"
        );
        let fat_ptr: *mut ArcInner<HeaderSlice<H, [T]>> = a.ptr();
        mem::forget(a);
        let thin_ptr = fat_ptr as *mut [usize] as *mut usize;
        ThinArc {
            ptr: unsafe {
                ptr::NonNull::new_unchecked(thin_ptr as *mut ArcInner<HeaderSlice<H, [T; 0]>>)
            },
            phantom: PhantomData,
        }
    }

    /// Converts a `ThinArc` into an `Arc`. This consumes the `ThinArc`, so the refcount
    /// is not modified.
    #[inline]
    pub(crate) fn from_thin(a: ThinArc<H, T>) -> Self {
        let ptr = thin_to_thick(a.ptr.as_ptr());
        mem::forget(a);
        unsafe {
            Self {
                p: ptr::NonNull::new_unchecked(ptr),
                phantom: PhantomData,
            }
        }
    }
}

impl<H: PartialEq, T: PartialEq> PartialEq for ThinArc<H, T> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        **self == **other
    }
}

impl<H: Eq, T: Eq> Eq for ThinArc<H, T> {}

impl<H: Hash, T: Hash> Hash for ThinArc<H, T> {
    fn hash<HSR: Hasher>(&self, state: &mut HSR) {
        (**self).hash(state)
    }
}

#[cfg(test)]
mod tests {
    use super::{ThinArc, ThinArcBorrow};

    impl<H, T> ThinArc<H, T> {
        fn from_header_and_iter_with<I, F>(header: H, items: I, map: F) -> Self
        where
            I: ExactSizeIterator,
            F: FnMut(&mut H, I::Item) -> T,
        {
            // SAFETY: there's no arena.
            unsafe { Self::from_header_and_iter_with_in(header, items, map, None) }
        }

        fn from_header_and_slice(header: H, items: &[T]) -> Self
        where
            T: Copy,
        {
            // SAFETY: there's no arena.
            unsafe { Self::from_header_and_slice_in(header, items, None) }
        }
    }

    #[test]
    fn from_header_and_slice_copies_items() {
        let arc = ThinArc::from_header_and_slice(7u16, b"hello");
        assert_eq!(arc.header, 7);
        assert_eq!(arc.len(), 5);
        assert_eq!(arc.slice(), b"hello");

        let empty = ThinArc::<u16, u8>::from_header_and_slice(1, &[]);
        assert_eq!(empty.header, 1);
        assert_eq!(empty.len(), 0);
        assert!(empty.slice().is_empty());
    }

    #[test]
    fn from_header_and_iter_with_updates_header_in_order() {
        let arc =
            ThinArc::from_header_and_iter_with(0u32, [1u32, 2, 3].into_iter(), |sum, item| {
                let offset = *sum;
                *sum += item;
                offset
            });
        assert_eq!(arc.header, 6);
        assert_eq!(arc.slice(), &[0, 1, 3]);

        let empty =
            ThinArc::from_header_and_iter_with(5u32, std::iter::empty::<u32>(), |_, item| item);
        assert_eq!(empty.header, 5);
        assert!(empty.slice().is_empty());
    }

    #[test]
    fn thin_arc_from_borrow_outlives_the_borrowed_thin_arc() {
        let arc = ThinArc::from_header_and_slice(7u16, b"hello");
        let borrow = arc.borrow_arc();
        assert_eq!(*borrow.header(), 7);
        assert_eq!(borrow.slice(), b"hello");

        let owned = borrow.to_owned();
        drop(arc);
        assert_eq!(owned.header, 7);
        assert_eq!(owned.slice(), b"hello");
    }

    #[test]
    fn raw_pointer_round_trip_keeps_the_reference() {
        let arc = ThinArc::from_header_and_slice(7u16, b"hello");
        let clone = arc.clone();
        let ptr = arc.into_raw();
        assert_eq!(clone.borrow_arc().as_ptr(), ptr);

        // SAFETY: `clone` keeps the allocation alive while `borrow` is used.
        let borrow = unsafe { ThinArcBorrow::<u16, u8>::from_ptr(ptr) };
        assert_eq!(*borrow.header(), 7);
        assert_eq!(borrow.slice(), b"hello");

        // SAFETY: `ptr` comes from `into_raw`, and it is reclaimed once.
        let restored = unsafe { ThinArc::<u16, u8>::from_raw(ptr) };
        drop(clone);
        assert_eq!(restored.header, 7);
        assert_eq!(restored.slice(), b"hello");
    }

    /// An iterator whose `len()` claims more items than it yields.
    struct OverReported;

    impl Iterator for OverReported {
        type Item = u32;

        fn next(&mut self) -> Option<u32> {
            None
        }

        fn size_hint(&self) -> (usize, Option<usize>) {
            (2, Some(2))
        }
    }

    impl ExactSizeIterator for OverReported {}

    // Skipped under Miri. The test passes there, but Miri's leak check then
    // fails the whole run. `from_header_and_iter_with` panics before the
    // header is written, so the allocation cannot be dropped as a `ThinArc`
    // and is leaked on purpose (see its `# Panics` section).
    #[cfg_attr(miri, ignore)]
    #[test]
    #[should_panic(expected = "ExactSizeIterator over-reported length")]
    fn from_header_and_iter_with_panics_on_missing_items() {
        ThinArc::from_header_and_iter_with((), OverReported, |_, item| item);
    }

    /// An iterator whose `len()` claims fewer items than it yields.
    struct UnderReported(u32);

    impl Iterator for UnderReported {
        type Item = u32;

        fn next(&mut self) -> Option<u32> {
            self.0 += 1;
            (self.0 <= 2).then_some(self.0)
        }

        fn size_hint(&self) -> (usize, Option<usize>) {
            (1, Some(1))
        }
    }

    impl ExactSizeIterator for UnderReported {}

    // Skipped under Miri. The test passes there, but Miri's leak check then
    // fails the whole run. `from_header_and_iter_with` panics before the
    // header is written, so the allocation cannot be dropped as a `ThinArc`
    // and is leaked on purpose (see its `# Panics` section).
    #[cfg_attr(miri, ignore)]
    #[test]
    #[should_panic(expected = "ExactSizeIterator under-reported length")]
    fn from_header_and_iter_with_panics_on_extra_items() {
        ThinArc::from_header_and_iter_with((), UnderReported(0), |_, item| item);
    }
}
