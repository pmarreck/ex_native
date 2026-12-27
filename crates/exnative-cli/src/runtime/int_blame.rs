struct ArithmeticSite {
    name: &'static str,
    origin: SourceFrame,
}

/*exn:integer wrapper inline*/
fn integer_binary(
    operation: BinaryOp,
    left: Integer,
    right: Integer,
) -> Result<Integer, RuntimeError> {
    integer_binary_at(operation, left, right, None)
}

#[cold]
#[inline(never)]
fn integer_zero_divisor(
    site: Option<&'static ArithmeticSite>,
    left: Integer,
    right: Integer,
) -> RuntimeError {
    let Some(site) = site else {
        return RuntimeError::Arithmetic;
    };
    RuntimeError::Source(Box::new(SourceFailure {
        cause: RuntimeError::ArithmeticCall(site.name, Box::new(ArithmeticOperands([left, right]))),
        origin: site.origin,
        partial: false,
        error_info: false,
        library: &[],
        origin_replaced: false,
        origin_arguments: None,
        builtin: None,
        callers: Vec::new(),
    }))
}
