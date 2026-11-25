enum ReplacementPart<'a> {
    Bytes(&'a [u8]),
    Capture(usize),
}

fn replacement_parts(bytes: &[u8]) -> Result<Vec<ReplacementPart<'_>>, RuntimeError> {
    let mut parts = Vec::new();
    let mut literal = 0;
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] != b'\\' {
            index += 1;
            continue;
        }
        let tail = &bytes[index + 1..];
        let (part, end) = match tail {
            [b'\\', ..] => (ReplacementPart::Bytes(&tail[..1]), index + 2),
            [first, ..] if first.is_ascii_digit() => {
                let length = tail.iter().take_while(|byte| byte.is_ascii_digit()).count();
                (
                    ReplacementPart::Capture(capture_index(&tail[..length])),
                    index + 1 + length,
                )
            }
            [b'g', b'{', _, ..] => {
                let argument = &tail[2..];
                let length = argument
                    .iter()
                    .take_while(|byte| byte.is_ascii_digit())
                    .count();
                let digits = &argument[..length];
                if argument.get(length) != Some(&b'}') {
                    let left = if digits.is_empty() {
                        "[]".into()
                    } else {
                        format!("~c{}", super::inspect_binary(digits))
                    };
                    let right = super::inspect_binary(&argument[length..]);
                    return Err(RuntimeError::Match(format!("{{{left}, {right}}}")));
                }
                if digits.is_empty() {
                    return Err(RuntimeError::InvalidIntegerText);
                }
                (
                    ReplacementPart::Capture(capture_index(digits)),
                    index + 4 + length,
                )
            }
            _ => {
                index += 1;
                continue;
            }
        };
        if literal < index {
            parts.push(ReplacementPart::Bytes(&bytes[literal..index]));
        }
        parts.push(part);
        literal = end;
        index = end;
    }
    if literal < bytes.len() {
        parts.push(ReplacementPart::Bytes(&bytes[literal..]));
    }
    Ok(parts)
}

fn capture_index(digits: &[u8]) -> usize {
    digits.iter().fold(0usize, |value, byte| {
        value
            .saturating_mul(10)
            .saturating_add(usize::from(byte - b'0'))
    })
}

impl RegexProgram {
    pub(super) fn replace(
        &self,
        subject: super::Binary,
        replacement: super::Binary,
    ) -> Result<super::Binary, RuntimeError> {
        let input = subject.as_bytes();
        let raw = replacement.as_bytes();
        let mut parts = None;
        let mut output = Vec::new();
        let mut cursor = 0;
        self.scan(input, 0, |captures| {
            let (start, end) = (captures[0], captures[1]);
            if start < cursor || end < start {
                return Err(RuntimeError::RegexOptions);
            }
            // Match the whole subject before reporting a malformed template.
            let Ok(template) = parts.get_or_insert_with(|| replacement_parts(raw)) else {
                return Ok(());
            };
            output.extend_from_slice(&input[cursor..start]);
            for part in template {
                match part {
                    ReplacementPart::Bytes(bytes) => output.extend_from_slice(bytes),
                    ReplacementPart::Capture(index) => {
                        let range = captures.chunks_exact(2).nth(*index).and_then(capture_range);
                        if let Some(range) = range {
                            output.extend_from_slice(&input[range]);
                        }
                    }
                }
            }
            cursor = end;
            Ok(())
        })?;
        let Some(parts) = parts else {
            return Ok(subject);
        };
        parts?;
        output.extend_from_slice(&input[cursor..]);
        Ok(super::Binary::from_buffer(output))
    }
}
