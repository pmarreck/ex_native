struct ExnativeAllocator;

#[global_allocator]
static EXN_ALLOCATOR: ExnativeAllocator = ExnativeAllocator;

unsafe extern "C" {
    fn mi_malloc(size: usize) -> *mut u8;
    fn mi_zalloc(size: usize) -> *mut u8;
    fn mi_realloc(pointer: *mut u8, size: usize) -> *mut u8;
    fn mi_malloc_aligned(size: usize, alignment: usize) -> *mut u8;
    fn mi_zalloc_aligned(size: usize, alignment: usize) -> *mut u8;
    fn mi_realloc_aligned(pointer: *mut u8, size: usize, alignment: usize) -> *mut u8;
    fn mi_free(pointer: *mut u8);
}

// mimalloc's own aligned entry points fall back to plain allocation when the
// alignment is at most 16 bytes and the size is at least the alignment, which
// every layout of a nonzero-sized Rust type satisfies. Other layouts, which
// crates can construct directly, keep the aligned entry points.
const NATURAL_ALIGNMENT: usize = 16;

#[inline]
fn plain(size: usize, align: usize) -> bool {
    align <= NATURAL_ALIGNMENT && size >= align
}

// The linked mimalloc archive supplies the matching allocation and free APIs.
unsafe impl std::alloc::GlobalAlloc for ExnativeAllocator {
    #[inline]
    unsafe fn alloc(&self, layout: std::alloc::Layout) -> *mut u8 {
        if plain(layout.size(), layout.align()) {
            unsafe { mi_malloc(layout.size()) }
        } else {
            unsafe { mi_malloc_aligned(layout.size(), layout.align()) }
        }
    }

    #[inline]
    unsafe fn alloc_zeroed(&self, layout: std::alloc::Layout) -> *mut u8 {
        if plain(layout.size(), layout.align()) {
            unsafe { mi_zalloc(layout.size()) }
        } else {
            unsafe { mi_zalloc_aligned(layout.size(), layout.align()) }
        }
    }

    #[inline]
    unsafe fn realloc(
        &self,
        pointer: *mut u8,
        layout: std::alloc::Layout,
        new_size: usize,
    ) -> *mut u8 {
        if plain(new_size, layout.align()) {
            unsafe { mi_realloc(pointer, new_size) }
        } else {
            unsafe { mi_realloc_aligned(pointer, new_size, layout.align()) }
        }
    }

    #[inline]
    unsafe fn dealloc(&self, pointer: *mut u8, _layout: std::alloc::Layout) {
        unsafe { mi_free(pointer) };
    }
}
