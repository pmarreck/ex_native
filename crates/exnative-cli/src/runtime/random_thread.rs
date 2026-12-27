thread_local! {
    static LEGACY: Cell<Option<[u32; 3]>> = const { Cell::new(None) };
    static RAND: Cell<Option<Generator>> = const { Cell::new(None) };
}
