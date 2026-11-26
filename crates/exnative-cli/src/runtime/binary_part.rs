fn binary_part(
    input: Option<&Binary>,
    position: Option<i64>,
    length: Option<i64>,
    pair: bool,
) -> Result<Binary, RuntimeError> {
    let negative_position = position.is_some_and(|position| position < 0);
    let Some(input) = input else {
        return Err(if negative_position {
            RuntimeError::BinaryPartTypeAndPosition
        } else {
            RuntimeError::NonbinaryArgument
        });
    };
    if negative_position {
        return Err(RuntimeError::ArgumentRange("2nd"));
    }
    let size = input.byte_length();
    let Some(position) = position
        .and_then(|value| usize::try_from(value).ok())
        .filter(|&value| value <= size)
    else {
        return Err(if pair {
            RuntimeError::InvalidBinaryPart
        } else {
            RuntimeError::ArgumentRange("2nd")
        });
    };
    let range = length.and_then(|length| {
        let width = usize::try_from(length.unsigned_abs()).ok()?;
        if length < 0 {
            position.checked_sub(width).map(|start| start..position)
        } else {
            position
                .checked_add(width)
                .filter(|&end| end <= size)
                .map(|end| position..end)
        }
    });
    let range = range.ok_or(RuntimeError::ArgumentRange(if pair {
        "2nd"
    } else {
        "3rd"
    }))?;
    Ok(input.byte_slice(range.start, range.len()))
}
