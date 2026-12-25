// The list cell has two interchangeable implementations behind the same
// ListCell and ListRef types, selected by the `safe-list-cell` Cargo feature of
// the generated program (off by default). Generated programs are never
// dependencies, so a feature that picks one of two implementations is fine.
//
// * Default: a pooled, hand-counted cell (module `pooled`). It uses unsafe, and
//   each unsafe block states its invariant.
// * `safe-list-cell`: an ExnShared of a cell (module `shared`), safe Rust only.
//
// The safe implementation was written first and measured against the pooled one
// with the same compiler build on one pinned core, at commit 7d1d62e
// (nightly-2026-11-15, musl, mimalloc fast profile):
//   Lists row (cons, map, sum over 600k cells per round):
//     safe 71 to 79 ms, pooled 35 ms, so pooled is about 2.2 times faster;
//   ListOps row: safe 65 ms, pooled 52 ms, about 1.25 times faster.
// That loss is significant, so the pooled version is the default. Both are
// tested: the whole Nix suite runs once as configured and once (the
// `preferSafe-` checks) with a compiler that defaults to --prefer-safe, with
// output compared with BEAM. runtime_alternatives.rs registers the pair.

// Reference counts for the pooled cell, chosen by the emitter as ExnListCount:
// local, or atomic when shared values may cross threads.
#[allow(dead_code)]
struct ListLocalCount(std::cell::Cell<usize>);

#[allow(dead_code)]
struct ListAtomicCount(std::sync::atomic::AtomicUsize);

#[allow(dead_code)]
impl ListLocalCount {
    fn new() -> Self {
        Self(std::cell::Cell::new(1))
    }

    #[inline(always)]
    fn increment(&self) {
        let count = self.0.get() + 1;
        if count > isize::MAX as usize {
            std::process::abort();
        }
        self.0.set(count);
    }

    // Drops one reference and reports whether it was the last.
    #[inline(always)]
    fn release(&self) -> bool {
        let count = self.0.get() - 1;
        self.0.set(count);
        count == 0
    }

    #[inline(always)]
    fn unique(&self) -> bool {
        self.0.get() == 1
    }
}

#[allow(dead_code)]
impl ListAtomicCount {
    fn new() -> Self {
        Self(std::sync::atomic::AtomicUsize::new(1))
    }

    #[inline(always)]
    fn increment(&self) {
        use std::sync::atomic::Ordering::Relaxed;
        if self.0.fetch_add(1, Relaxed) > isize::MAX as usize {
            std::process::abort();
        }
    }

    #[inline(always)]
    fn release(&self) -> bool {
        use std::sync::atomic::{Ordering, fence};
        if self.0.fetch_sub(1, Ordering::Release) == 1 {
            fence(Ordering::Acquire);
            true
        } else {
            false
        }
    }

    #[inline(always)]
    fn unique(&self) -> bool {
        self.0.load(std::sync::atomic::Ordering::Acquire) == 1
    }
}


#[cfg(not(feature = "safe-list-cell"))]
mod pooled {
  // A reference-counted list cell whose memory is recycled through a bounded
  // per-thread stock. Cells are small and short lived, so reusing blocks avoids
  // most allocator calls. The stock holds untyped blocks of a few size classes;
  // a block freed on another thread simply joins that thread's stock, or goes
  // back to the global allocator when the stock is full.
  //

  const LIST_POOL_GRAIN: usize = 16;
  const LIST_POOL_CLASSES: usize = 4;
  const LIST_POOL_STOCK_LIMIT: usize = 1 << 14;

  struct ListPoolStock {
      head: std::cell::Cell<*mut u8>,
      count: std::cell::Cell<usize>,
  }

  thread_local! {
      static LIST_POOL: [ListPoolStock; LIST_POOL_CLASSES] = const {
          [const {
              ListPoolStock { head: std::cell::Cell::new(std::ptr::null_mut()), count: std::cell::Cell::new(0) }
          }; LIST_POOL_CLASSES]
      };
  }

  fn list_pool_class(layout: std::alloc::Layout) -> Option<usize> {
      (layout.size() <= LIST_POOL_GRAIN * LIST_POOL_CLASSES && layout.align() <= LIST_POOL_GRAIN)
          .then(|| (layout.size() - 1) / LIST_POOL_GRAIN)
  }

  fn list_pool_layout(class: usize) -> std::alloc::Layout {
      std::alloc::Layout::from_size_align((class + 1) * LIST_POOL_GRAIN, LIST_POOL_GRAIN).expect("pool block layout")
  }

  fn list_block_allocate(layout: std::alloc::Layout) -> *mut u8 {
      let (class, layout) = match list_pool_class(layout) {
          Some(class) => {
              let recycled = LIST_POOL.with(|pool| {
                  let stock = &pool[class];
                  let block = stock.head.get();
                  if !block.is_null() {
                      // A stocked block's first word links to the next one.
                      // SAFETY: every block on the stock was written by
                      // list_block_release with a valid link in its first word,
                      // and is at least LIST_POOL_GRAIN bytes, aligned to it.
                      stock.head.set(unsafe { block.cast::<*mut u8>().read() });
                      stock.count.set(stock.count.get() - 1);
                  }
                  block
              });
              if !recycled.is_null() {
                  return recycled;
              }
              (Some(class), list_pool_layout(class))
          }
          None => (None, layout),
      };
      // SAFETY: the layout has nonzero size (a cell has a count) and is valid.
      let block = unsafe { std::alloc::alloc(layout) };
      if block.is_null() {
          std::alloc::handle_alloc_error(layout);
      }
      let _ = class;
      block
  }

  // SAFETY contract for callers: `block` came from list_block_allocate with
  // this `layout` and is not used afterwards.
  unsafe fn list_block_release(block: *mut u8, layout: std::alloc::Layout) {
      let Some(class) = list_pool_class(layout) else {
          // SAFETY: an unpooled block was allocated with exactly this layout.
          return unsafe { std::alloc::dealloc(block, layout) };
      };
      let stocked = LIST_POOL.with(|pool| {
          let stock = &pool[class];
          if stock.count.get() >= LIST_POOL_STOCK_LIMIT {
              return false;
          }
          // SAFETY: the block is at least LIST_POOL_GRAIN bytes with that
          // alignment, so it holds a pointer, and nobody else uses it.
          unsafe { block.cast::<*mut u8>().write(stock.head.get()) };
          stock.head.set(block);
          stock.count.set(stock.count.get() + 1);
          true
      });
      if !stocked {
          // SAFETY: a pooled block was allocated with its class layout.
          unsafe { std::alloc::dealloc(block, list_pool_layout(class)) };
      }
  }

  pub(super) struct ListCell<T> {
      count: super::ExnListCount,
      pub(super) value: T,
      pub(super) next: Option<ListRef<T>>,
  }

  pub(super) struct ListRef<T> {
      cell: std::ptr::NonNull<ListCell<T>>,
      // Sendable exactly when the shared pointer type of the build is.
      owner: std::marker::PhantomData<crate::ExnShared<T>>,
  }

  // SAFETY: a ListRef owns its cell exactly as an ExnShared<T> owns its value,
  // and its count is atomic when ExnShared is Arc, so it is Send and Sync under
  // the same conditions as ExnShared<T> (carried by the PhantomData bound).
  unsafe impl<T> Send for ListRef<T> where std::marker::PhantomData<crate::ExnShared<T>>: Send {}
  unsafe impl<T> Sync for ListRef<T> where std::marker::PhantomData<crate::ExnShared<T>>: Sync {}

  impl<T> ListRef<T> {
      pub(super) fn new(value: T, next: Option<ListRef<T>>) -> Self {
          let layout = std::alloc::Layout::new::<ListCell<T>>();
          let cell = std::ptr::NonNull::new(list_block_allocate(layout).cast::<ListCell<T>>())
              .expect("allocation checked");
          // SAFETY: the block is fresh, sized and aligned for a ListCell (pool
          // grain 16 covers its alignment), and is initialized exactly once.
          unsafe {
              cell.as_ptr().write(ListCell {
                  count: super::ExnListCount::new(),
                  value,
                  next,
              });
          }
          Self {
              cell,
              owner: std::marker::PhantomData,
          }
      }

      #[inline(always)]
      pub(super) fn cell(&self) -> &ListCell<T> {
          // SAFETY: a live ListRef holds a count on the cell, so it is
          // initialized and not freed for as long as this reference lasts.
          unsafe { self.cell.as_ref() }
      }

      #[allow(dead_code)]
      pub(super) fn ptr_eq(&self, other: &Self) -> bool {
          self.cell == other.cell
      }
  }

  impl<T> Clone for ListRef<T> {
      #[inline(always)]
      fn clone(&self) -> Self {
          self.cell().count.increment();
          Self {
              cell: self.cell,
              owner: std::marker::PhantomData,
          }
      }
  }

  impl<T> Drop for ListRef<T> {
      fn drop(&mut self) {
          let mut cell = self.cell;
          loop {
              // SAFETY: this ListRef (or the forgotten one below) still owns a
              // count, so the cell is live until released here.
              if !unsafe { cell.as_ref() }.count.release() {
                  return;
              }
              // This was the last reference. Detach the successor first so that
              // a long chain is released by this loop instead of by recursion.
              // SAFETY: the count reached zero, so nothing else can reach the
              // cell; the successor is taken before the cell is dropped and its
              // block is released once, with the layout it was allocated with.
              let next = unsafe { (*cell.as_ptr()).next.take() };
              unsafe {
                  std::ptr::drop_in_place(&mut (*cell.as_ptr()).value);
                  list_block_release(cell.as_ptr().cast(), std::alloc::Layout::new::<ListCell<T>>());
              }
              match next {
                  Some(next) => {
                      cell = next.cell;
                      std::mem::forget(next);
                  }
                  None => return,
              }
          }
      }
  }

}
#[cfg(not(feature = "safe-list-cell"))]
use pooled::ListCell;
#[cfg(not(feature = "safe-list-cell"))]
use pooled::ListRef;

#[cfg(feature = "safe-list-cell")]
mod shared {
  // A reference-counted list cell. This is the safe version: each cell is an
  // ExnShared (Rc, or Arc in actor builds) of a cell holding the value and the
  // successor, so soundness and thread-safety come from the standard library and
  // the global allocator pools the small blocks.
  //
  pub(super) struct ListCell<T> {
      pub(super) value: T,
      pub(super) next: Option<ListRef<T>>,
  }

  pub(super) struct ListRef<T>(crate::ExnShared<ListCell<T>>);

  impl<T> ListRef<T> {
      pub(super) fn new(value: T, next: Option<ListRef<T>>) -> Self {
          Self(crate::ExnShared::new(ListCell { value, next }))
      }

      #[inline(always)]
      pub(super) fn cell(&self) -> &ListCell<T> {
          &self.0
      }

      #[allow(dead_code)]
      pub(super) fn ptr_eq(&self, other: &Self) -> bool {
          crate::ExnShared::ptr_eq(&self.0, &other.0)
      }
  }

  impl<T> Clone for ListRef<T> {
      #[inline(always)]
      fn clone(&self) -> Self {
          Self(self.0.clone())
      }
  }

  impl<T> Drop for ListCell<T> {
      fn drop(&mut self) {
          // Release a long chain with a loop instead of recursion: take each
          // successor that this was the last owner of and let it drop with an
          // empty tail.
          let mut next = self.next.take();
          while let Some(mut cell) = next {
              next = crate::ExnShared::get_mut(&mut cell.0).and_then(|owned| owned.next.take());
          }
      }
  }

}
#[cfg(feature = "safe-list-cell")]
use shared::ListCell;
#[cfg(feature = "safe-list-cell")]
use shared::ListRef;
