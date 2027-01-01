fn binary_copy_count(count: i64) -> Result<usize, RuntimeError> {
    usize::try_from(count).map_err(|_| {
        if count < 0 {
            RuntimeError::ArgumentRange("2nd")
        } else {
            RuntimeError::BinaryCopyCount
        }
    })
}

fn binary_copy_once(bytes: Option<&[u8]>) -> Result<Binary, RuntimeError> {
    binary_copy_bytes(
        bytes.ok_or(RuntimeError::BifArgument(
            "  * 1st argument: not a binary\n",
        ))?,
        1,
    )
}

fn binary_copy(binary: Binary, count: usize) -> Result<Binary, RuntimeError> {
    if count == 0 {
        return Ok(Binary::Literal(&[]));
    }
    binary_copy_bytes(binary.as_bytes(), count)
}

// Even one copy must release the backing storage of a short slice.
fn binary_copy_bytes(bytes: &[u8], count: usize) -> Result<Binary, RuntimeError> {
    let len = bytes.len();
    if len == 0 || count == 0 {
        return Ok(Binary::Literal(&[]));
    }

    // OTP checks the allocation against the machine word's limit in bits.
    let bits = len.checked_mul(8).ok_or(RuntimeError::SystemLimit)?;
    if count >= usize::MAX / bits {
        return Err(RuntimeError::SystemLimit);
    }
    let total = len * count;
    let mut output = Vec::new();
    output
        .try_reserve_exact(total)
        .map_err(|_| RuntimeError::SystemLimit)?;
    output.extend_from_slice(bytes);
    while output.len() < total {
        let next = output.len().min(total - output.len());
        output.extend_from_within(..next);
    }
    Ok(Binary::from_buffer(output))
}
