// Each process has generators of its own, which it takes along when another
// thread runs it.
tokio::task_local! {
    static LEGACY: Cell<Option<[u32; 3]>>;
    static RAND: Cell<Option<Generator>>;
}

pub fn per_process<F: Future>(process: F) -> impl Future<Output = F::Output> {
    RAND.scope(Cell::new(None), LEGACY.scope(Cell::new(None), process))
}
