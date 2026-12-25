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
            Err(error) => {
                let (valid, rest) = value.split_at(error.valid_up_to());
                self.bytes.extend_from_slice(valid);
                self.complete = self.bytes.len();
                return Err(encoding_error("invalid", rest));
            }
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

    fn into_binary(self) -> Result<Binary, RuntimeError> {
        if self.complete != self.bytes.len() {
            let message = encoding_error("incomplete", &self.bytes[self.complete..]);
            return Err(self.into_unicode_error(message));
        }
        Ok(Binary::from_buffer(self.bytes))
    }

    fn into_unicode_error(mut self, message: String) -> RuntimeError {
        self.bytes.truncate(self.complete);
        RuntimeError::UnicodeConversion {
            prefix: UnicodePrefix::Binary(self.bytes),
            message,
        }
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

#[allow(dead_code, reason = "each program converts to only some kinds of text")]
enum ChardataMode {
    Io,
    Binary,
    Charlist,
}

fn chardata_to_binary(value: &impl AppendUtf8, mode: ChardataMode) -> Result<Binary, RuntimeError> {
    let mut bytes = ChardataBytes::default();
    let result = match value.append_utf8(&mut bytes) {
        Ok(()) => bytes.into_binary(),
        Err(message) => Err(bytes.into_unicode_error(message)),
    };
    result.map_err(|error| match (mode, error) {
        (ChardataMode::Io, _) => RuntimeError::InvalidChardata,
        (
            ChardataMode::Charlist,
            RuntimeError::UnicodeConversion {
                prefix: UnicodePrefix::Binary(prefix),
                message,
            },
        ) => RuntimeError::UnicodeConversion {
            prefix: UnicodePrefix::Charlist(prefix),
            message,
        },
        (_, error) => error,
    })
}

fn binary_to_charlist<T>(
    value: Binary,
    codepoint: impl Fn(char) -> T,
) -> Result<List<T>, RuntimeError> {
    let bytes = value.as_bytes();
    let text = utf8_prefix(bytes).map_err(|error| {
        let reason = if error.incomplete {
            "incomplete"
        } else {
            "invalid"
        };
        RuntimeError::UnicodeConversion {
            prefix: UnicodePrefix::Charlist(bytes[..error.offset].to_vec()),
            message: encoding_error(reason, &bytes[error.offset..]),
        }
    })?;
    Ok(utf8_charlist(text, codepoint))
}

fn utf8_charlist<T>(text: &str, codepoint: impl Fn(char) -> T) -> List<T> {
    let chars: Vec<_> = text.chars().map(codepoint).collect();
    List::from_values(chars.into_iter())
}
