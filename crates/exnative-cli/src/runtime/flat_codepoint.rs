enum FlatCodepointInput<'a> {
    Integer { valid: bool },
    Binary(&'a Binary),
}

enum FlatCodepoint<T> {
    Empty,
    Existing(List<T>),
    Found {
        point: u32,
        rest: Binary,
        tail: List<T>,
    },
    InvalidBinary(Binary),
    InvalidList(List<T>),
    InvalidInteger {
        has_tail: bool,
    },
}

fn flat_codepoint<T>(
    mut input: List<T>,
    has_binary_tail: bool,
    classify: impl for<'a> Fn(&'a T) -> FlatCodepointInput<'a>,
) -> FlatCodepoint<T> {
    while let Some(first) = input.iter().next() {
        match classify(first) {
            FlatCodepointInput::Integer { valid: true } => return FlatCodepoint::Existing(input),
            FlatCodepointInput::Integer { valid: false } => {
                return FlatCodepoint::InvalidInteger {
                    has_tail: has_binary_tail || input.len() > 1,
                };
            }
            FlatCodepointInput::Binary(binary) => {
                let bytes = binary.as_bytes();
                if let Some((point, width)) = first_utf8_codepoint(bytes) {
                    return FlatCodepoint::Found {
                        point,
                        rest: binary.byte_slice(width, bytes.len() - width),
                        tail: input.drop_prefix(1).expect("observed head"),
                    };
                }
                if !bytes.is_empty() {
                    return if input.len() == 1 && !has_binary_tail {
                        FlatCodepoint::InvalidBinary(binary.clone())
                    } else {
                        FlatCodepoint::InvalidList(input)
                    };
                }
            }
        }
        input = input.drop_prefix(1).expect("observed head");
    }
    FlatCodepoint::Empty
}
