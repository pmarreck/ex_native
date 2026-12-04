use std::collections::VecDeque;
use std::io::{self, Read, Write};
use std::sync::Mutex;

static INPUT: Mutex<InputBuffer> = Mutex::new(InputBuffer::new());

pub(super) enum StandardInputRead {
    Characters(usize),
    Line,
}

#[derive(Clone, Copy)]
pub(super) enum StandardInputEncoding {
    Unicode,
    Latin1,
}

pub(super) enum StandardInputError {
    Terminated,
    NoTranslation,
}

impl From<io::Error> for StandardInputError {
    fn from(_: io::Error) -> Self {
        Self::Terminated
    }
}

pub(super) fn read_standard_input(
    prompt: &[u8],
    mode: StandardInputRead,
    encoding: StandardInputEncoding,
) -> Result<Option<Vec<u8>>, StandardInputError> {
    let mut input = INPUT.lock().unwrap_or_else(|error| error.into_inner());
    if !prompt.is_empty() {
        let mut stdout = io::stdout().lock();
        stdout.write_all(prompt)?;
        stdout.flush()?;
    }
    input.read(&mut io::stdin().lock(), mode, encoding)
}

struct InputBuffer {
    characters: VecDeque<char>,
    pending: Vec<u8>,
    latin1: bool,
    finished: bool,
}

impl InputBuffer {
    const fn new() -> Self {
        Self {
            characters: VecDeque::new(),
            pending: Vec::new(),
            latin1: false,
            finished: false,
        }
    }

    fn decode(&mut self, bytes: &[u8]) {
        if self.latin1 {
            self.characters
                .extend(bytes.iter().copied().map(char::from));
            return;
        }
        let mut pending = std::mem::take(&mut self.pending);
        let bytes = if pending.is_empty() {
            bytes
        } else {
            pending.extend_from_slice(bytes);
            &pending
        };
        match std::str::from_utf8(bytes) {
            Ok(text) => self.characters.extend(text.chars()),
            Err(error) => {
                let (valid, tail) = bytes.split_at(error.valid_up_to());
                self.characters
                    .extend(std::str::from_utf8(valid).unwrap().chars());
                if error.error_len().is_some() {
                    self.latin1 = true;
                    self.characters.extend(tail.iter().copied().map(char::from));
                } else {
                    self.pending.extend_from_slice(tail);
                }
            }
        }
    }

    fn fill(&mut self, input: &mut impl Read) -> io::Result<()> {
        let mut bytes = [0; 1024];
        while self.characters.is_empty() && !self.finished {
            match input.read(&mut bytes) {
                Ok(0) => self.finished = true,
                Ok(count) => self.decode(&bytes[..count]),
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error) => return Err(error),
            }
        }
        Ok(())
    }

    fn read(
        &mut self,
        input: &mut impl Read,
        mode: StandardInputRead,
        encoding: StandardInputEncoding,
    ) -> Result<Option<Vec<u8>>, StandardInputError> {
        let latin1 = matches!(encoding, StandardInputEncoding::Latin1);
        let validate_chunk = latin1 && matches!(mode, StandardInputRead::Characters(_));
        self.fill(input)?;
        if self.characters.is_empty() {
            return Ok(None);
        }
        if validate_chunk {
            self.validate_latin1_chunk()?;
        }
        let mut text = String::new();
        let mut remaining = match mode {
            StandardInputRead::Characters(count) => count,
            StandardInputRead::Line => usize::MAX,
        };
        while remaining != 0 {
            if self.characters.is_empty() {
                self.fill(input)?;
                if validate_chunk {
                    self.validate_latin1_chunk()?;
                }
            }
            let Some(character) = self.characters.pop_front() else {
                break;
            };
            if matches!(mode, StandardInputRead::Line) && character == '\n' {
                if text.ends_with('\r') {
                    text.pop();
                }
                text.push('\n');
                break;
            }
            text.push(character);
            remaining -= 1;
        }
        if latin1 {
            let bytes = text
                .chars()
                .map(u8::try_from)
                .collect::<Result<Vec<_>, _>>();
            match bytes {
                Ok(bytes) => Ok(Some(bytes)),
                Err(_) => {
                    self.characters.clear();
                    Err(StandardInputError::NoTranslation)
                }
            }
        } else {
            Ok(Some(text.into_bytes()))
        }
    }

    fn validate_latin1_chunk(&mut self) -> Result<(), StandardInputError> {
        if self
            .characters
            .iter()
            .any(|&character| character > '\u{ff}')
        {
            self.characters.clear();
            Err(StandardInputError::NoTranslation)
        } else {
            Ok(())
        }
    }
}
