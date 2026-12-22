use std::fs::{File, OpenOptions};
use std::io::{ErrorKind, Read, Seek, SeekFrom, Write};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};

use super::{filesystem_error, filesystem_path};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    File(&'static str),
    NotOwner,
}

impl From<std::io::Error> for Error {
    fn from(error: std::io::Error) -> Self {
        Self::File(filesystem_error(error))
    }
}

struct OpenMode {
    read: bool,
    write: bool,
    append: bool,
    exclusive: bool,
    read_ahead: usize,
}

impl OpenMode {
    fn from_atoms<'a>(atoms: impl IntoIterator<Item = &'a str>) -> Self {
        let mut mode = Self {
            read: false,
            write: false,
            append: false,
            exclusive: false,
            read_ahead: 0,
        };
        for atom in atoms {
            match atom {
                "read" => mode.read = true,
                "write" => mode.write = true,
                "append" => mode.append = true,
                "exclusive" => mode.exclusive = true,
                "read_ahead" => mode.read_ahead = 64 * 1024,
                _ => {}
            }
        }
        mode.write |= mode.append || mode.exclusive;
        mode.read |= !mode.write;
        mode
    }
}

struct FileSession {
    file: File,
    mode: OpenMode,
    raw_buffer: ReadBuffer,
    cooked_buffer: Option<ReadBuffer>,
}

const COOKED_READ_SIZE: usize = 8 * 1024;

#[derive(Default)]
struct ReadBuffer {
    bytes: Vec<u8>,
    consumed: usize,
}

impl ReadBuffer {
    fn buffered(&self) -> &[u8] {
        &self.bytes[self.consumed..]
    }

    fn clear(&mut self) {
        self.bytes.clear();
        self.consumed = 0;
    }

    fn consume(&mut self, count: usize) {
        self.consumed += count;
        if self.consumed == self.bytes.len() {
            self.clear();
        }
    }

    fn append_to(&mut self, output: &mut Vec<u8>, length: usize) -> Result<(), Error> {
        let count = length.min(self.buffered().len());
        append_bytes(output, &self.buffered()[..count])?;
        self.consume(count);
        Ok(())
    }
}

fn append_bytes(output: &mut Vec<u8>, bytes: &[u8]) -> Result<(), Error> {
    output
        .try_reserve(bytes.len())
        .map_err(|_| Error::File("enomem"))?;
    output.extend_from_slice(bytes);
    Ok(())
}

fn read_bytes(file: &mut File, data: &mut Vec<u8>, length: usize) -> Result<(), Error> {
    let mut buffer = [0; 8192];
    while data.len() < length {
        let count = buffer.len().min(length - data.len());
        match file.read(&mut buffer[..count]) {
            Ok(0) => break,
            Ok(count) => append_bytes(data, &buffer[..count])?,
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(error) => return Err(error.into()),
        }
    }
    Ok(())
}

impl FileSession {
    fn open<'a>(
        path: &[u8],
        modes: impl IntoIterator<Item = &'a str>,
        read_ahead: Option<usize>,
        cooked: bool,
    ) -> Result<Self, Error> {
        let path = filesystem_path(path).map_err(Error::File)?;
        let mut mode = OpenMode::from_atoms(modes);
        mode.read_ahead = read_ahead.unwrap_or(mode.read_ahead);
        let file = OpenOptions::new()
            .read(mode.read)
            .write(mode.write)
            .append(mode.append)
            .create(mode.write)
            .create_new(mode.exclusive)
            .truncate(mode.write && !mode.read && !mode.append && !mode.exclusive)
            .open(path)?;
        if file.metadata()?.is_dir() {
            return Err(Error::File("eisdir"));
        }
        Ok(Self {
            file,
            mode,
            raw_buffer: ReadBuffer::default(),
            cooked_buffer: cooked.then(ReadBuffer::default),
        })
    }

    fn input_buffer(&mut self) -> &mut ReadBuffer {
        self.cooked_buffer.as_mut().unwrap_or(&mut self.raw_buffer)
    }

    fn buffered_len(&self) -> usize {
        self.raw_buffer.buffered().len()
            + self
                .cooked_buffer
                .as_ref()
                .map_or(0, |buffer| buffer.buffered().len())
    }

    fn fill_input(&mut self, minimum: usize) -> Result<(), Error> {
        if !self.input_buffer().buffered().is_empty() {
            return Ok(());
        }
        if self.cooked_buffer.is_some() {
            let bytes = self.read_raw(minimum.max(COOKED_READ_SIZE))?;
            self.input_buffer().bytes = bytes.unwrap_or_default();
        } else {
            read_bytes(
                &mut self.file,
                &mut self.raw_buffer.bytes,
                self.mode.read_ahead.max(256),
            )?;
        }
        Ok(())
    }

    fn read(&mut self, length: usize) -> Result<Option<Vec<u8>>, Error> {
        if length == 0 {
            return Ok(Some(Vec::new()));
        }
        if !self.mode.read {
            return Err(Error::File("ebadf"));
        }
        if self.cooked_buffer.is_some() {
            self.read_cooked(length)
        } else {
            self.read_raw(length)
        }
    }

    fn read_raw(&mut self, length: usize) -> Result<Option<Vec<u8>>, Error> {
        let mut data = Vec::new();
        self.raw_buffer.append_to(&mut data, length)?;
        if data.len() < length {
            let read_length = length
                .checked_add(self.mode.read_ahead)
                .ok_or(Error::File("einval"))?;
            read_bytes(&mut self.file, &mut data, read_length)?;
            if data.len() > length {
                self.raw_buffer.bytes = data.split_off(length);
            }
        }
        Ok((!data.is_empty()).then_some(data))
    }

    fn read_cooked(&mut self, length: usize) -> Result<Option<Vec<u8>>, Error> {
        let mut data = Vec::new();
        self.input_buffer().append_to(&mut data, length)?;
        let needed = length - data.len();
        if needed > 0 {
            self.fill_input(needed)?;
            self.input_buffer().append_to(&mut data, needed)?;
        }
        Ok((!data.is_empty()).then_some(data))
    }

    fn read_line(&mut self) -> Result<Option<Vec<u8>>, Error> {
        if !self.mode.read {
            return Err(Error::File("ebadf"));
        }
        let mut line = Vec::new();
        loop {
            self.fill_input(0)?;
            let buffer = self.input_buffer();
            let bytes = buffer.buffered();
            if bytes.is_empty() {
                break;
            }
            let newline = bytes.iter().position(|&byte| byte == b'\n');
            let used = newline.map_or(bytes.len(), |index| index + 1);
            append_bytes(&mut line, &bytes[..used])?;
            buffer.consume(used);
            if newline.is_some() {
                if line.ends_with(b"\r\n") {
                    line.remove(line.len() - 2);
                }
                break;
            }
        }
        Ok((!line.is_empty()).then_some(line))
    }

    fn read_utf8(&mut self, length: usize) -> Result<Option<Vec<u8>>, Error> {
        if length == 0 {
            return Ok(Some(Vec::new()));
        }
        if !self.mode.read {
            return Err(Error::File("ebadf"));
        }
        let mut text = Vec::new();
        let mut count = 0;
        while count < length {
            self.fill_input((length - count).saturating_mul(4))?;
            let Some(&first) = self.input_buffer().buffered().first() else {
                break;
            };
            let width = match first {
                0..=0x7f => 1,
                0xc2..=0xdf => 2,
                0xe0..=0xef => 3,
                0xf0..=0xf4 => 4,
                _ => return Err(Error::File("invalid_unicode")),
            };
            let mut point = [0; 4];
            let point = &mut point[..width];
            let mut copied = 0;
            while copied < width {
                self.fill_input(width - copied)?;
                let buffer = self.input_buffer();
                let buffered = (width - copied).min(buffer.buffered().len());
                if buffered == 0 {
                    return Err(Error::File("invalid_unicode"));
                }
                point[copied..copied + buffered].copy_from_slice(&buffer.buffered()[..buffered]);
                buffer.consume(buffered);
                copied += buffered;
            }
            std::str::from_utf8(point).map_err(|_| Error::File("invalid_unicode"))?;
            append_bytes(&mut text, point)?;
            count += 1;
        }
        Ok((!text.is_empty()).then_some(text))
    }

    fn write(&mut self, data: &[u8]) -> Result<(), Error> {
        if data.is_empty() {
            return Ok(());
        }
        if !self.mode.write {
            return Err(Error::File("ebadf"));
        }
        if self.buffered_len() > 0 {
            self.position(SeekFrom::Current(0))?;
        }
        self.file.write_all(data)?;
        Ok(())
    }

    fn position(&mut self, seek: SeekFrom) -> Result<u64, Error> {
        let seek = match seek {
            SeekFrom::Current(offset) => {
                let buffered =
                    i64::try_from(self.buffered_len()).map_err(|_| Error::File("einval"))?;
                SeekFrom::Current(offset.checked_sub(buffered).ok_or(Error::File("einval"))?)
            }
            absolute => absolute,
        };
        self.raw_buffer.clear();
        if let Some(buffer) = &mut self.cooked_buffer {
            buffer.clear();
        }
        Ok(self.file.seek(seek)?)
    }

    fn pread(&mut self, offset: u64, length: usize) -> Result<Option<Vec<u8>>, Error> {
        if !self.mode.read {
            return Err(Error::File("ebadf"));
        }
        if length == 0 {
            return Ok(None);
        }
        let raw = &mut self.file;
        let original = raw.stream_position()?;
        raw.seek(SeekFrom::Start(offset))?;
        let mut data = Vec::new();
        let result = read_bytes(raw, &mut data, length);
        raw.seek(SeekFrom::Start(original))?;
        result?;
        Ok((!data.is_empty()).then_some(data))
    }
}

type Descriptor = Mutex<Option<FileSession>>;

static NEXT_DESCRIPTOR: AtomicU64 = AtomicU64::new(1);

#[derive(Clone)]
pub struct RawFile<Owner> {
    owner: Owner,
    inspection_id: u64,
    read_ahead: usize,
    descriptor: Arc<Descriptor>,
}

impl<Owner> std::fmt::Debug for RawFile<Owner> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("RawFile")
    }
}

impl<Owner> PartialEq for RawFile<Owner> {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.descriptor, &other.descriptor)
    }
}

impl<Owner> Eq for RawFile<Owner> {}

impl<Owner: Eq> RawFile<Owner> {
    pub fn open<'a>(
        path: &[u8],
        modes: impl IntoIterator<Item = &'a str>,
        read_ahead: Option<usize>,
        cooked: bool,
        owner: Owner,
    ) -> Result<Self, Error> {
        let inspection_id = NEXT_DESCRIPTOR
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |id| id.checked_add(1))
            .map_err(|_| Error::File("system_limit"))?;
        let session = FileSession::open(path, modes, read_ahead, cooked)?;
        Ok(Self {
            owner,
            inspection_id,
            read_ahead: session.mode.read_ahead,
            descriptor: Arc::new(Mutex::new(Some(session))),
        })
    }

    pub fn inspection_identity(&self) -> (&Owner, u64, usize) {
        (&self.owner, self.inspection_id, self.read_ahead)
    }

    pub fn check_owner(&self, owner: &Owner) -> Result<(), Error> {
        if self.owner != *owner {
            return Err(Error::NotOwner);
        }
        Ok(())
    }

    fn with_session<T>(
        &self,
        owner: &Owner,
        operation: impl FnOnce(&mut FileSession) -> Result<T, Error>,
    ) -> Result<T, Error> {
        self.check_owner(owner)?;
        match self.descriptor.lock().unwrap().as_mut() {
            Some(session) => operation(session),
            None => Err(Error::File("einval")),
        }
    }

    pub fn close(&self, owner: &Owner) -> Result<(), Error> {
        self.check_owner(owner)?;
        if self.descriptor.lock().unwrap().take().is_none() {
            return Err(Error::File("einval"));
        }
        Ok(())
    }

    pub fn read(&self, owner: &Owner, length: usize) -> Result<Option<Vec<u8>>, Error> {
        if length == 0 {
            self.check_owner(owner)?;
            return Ok(Some(Vec::new()));
        }
        self.with_session(owner, |session| session.read(length))
    }

    pub fn read_line(&self, owner: &Owner) -> Result<Option<Vec<u8>>, Error> {
        self.with_session(owner, FileSession::read_line)
    }

    pub fn read_utf8(&self, owner: &Owner, length: usize) -> Result<Option<Vec<u8>>, Error> {
        self.with_session(owner, |session| session.read_utf8(length))
    }

    pub fn write(&self, owner: &Owner, data: &[u8]) -> Result<(), Error> {
        self.with_session(owner, |session| session.write(data))
    }

    pub fn sync(&self, owner: &Owner, data_only: bool) -> Result<(), Error> {
        self.with_session(owner, |session| {
            // Read buffering is kept apart from the descriptor, so sync uses the
            // file directly.
            let file = &session.file;
            if data_only {
                file.sync_data()?;
            } else {
                file.sync_all()?;
            }
            Ok(())
        })
    }

    /// Another descriptor of an open file, which a send can keep. As OTP does for
    /// a send, call a closed one a bad argument.
    pub fn duplicate(&self, owner: &Owner) -> Result<File, Error> {
        self.check_owner(owner)?;
        match &*self.descriptor.lock().unwrap() {
            Some(session) => Ok(session.file.try_clone()?),
            None => Err(Error::File("badarg")),
        }
    }

    pub fn position(&self, owner: &Owner, seek: SeekFrom) -> Result<u64, Error> {
        self.with_session(owner, |session| session.position(seek))
    }

    pub fn position_from(&self, owner: &Owner, origin: &str, offset: i64) -> Result<u64, Error> {
        self.check_owner(owner)?;
        let position = match origin {
            "bof" => SeekFrom::Start(u64::try_from(offset).map_err(|_| Error::File("einval"))?),
            "cur" => SeekFrom::Current(offset),
            "eof" => SeekFrom::End(offset),
            _ => return Err(Error::File("badarg")),
        };
        self.position(owner, position)
    }

    pub fn pread(
        &self,
        owner: &Owner,
        offset: u64,
        length: usize,
    ) -> Result<Option<Vec<u8>>, Error> {
        self.with_session(owner, |session| session.pread(offset, length))
    }
}

#[derive(Default)]
pub struct RawFileOwner {
    descriptors: Mutex<Vec<Weak<Descriptor>>>,
}

impl RawFileOwner {
    pub fn retain<Owner>(&self, file: &RawFile<Owner>) {
        let mut descriptors = self.descriptors.lock().unwrap();
        if descriptors.len() == descriptors.capacity() {
            descriptors.retain(|entry| {
                entry
                    .upgrade()
                    .is_some_and(|descriptor| descriptor.lock().unwrap().is_some())
            });
        }
        descriptors.push(Arc::downgrade(&file.descriptor));
    }

    pub fn close_all(&self) {
        let descriptors = std::mem::take(&mut *self.descriptors.lock().unwrap());
        for descriptor in descriptors.into_iter().filter_map(|entry| entry.upgrade()) {
            descriptor.lock().unwrap().take();
        }
    }
}

impl Drop for RawFileOwner {
    fn drop(&mut self) {
        self.close_all();
    }
}
