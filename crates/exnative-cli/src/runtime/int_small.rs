type Integer = i64;

fn integer_unary(operation: Unary, value: Integer) -> Result<Integer, RuntimeError> {
    operation
        .checked(value)
        .ok_or(RuntimeError::IntegerInvariant)
}

fn integer_binary(
    operation: BinaryOp,
    left: Integer,
    right: Integer,
    /*exn:integer site*/
) -> Result<Integer, RuntimeError> {
    operation.checked(left, right).map_err(|error| match error {
        CheckedError::ZeroDivisor => { /*exn:integer zero*/ }
        CheckedError::Overflow => RuntimeError::IntegerInvariant,
    })
}
