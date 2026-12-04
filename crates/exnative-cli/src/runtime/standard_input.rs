use std::collections::VecDeque;
use std::io::{self, Read, Write};
use std::sync::Mutex;

static INPUT: Mutex<InputBuffer> = Mutex::new(InputBuffer::new());

pub(super) enum StandardInputRead {
    Characters(usize),
    Line,
}

pub(super) fn read_standard_input(
    prompt: &[u8],
    mode: StandardInputRead,
) -> io::Result<Option<Vec<u8>>> {
    let mut input = INPUT.lock().unwrap_or_else(|error| error.into_inner());
    if !prompt.is_empty() {
        let mut stdout = io::stdout().lock();
        stdout.write_all(prompt)?;
        stdout.flush()?;
    }
    input.read(&mut io::stdin().lock(), mode)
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
    ) -> io::Result<Option<Vec<u8>>> {
        self.fill(input)?;
        if self.characters.is_empty() {
            return Ok(None);
        }
        let mut text = String::new();
        let mut remaining = match mode {
            StandardInputRead::Characters(count) => count,
            StandardInputRead::Line => usize::MAX,
        };
        while remaining != 0 {
            self.fill(input)?;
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
        Ok(Some(text.into_bytes()))
    }
}
