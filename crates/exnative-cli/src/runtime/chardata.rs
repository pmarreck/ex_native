#[derive(Default)]
struct ChardataBytes {
    bytes: Vec<u8>,
    complete: usize,
}

impl ChardataBytes {
    fn append_binary(&mut self, mut value: &[u8]) -> Result<(), String> {
        if self.complete != self.bytes.len() {
            let width = match self.bytes[self.complete] {
                0xc2..=0xdf => 2,
                0xe0..=0xef => 3,
                0xf0..=0xf4 => 4,
                _ => unreachable!("incomplete sequence starts with a UTF-8 lead byte"),
            };
            let old_end = self.bytes.len();
            let needed = width - (old_end - self.complete);
            let (prefix, rest) = value.split_at(value.len().min(needed));
            self.bytes.extend_from_slice(prefix);
            match std::str::from_utf8(&self.bytes[self.complete..]) {
                Ok(_) => self.complete = self.bytes.len(),
                Err(error) if error.error_len().is_none() => return Ok(()),
                Err(_) => {
                    return Err(encoding_error(
                        "invalid",
                        &self.bytes[self.complete..old_end],
                    ));
                }
            }
            value = rest;
        }
        match std::str::from_utf8(value) {
            Ok(_) => {
                self.bytes.extend_from_slice(value);
                self.complete = self.bytes.len();
            }
            Err(error) if error.error_len().is_none() => {
                self.complete = self.bytes.len() + error.valid_up_to();
                self.bytes.extend_from_slice(value);
            }
            Err(error) => return Err(encoding_error("invalid", &value[error.valid_up_to()..])),
        }
        Ok(())
    }

    fn before_codepoint(&self) -> Result<(), String> {
        if self.complete != self.bytes.len() {
            return Err(encoding_error("invalid", &self.bytes[self.complete..]));
        }
        Ok(())
    }

    fn append_codepoint(&mut self, character: char) {
        let mut encoded = [0; 4];
        self.bytes
            .extend_from_slice(character.encode_utf8(&mut encoded).as_bytes());
        self.complete = self.bytes.len();
    }

    fn into_binary(self) -> Result<Binary, String> {
        if self.complete != self.bytes.len() {
            return Err(encoding_error("incomplete", &self.bytes[self.complete..]));
        }
        Ok(Binary::from_buffer(self.bytes))
    }
}

trait AppendUtf8 {
    fn append_utf8(&self, bytes: &mut ChardataBytes) -> Result<(), String>;
}

impl AppendUtf8 for Binary {
    fn append_utf8(&self, bytes: &mut ChardataBytes) -> Result<(), String> {
        bytes.append_binary(self.as_bytes())
    }
}

impl AppendUtf8 for i64 {
    fn append_utf8(&self, bytes: &mut ChardataBytes) -> Result<(), String> {
        bytes.before_codepoint()?;
        let character = u32::try_from(*self)
            .ok()
            .and_then(char::from_u32)
            .ok_or_else(|| format!("invalid code point {self}"))?;
        bytes.append_codepoint(character);
        Ok(())
    }
}

impl AppendUtf8 for () {
    fn append_utf8(&self, _bytes: &mut ChardataBytes) -> Result<(), String> {
        Ok(())
    }
}

impl<T: AppendUtf8> AppendUtf8 for List<T> {
    fn append_utf8(&self, bytes: &mut ChardataBytes) -> Result<(), String> {
        for item in self.iter() {
            item.append_utf8(bytes)?;
        }
        Ok(())
    }
}

fn encoding_error(reason: &str, bytes: &[u8]) -> String {
    format!("{reason} encoding starting at {}", inspect_binary(bytes))
}

fn chardata_to_binary(value: &impl AppendUtf8, io: bool) -> Result<Binary, RuntimeError> {
    let mut bytes = ChardataBytes::default();
    value
        .append_utf8(&mut bytes)
        .and_then(|()| bytes.into_binary())
        .map_err(|message| {
            if io {
                RuntimeError::InvalidChardata
            } else {
                RuntimeError::UnicodeConversion(message)
            }
        })
}

fn binary_to_charlist<T>(
    value: Binary,
    codepoint: impl Fn(char) -> T,
) -> Result<List<T>, RuntimeError> {
    let bytes = value.as_bytes();
    let text = std::str::from_utf8(bytes).map_err(|error| {
        let reason = if error.error_len().is_none() {
            "incomplete"
        } else {
            "invalid"
        };
        RuntimeError::UnicodeConversion(encoding_error(reason, &bytes[error.valid_up_to()..]))
    })?;
    let chars: Vec<_> = text.chars().map(codepoint).collect();
    Ok(List::from_values(chars.into_iter()))
}
