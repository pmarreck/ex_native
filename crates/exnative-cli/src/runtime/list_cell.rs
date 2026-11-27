// A reference-counted list cell whose memory is recycled through a bounded
// per-thread stock. Cells are small and short lived, so reusing blocks avoids
// most allocator calls. The stock holds untyped blocks of a few size classes;
// a block freed on another thread simply joins that thread's stock, or goes
// back to the global allocator when the stock is full.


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
    let block = unsafe { std::alloc::alloc(layout) };
    if block.is_null() {
        std::alloc::handle_alloc_error(layout);
    }
    let _ = class;
    block
}

unsafe fn list_block_release(block: *mut u8, layout: std::alloc::Layout) {
    let Some(class) = list_pool_class(layout) else {
        return unsafe { std::alloc::dealloc(block, layout) };
    };
    let stocked = LIST_POOL.with(|pool| {
        let stock = &pool[class];
        if stock.count.get() >= LIST_POOL_STOCK_LIMIT {
            return false;
        }
        unsafe { block.cast::<*mut u8>().write(stock.head.get()) };
        stock.head.set(block);
        stock.count.set(stock.count.get() + 1);
        true
    });
    if !stocked {
        unsafe { std::alloc::dealloc(block, list_pool_layout(class)) };
    }
}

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

struct ListCell<T> {
    count: ExnListCount,
    value: T,
    next: Option<ListRef<T>>,
}

struct ListRef<T> {
    cell: std::ptr::NonNull<ListCell<T>>,
    // Sendable exactly when the shared pointer type of the build is.
    owner: std::marker::PhantomData<crate::ExnShared<T>>,
}

unsafe impl<T> Send for ListRef<T> where std::marker::PhantomData<crate::ExnShared<T>>: Send {}
unsafe impl<T> Sync for ListRef<T> where std::marker::PhantomData<crate::ExnShared<T>>: Sync {}

impl<T> ListRef<T> {
    fn new(value: T, next: Option<ListRef<T>>) -> Self {
        let layout = std::alloc::Layout::new::<ListCell<T>>();
        let cell = std::ptr::NonNull::new(list_block_allocate(layout).cast::<ListCell<T>>())
            .expect("allocation checked");
        unsafe {
            cell.as_ptr().write(ListCell {
                count: ExnListCount::new(),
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
    fn cell(&self) -> &ListCell<T> {
        unsafe { self.cell.as_ref() }
    }

    fn ptr_eq(&self, other: &Self) -> bool {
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
            if !unsafe { cell.as_ref() }.count.release() {
                return;
            }
            // This was the last reference. Detach the successor first so that
            // a long chain is released by this loop instead of by recursion.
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
