fn binary_copy_count(count: i64) -> Result<usize, RuntimeError> {
    usize::try_from(count).map_err(|_| {
        if count < 0 {
            RuntimeError::ArgumentRange("2nd")
        } else {
            RuntimeError::BinaryCopyCount
        }
    })
}

fn binary_copy(binary: Binary, count: usize) -> Result<Binary, RuntimeError> {
    let len = binary.byte_length();
    if len == 0 || count == 0 {
        return Ok(Binary::Literal(&[]));
    }
    if count == 1 {
        return Ok(binary);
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
    output.extend_from_slice(binary.as_bytes());
    while output.len() < total {
        let next = output.len().min(total - output.len());
        output.extend_from_within(..next);
    }
    Ok(Binary::Owned(output.into()))
}
