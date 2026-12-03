#[derive(Clone, Copy)]
enum TupleWriteIndex {
    NotInteger,
    OutOfRange,
    Positive(Option<usize>),
}

fn tuple_write_index(position: i64, first: i64) -> TupleWriteIndex {
    if position < first {
        TupleWriteIndex::OutOfRange
    } else {
        TupleWriteIndex::Positive(usize::try_from(position - first).ok())
    }
}

fn tuple_write_error(position: TupleWriteIndex, valid_tuple: bool) -> RuntimeError {
    let details = match (position, valid_tuple) {
        (TupleWriteIndex::NotInteger, true) => "  * 1st argument: not an integer\n",
        (TupleWriteIndex::NotInteger, false) => {
            "  * 1st argument: not an integer\n  * 2nd argument: not a tuple\n"
        }
        (TupleWriteIndex::OutOfRange, false) => {
            "  * 1st argument: out of range\n  * 2nd argument: not a tuple\n"
        }
        (TupleWriteIndex::Positive(_), false) => "  * 2nd argument: not a tuple\n",
        (TupleWriteIndex::OutOfRange | TupleWriteIndex::Positive(_), true) => {
            "  * 1st argument: out of range\n"
        }
    };
    RuntimeError::BifArgument(details)
}
