impl std::fmt::Debug for ArithmeticOperands {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ArithmeticOperands")
            .finish_non_exhaustive()
    }
}
