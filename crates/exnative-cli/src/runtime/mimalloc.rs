struct ExnativeAllocator;

#[global_allocator]
static EXN_ALLOCATOR: ExnativeAllocator = ExnativeAllocator;

unsafe extern "C" {
    fn mi_malloc_aligned(size: usize, alignment: usize) -> *mut u8;
    fn mi_zalloc_aligned(size: usize, alignment: usize) -> *mut u8;
    fn mi_realloc_aligned(pointer: *mut u8, size: usize, alignment: usize) -> *mut u8;
    fn mi_free(pointer: *mut u8);
}

// The linked mimalloc archive supplies the matching allocation and free APIs.
unsafe impl std::alloc::GlobalAlloc for ExnativeAllocator {
    unsafe fn alloc(&self, layout: std::alloc::Layout) -> *mut u8 {
        unsafe { mi_malloc_aligned(layout.size(), layout.align()) }
    }

    unsafe fn alloc_zeroed(&self, layout: std::alloc::Layout) -> *mut u8 {
        unsafe { mi_zalloc_aligned(layout.size(), layout.align()) }
    }

    unsafe fn realloc(
        &self,
        pointer: *mut u8,
        layout: std::alloc::Layout,
        new_size: usize,
    ) -> *mut u8 {
        unsafe { mi_realloc_aligned(pointer, new_size, layout.align()) }
    }

    unsafe fn dealloc(&self, pointer: *mut u8, _layout: std::alloc::Layout) {
        unsafe { mi_free(pointer) };
    }
}
