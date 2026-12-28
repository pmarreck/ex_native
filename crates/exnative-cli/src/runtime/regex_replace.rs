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
    fn replacement_matches(
        &self,
        input: &[u8],
        global: bool,
        mut visit: impl FnMut(&[usize]) -> Result<(), RuntimeError>,
    ) -> Result<(), RuntimeError> {
        if global {
            self.scan(input, 0, visit)
        } else {
            if let Some(found) = self.match_subject::<false>(input, 0)? {
                visit(found.captures().0)?;
            }
            Ok(())
        }
    }

    pub(super) fn replace(
        &self,
        subject: super::Binary,
        replacement: super::Binary,
        global: bool,
    ) -> Result<super::Binary, RuntimeError> {
        let input = subject.as_bytes();
        let raw = replacement.as_bytes();
        let mut parts = None;
        let mut output = Vec::new();
        let mut cursor = 0;
        self.replacement_matches(input, global, |captures| {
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

    pub(super) fn replace_with<R, const DEFER_CONVERSION: bool>(
        &self,
        subject: super::Binary,
        global: bool,
        arity: usize,
        mut replace: impl FnMut(&super::Binary, &[usize]) -> Result<R, RuntimeError>,
        mut append: impl FnMut(&mut Vec<u8>, R) -> Result<(), RuntimeError>,
    ) -> Result<super::Binary, RuntimeError> {
        let input = subject.as_bytes();
        let width = arity.max(1) * 2;
        let mut offsets = Vec::new();
        // Elixir finishes matching before it calls the first replacement.
        self.replacement_matches(input, global, |captures| {
            let count = captures.len().min(width);
            offsets.extend_from_slice(&captures[..count]);
            offsets.resize(offsets.len() + width - count, usize::MAX);
            Ok(())
        })?;
        if offsets.is_empty() {
            return Ok(subject);
        }
        // BEAM evaluates all callbacks before validating the assembled iodata.
        let mut replacements = if DEFER_CONVERSION {
            offsets
                .chunks_exact(width)
                .map(|captures| replace(&subject, captures))
                .collect::<Result<Vec<_>, _>>()?
        } else {
            Vec::new()
        }
        .into_iter();
        let mut output = Vec::with_capacity(input.len());
        let mut cursor = 0;
        for captures in offsets.chunks_exact(width) {
            let (start, end) = (captures[0], captures[1]);
            if start < cursor || end < start {
                return Err(RuntimeError::RegexOptions);
            }
            output.extend_from_slice(&input[cursor..start]);
            let replacement = if DEFER_CONVERSION {
                replacements.next().expect("replacement for each match")
            } else {
                replace(&subject, captures)?
            };
            append(&mut output, replacement)?;
            cursor = end;
        }
        output.extend_from_slice(&input[cursor..]);
        Ok(super::Binary::from_buffer(output))
    }
}

pub(super) fn replacement_capture(
    subject: &super::Binary,
    captures: &[usize],
    index: usize,
) -> super::Binary {
    captures
        .chunks_exact(2)
        .nth(index)
        .and_then(capture_range)
        .map_or(super::Binary::Literal(&[]), |range| {
            subject.byte_slice(range.start, range.len())
        })
}
