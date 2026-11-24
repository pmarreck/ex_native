#[derive(Debug)]
enum RuntimeError {
    Io(std::io::Error),
    Arithmetic,
    SystemLimit,
    IntegerInvariant,
}

impl From<std::io::Error> for RuntimeError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

impl std::fmt::Display for RuntimeError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(error) => error.fmt(formatter),
            Self::Arithmetic => {
                formatter.write_str("** (ArithmeticError) bad argument in arithmetic expression")
            }
            Self::SystemLimit => {
                formatter.write_str("** (SystemLimitError) a system limit has been reached")
            }
            Self::IntegerInvariant => {
                formatter.write_str("error[EXN-INTERNAL]: invalid integer constant or range proof")
            }
        }
    }
}
