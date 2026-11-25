use std::io::{self, Read, Write};

const MAX_FRAME_BYTES: usize = 16 * 1024 * 1024;
const VERSION: u8 = 131;

pub fn serve_int64<E: From<io::Error>>(
    input: impl Read,
    output: impl Write,
    mut handle: impl FnMut(i64) -> Result<i64, E>,
) -> Result<(), E> {
    serve(
        input,
        output,
        "integer",
        |request| request.integer(),
        |value, reply| {
            append_integer(reply, handle(value)?);
            Ok(())
        },
    )
}

pub fn serve_binary<E: From<io::Error>>(
    input: impl Read,
    output: impl Write,
    handle: impl FnMut(Vec<u8>, &mut Vec<u8>) -> Result<(), E>,
) -> Result<(), E> {
    serve(
        input,
        output,
        "binary",
        |request| Ok(request.binary()?.to_vec()),
        handle,
    )
}

pub enum IntegerPayload<'a> {
    Small(i64),
    Big { digits: &'a [u8], negative: bool },
}

pub fn serve_atom<E: From<io::Error>>(
    input: impl Read,
    output: impl Write,
    allowed: &[&'static str],
    mut handle: impl FnMut(&'static str) -> Result<&'static str, E>,
) -> Result<(), E> {
    serve(
        input,
        output,
        "atom",
        |request| request.declared_atom(allowed),
        |value, reply| {
            append_atom(reply, handle(value)?)?;
            Ok(())
        },
    )
}

pub fn serve_integer<T, E: From<io::Error>>(
    input: impl Read,
    output: impl Write,
    mut from_wire: impl FnMut(IntegerPayload<'_>) -> T,
    handle: impl FnMut(T, &mut Vec<u8>) -> Result<(), E>,
) -> Result<(), E> {
    serve(
        input,
        output,
        "integer",
        |request| request.integer_payload().map(&mut from_wire),
        handle,
    )
}

pub(super) fn serve<T, E: From<io::Error>>(
    mut input: impl Read,
    mut output: impl Write,
    payload_type: &str,
    mut decode: impl FnMut(&mut Cursor<'_>) -> io::Result<T>,
    mut encode: impl FnMut(T, &mut Vec<u8>) -> Result<(), E>,
) -> Result<(), E> {
    let mut frame = Vec::new();
    let mut reply = Vec::new();
    loop {
        let mut header = [0; 4];
        match input.read_exact(&mut header[..1]) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => return Ok(()),
            Err(error) => return Err(error.into()),
        }
        input.read_exact(&mut header[1..])?;
        let len = u32::from_be_bytes(header) as usize;
        if len == 0 || len > MAX_FRAME_BYTES {
            return Err(invalid("frame length is outside 1 through 16777216").into());
        }
        frame.resize(len, 0);
        input.read_exact(&mut frame)?;

        let mut request = Cursor(&frame);
        if request.byte()? != VERSION
            || request.tuple_arity()? != 3
            || request.atom()? != b"request"
        {
            return Err(invalid(&format!("expected {{:request, {payload_type}, opaque}}")).into());
        }
        let value = decode(&mut request)?;
        let opaque = request.0;
        request.skip_term()?;
        if !request.0.is_empty() {
            return Err(invalid("trailing bytes").into());
        }
        reply.clear();
        reply.extend_from_slice(&[VERSION, 104, 3, 119, 5]);
        reply.extend_from_slice(b"reply");
        encode(value, &mut reply)?;
        let reply_len = reply.len() + opaque.len();
        if reply_len > MAX_FRAME_BYTES {
            return Err(invalid("reply exceeds the frame limit").into());
        }
        output.write_all(&(reply_len as u32).to_be_bytes())?;
        output.write_all(&reply)?;
        output.write_all(opaque)?;
        output.flush()?;
    }
}

pub(super) fn invalid(reason: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, format!("ETF: {reason}"))
}

pub(super) struct Cursor<'a>(&'a [u8]);

impl<'a> Cursor<'a> {
    fn take(&mut self, count: usize) -> io::Result<&'a [u8]> {
        let (taken, remaining) = self
            .0
            .split_at_checked(count)
            .ok_or_else(|| invalid("truncated term"))?;
        self.0 = remaining;
        Ok(taken)
    }

    fn bytes<const N: usize>(&mut self) -> io::Result<[u8; N]> {
        Ok(self.take(N)?.try_into().expect("fixed-width slice"))
    }

    fn byte(&mut self) -> io::Result<u8> {
        Ok(self.bytes::<1>()?[0])
    }

    fn u16(&mut self) -> io::Result<usize> {
        Ok(u16::from_be_bytes(self.bytes()?) as usize)
    }

    fn u32(&mut self) -> io::Result<usize> {
        Ok(u32::from_be_bytes(self.bytes()?) as usize)
    }

    fn tuple_arity(&mut self) -> io::Result<usize> {
        match self.byte()? {
            104 => Ok(self.byte()? as usize),
            105 => self.u32(),
            _ => Err(invalid("expected tuple")),
        }
    }

    pub(super) fn expect_tuple(&mut self, expected: usize) -> io::Result<()> {
        if self.tuple_arity()? == expected {
            Ok(())
        } else {
            Err(invalid("tuple arity does not match the schema"))
        }
    }

    pub(super) fn list<T>(
        &mut self,
        mut decode: impl FnMut(&mut Self) -> io::Result<T>,
        from_byte: Option<fn(u8) -> T>,
    ) -> io::Result<Vec<T>> {
        let mut items = Vec::new();
        loop {
            match self.byte()? {
                106 => return Ok(items),
                107 => {
                    let len = self.u16()?;
                    let bytes = self.take(len)?;
                    if !bytes.is_empty() {
                        let from_byte = from_byte
                            .ok_or_else(|| invalid("byte list does not match the schema"))?;
                        items.extend(bytes.iter().copied().map(from_byte));
                    }
                    return Ok(items);
                }
                108 => {
                    let len = self.u32()?;
                    if len >= self.0.len() {
                        return Err(invalid("truncated list elements"));
                    }
                    for _ in 0..len {
                        items.push(decode(self)?);
                    }
                }
                _ => return Err(invalid("expected a proper list")),
            }
        }
    }

    pub(super) fn map_arity(&mut self) -> io::Result<usize> {
        if self.byte()? != 116 {
            return Err(invalid("expected map"));
        }
        let len = self.u32()?;
        if len > self.0.len() / 2 {
            return Err(invalid("truncated map entries"));
        }
        Ok(len)
    }

    fn atom(&mut self) -> io::Result<&'a [u8]> {
        let tag = self.byte()?;
        self.atom_bytes(tag)
    }

    fn atom_bytes(&mut self, tag: u8) -> io::Result<&'a [u8]> {
        let len = match tag {
            100 | 118 => self.u16()?,
            115 | 119 => self.byte()? as usize,
            _ => return Err(invalid("expected atom")),
        };
        self.take(len)
    }

    pub(super) fn declared_atom(&mut self, allowed: &[&'static str]) -> io::Result<&'static str> {
        let tag = self.byte()?;
        let bytes = self.atom_bytes(tag)?;
        let latin1;
        let name = if matches!(tag, 100 | 115) && !bytes.is_ascii() {
            latin1 = bytes
                .iter()
                .map(|&byte| char::from(byte))
                .collect::<String>();
            latin1.as_str()
        } else {
            std::str::from_utf8(bytes).map_err(|_| invalid("invalid UTF-8 atom"))?
        };
        let index = allowed
            .binary_search(&name)
            .map_err(|_| invalid("atom is not declared for this worker"))?;
        Ok(allowed[index])
    }

    pub(super) fn integer(&mut self) -> io::Result<i64> {
        let (digits, negative) = match self.integer_payload()? {
            IntegerPayload::Small(value) => return Ok(value),
            IntegerPayload::Big { digits, negative } => (digits, negative),
        };
        let mut bytes = [0; 8];
        let destination = bytes
            .get_mut(..digits.len())
            .ok_or_else(|| invalid("integer outside i64"))?;
        destination.copy_from_slice(digits);
        let magnitude = u64::from_le_bytes(bytes);
        if negative && magnitude == 1 << 63 {
            return Ok(i64::MIN);
        }
        let magnitude = i64::try_from(magnitude).map_err(|_| invalid("integer outside i64"))?;
        Ok(if negative { -magnitude } else { magnitude })
    }

    pub(super) fn integer_payload(&mut self) -> io::Result<IntegerPayload<'a>> {
        let tag = self.byte()?;
        match tag {
            97 => Ok(IntegerPayload::Small(i64::from(self.byte()?))),
            98 => Ok(IntegerPayload::Small(i64::from(i32::from_be_bytes(
                self.bytes()?,
            )))),
            110 | 111 => {
                let len = self.big_length(tag)?;
                let sign = self.byte()?;
                let digits = self.take(len)?;
                if sign > 1 {
                    return Err(invalid("invalid bignum sign"));
                }
                Ok(IntegerPayload::Big {
                    digits,
                    negative: sign == 1,
                })
            }
            _ => Err(invalid("expected integer")),
        }
    }

    fn big_length(&mut self, tag: u8) -> io::Result<usize> {
        if tag == 110 {
            Ok(self.byte()? as usize)
        } else {
            self.u32()
        }
    }

    pub(super) fn binary(&mut self) -> io::Result<&'a [u8]> {
        match self.byte()? {
            109 => {
                let len = self.u32()?;
                self.take(len)
            }
            77 => {
                let len = self.u32()?;
                if len == 0 || self.byte()? != 8 {
                    return Err(invalid("expected byte-aligned binary"));
                }
                self.take(len)
            }
            _ => Err(invalid("expected binary")),
        }
    }

    fn skip_term(&mut self) -> io::Result<()> {
        let mut pending = 1;
        while pending != 0 {
            let nested = self.skip_item()?;
            pending = (pending - 1) + nested;
            if pending > self.0.len() {
                return Err(invalid("truncated elements"));
            }
        }
        Ok(())
    }

    fn skip_item(&mut self) -> io::Result<usize> {
        let tag = self.byte()?;
        let width = match tag {
            70 => 8,
            97 => 1,
            98 => 4,
            99 => 31,
            100 | 115 | 118 | 119 => {
                self.atom_bytes(tag)?;
                return Ok(0);
            }
            101 | 102 | 103 | 88 | 89 | 120 => {
                self.atom()?;
                match tag {
                    101 | 102 => 5,
                    103 => 9,
                    89 => 8,
                    _ => 12,
                }
            }
            104 => return Ok(self.byte()? as usize),
            105 => return self.u32(),
            106 => 0,
            107 => self.u16()?,
            108 => return Ok(self.u32()? + 1),
            109 => self.u32()?,
            77 => {
                let len = self.u32()?;
                if len == 0 || !(1..=8).contains(&self.byte()?) {
                    return Err(invalid("invalid bit-binary width"));
                }
                len
            }
            110 | 111 => {
                let len = self.big_length(tag)?;
                if self.byte()? > 1 {
                    return Err(invalid("invalid bignum sign"));
                }
                len
            }
            112 => {
                // The length counts the size field, closure header, and encoded environment.
                let size = self.u32()?;
                if size < 29 {
                    return Err(invalid("invalid closure size"));
                }
                size - 4
            }
            113 => {
                self.atom()?;
                self.atom()?;
                if self.byte()? != 97 {
                    return Err(invalid("invalid external function arity"));
                }
                1
            }
            114 | 90 => {
                let words = self.u16()?;
                self.atom()?;
                let creation = if tag == 114 { 1 } else { 4 };
                creation + words * 4
            }
            116 => return Ok(self.u32()? * 2),
            _ => return Err(invalid("unsupported term tag")),
        };
        self.take(width)?;
        Ok(0)
    }
}

pub fn append_binary(output: &mut Vec<u8>, bytes: &[u8]) -> io::Result<()> {
    if output.len().saturating_add(bytes.len()).saturating_add(5) > MAX_FRAME_BYTES {
        return Err(invalid("reply exceeds the frame limit"));
    }
    output.push(109);
    output.extend_from_slice(&(bytes.len() as u32).to_be_bytes());
    output.extend_from_slice(bytes);
    Ok(())
}

pub(super) fn append_atom(output: &mut Vec<u8>, name: &str) -> io::Result<()> {
    if let Ok(length) = u8::try_from(name.len()) {
        output.extend_from_slice(&[119, length]);
    } else {
        let length = u16::try_from(name.len()).map_err(|_| invalid("atom is too long"))?;
        output.push(118);
        output.extend_from_slice(&length.to_be_bytes());
    }
    output.extend_from_slice(name.as_bytes());
    Ok(())
}

pub(super) fn append_tuple(output: &mut Vec<u8>, arity: usize) -> io::Result<()> {
    if let Ok(small) = u8::try_from(arity) {
        output.extend_from_slice(&[104, small]);
    } else {
        append_arity(output, 105, arity)?;
    }
    Ok(())
}

pub(super) fn append_arity(output: &mut Vec<u8>, tag: u8, arity: usize) -> io::Result<()> {
    let len =
        u32::try_from(arity).map_err(|_| invalid("container arity exceeds the frame limit"))?;
    if arity > MAX_FRAME_BYTES {
        return Err(invalid("container arity exceeds the frame limit"));
    }
    output.push(tag);
    output.extend_from_slice(&len.to_be_bytes());
    Ok(())
}

pub(super) fn check_reply_length(output: &[u8]) -> io::Result<()> {
    if output.len() > MAX_FRAME_BYTES {
        Err(invalid("reply exceeds the frame limit"))
    } else {
        Ok(())
    }
}

pub fn append_integer(output: &mut Vec<u8>, value: i64) {
    if let Ok(small) = u8::try_from(value) {
        output.extend_from_slice(&[97, small]);
    } else if let Ok(integer) = i32::try_from(value) {
        output.push(98);
        output.extend_from_slice(&integer.to_be_bytes());
    } else {
        let digits = value.unsigned_abs().to_le_bytes();
        let len = digits
            .iter()
            .rposition(|byte| *byte != 0)
            .expect("nonzero i64")
            + 1;
        append_integer_digits(output, &digits[..len], value.is_negative());
    }
}

pub fn append_big_integer(output: &mut Vec<u8>, digits: &[u8], negative: bool) -> io::Result<()> {
    let header = if u8::try_from(digits.len()).is_ok() {
        3
    } else {
        6
    };
    if output
        .len()
        .saturating_add(digits.len())
        .saturating_add(header)
        > MAX_FRAME_BYTES
    {
        return Err(invalid("reply exceeds the frame limit"));
    }
    append_integer_digits(output, digits, negative);
    Ok(())
}

fn append_integer_digits(output: &mut Vec<u8>, digits: &[u8], negative: bool) {
    if let Ok(length) = u8::try_from(digits.len()) {
        output.extend_from_slice(&[110, length]);
    } else {
        output.push(111);
        output.extend_from_slice(&(digits.len() as u32).to_be_bytes());
    }
    output.push(u8::from(negative));
    output.extend_from_slice(digits);
}
