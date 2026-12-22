use std::ops::Range;

/// The names that OTP has atoms for. A header's number is its place here.
const HEADERS: [&str; 52] = [
    "Cache-Control",
    "Connection",
    "Date",
    "Pragma",
    "Transfer-Encoding",
    "Upgrade",
    "Via",
    "Accept",
    "Accept-Charset",
    "Accept-Encoding",
    "Accept-Language",
    "Authorization",
    "From",
    "Host",
    "If-Modified-Since",
    "If-Match",
    "If-None-Match",
    "If-Range",
    "If-Unmodified-Since",
    "Max-Forwards",
    "Proxy-Authorization",
    "Range",
    "Referer",
    "User-Agent",
    "Age",
    "Location",
    "Proxy-Authenticate",
    "Public",
    "Retry-After",
    "Server",
    "Vary",
    "Warning",
    "Www-Authenticate",
    "Allow",
    "Content-Base",
    "Content-Encoding",
    "Content-Language",
    "Content-Length",
    "Content-Location",
    "Content-Md5",
    "Content-Range",
    "Content-Type",
    "Etag",
    "Expires",
    "Last-Modified",
    "Accept-Ranges",
    "Set-Cookie",
    "Set-Cookie2",
    "X-Forwarded-For",
    "Cookie",
    "Keep-Alive",
    "Proxy-Connection",
];
const METHODS: [&str; 7] = ["OPTIONS", "GET", "HEAD", "POST", "PUT", "DELETE", "TRACE"];
/// OTP leaves a longer name as it is.
const NAME_LIMIT: usize = 50;

/// Text of a line. It is a part of the data unless OTP changes it.
pub enum Text {
    Part(Range<usize>),
    New(Vec<u8>),
}

pub enum Name {
    Known(&'static str),
    Other(Text),
}

pub enum Uri {
    /// The * of a request that is about the server.
    Star,
    Path(Text),
    Absolute {
        scheme: &'static str,
        host: Text,
        /// Zero if there is none that OTP can read.
        port: i32,
        path: Text,
    },
    Scheme(Text, Text),
    Other(Text),
}

pub type Version = (i32, i32);

pub enum StartLine {
    Request {
        method: Name,
        uri: Uri,
        version: Version,
    },
    Response {
        version: Version,
        status: i32,
        reason: Text,
    },
}

pub enum HeaderLine {
    End,
    Field {
        /// Zero for a name without an atom.
        index: i32,
        name: Name,
        original: Text,
        value: Text,
    },
}

impl Text {
    pub fn bytes<'a>(&'a self, data: &'a [u8]) -> &'a [u8] {
        match self {
            Self::Part(range) => &data[range.clone()],
            Self::New(bytes) => bytes,
        }
    }
}

/// The part of a line that is still to be read, and where it is in the data.
struct Reader<'a> {
    rest: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    /// Leaves out the end of the line, which may lack its carriage return.
    fn new(line: &'a [u8]) -> Self {
        let rest = match line {
            [rest @ .., b'\r', _] | [rest @ .., b'\n'] => rest,
            line => line,
        };
        Self { rest, at: 0 }
    }

    fn take(&mut self, length: usize) -> Range<usize> {
        let start = self.at;
        self.at += length;
        self.rest = &self.rest[length..];
        start..self.at
    }

    fn take_while(&mut self, matches: impl Fn(u8) -> bool) -> Range<usize> {
        let length = self.rest.iter().position(|&byte| !matches(byte));
        self.take(length.unwrap_or(self.rest.len()))
    }

    fn take_all(&mut self) -> Text {
        Text::Part(self.take(self.rest.len()))
    }

    fn skip_spaces(&mut self) -> bool {
        !self.take_while(is_space).is_empty()
    }

    fn skip(&mut self, text: &[u8]) -> Option<()> {
        self.rest.starts_with(text).then(|| {
            self.take(text.len());
        })
    }

    /// A number in the 32 bits that OTP keeps, and whether it has digits.
    fn number(&mut self) -> (i32, bool) {
        let digits = self.rest;
        let length = self.take_while(|byte| byte.is_ascii_digit()).len();
        let number = digits[..length].iter().fold(0_i32, |number, digit| {
            let digit = i32::from(digit - b'0');
            number.wrapping_mul(10).wrapping_add(digit)
        });
        (number, length != 0)
    }

    fn version(&mut self) -> Option<Version> {
        let (major, true) = self.number() else {
            return None;
        };
        self.skip(b".")?;
        let (minor, true) = self.number() else {
            return None;
        };
        Some((major, minor))
    }
}

fn is_space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t')
}

/// Whether a byte can be part of the name of a method or header.
fn is_name(byte: u8) -> bool {
    match byte {
        b'(' | b')' | b'<' | b'>' | b'@' | b',' | b';' | b':' | b'\\' | b'"' | b'/' | b'['
        | b']' | b'?' | b'=' | b'{' | b'}' => false,
        _ => matches!(byte, 33..=127),
    }
}

/// Reads a request or status line, unless it is neither.
pub fn start_line(line: &[u8]) -> Option<StartLine> {
    let mut reader = Reader::new(line);
    if reader.skip(b"HTTP/").is_some() {
        return response(&mut reader);
    }
    let method = reader.take_while(is_name);
    if method.is_empty() || !reader.skip_spaces() {
        return None;
    }
    let uri = reader.take_while(|byte| !is_space(byte));
    if uri.is_empty() {
        return None;
    }
    reader.skip_spaces();
    let version = if reader.rest.is_empty() {
        (0, 9)
    } else {
        // OTP ignores what follows a version.
        reader.skip(b"HTTP/")?;
        reader.version()?
    };
    let known = METHODS
        .iter()
        .find(|known| known.as_bytes() == &line[method.clone()]);
    Some(StartLine::Request {
        method: known.map_or(Name::Other(Text::Part(method)), |known| Name::Known(known)),
        uri: self::uri(line, uri),
        version,
    })
}

fn response(reader: &mut Reader<'_>) -> Option<StartLine> {
    let version = reader.version()?;
    if !reader.skip_spaces() {
        return None;
    }
    // OTP takes a line without a status for one with status zero.
    let (status, _) = reader.number();
    if !reader.skip_spaces() && !reader.rest.is_empty() {
        return None;
    }
    let reason = reader.take_all();
    Some(StartLine::Response {
        version,
        status,
        reason,
    })
}

fn uri(line: &[u8], range: Range<usize>) -> Uri {
    let uri = &line[range.clone()];
    if uri == b"*" {
        return Uri::Star;
    }
    if uri.len() == 1 || uri[0] == b'/' {
        return Uri::Path(Text::Part(range));
    }
    for (prefix, scheme) in [("http://", "http"), ("https://", "https")] {
        if uri
            .get(..prefix.len())
            .is_some_and(|start| start.eq_ignore_ascii_case(prefix.as_bytes()))
        {
            return absolute(line, range.start + prefix.len()..range.end, scheme);
        }
    }
    match uri.iter().position(|&byte| byte == b':') {
        Some(colon) => {
            let colon = range.start + colon;
            let scheme = Text::Part(range.start..colon);
            Uri::Scheme(scheme, Text::Part(colon + 1..range.end))
        }
        None => Uri::Other(Text::Part(range)),
    }
}

fn absolute(line: &[u8], range: Range<usize>, scheme: &'static str) -> Uri {
    let rest = &line[range.clone()];
    let slash = rest.iter().position(|&byte| byte == b'/');
    let path = slash.map_or(Text::New(b"/".to_vec()), |slash| {
        Text::Part(range.start + slash..range.end)
    });
    let authority = &rest[..slash.unwrap_or(rest.len())];
    let colon = authority.iter().position(|&byte| byte == b':');
    let bracket = authority.iter().position(|&byte| byte == b']');
    let (host, port) = match (colon, bracket) {
        (None, _) => (authority.len(), None),
        (Some(_), Some(bracket)) if authority[0] == b'[' => {
            let port = authority[bracket + 1..].strip_prefix(b":");
            (bracket + 1, port.filter(|port| !port.contains(&b':')))
        }
        (Some(colon), _) => (colon, Some(&authority[colon + 1..])),
    };
    Uri::Absolute {
        scheme,
        host: Text::Part(range.start..range.start + host),
        port: port.map_or(0, self::port),
        path,
    }
}

/// OTP reads no port that has anything but digits.
fn port(text: &[u8]) -> i32 {
    let mut reader = Reader { rest: text, at: 0 };
    let (port, _) = reader.number();
    if reader.rest.is_empty() { port } else { 0 }
}

/// Reads a line of the headers, unless it is none.
pub fn header_line(line: &[u8]) -> Option<HeaderLine> {
    let mut reader = Reader::new(line);
    if reader.rest.is_empty() {
        return Some(HeaderLine::End);
    }
    let name = reader.take_while(is_name);
    reader.skip(b":")?;
    reader.skip_spaces();
    let value = reader.take_all();
    let original = Text::Part(name.clone());
    let (index, name) = header_name(&line[name.clone()], name);
    Some(HeaderLine::Field {
        index,
        name,
        original,
        value,
    })
}

/// The number of a header and its name, with a capital after each hyphen.
fn header_name(text: &[u8], range: Range<usize>) -> (i32, Name) {
    if text.len() > NAME_LIMIT {
        return (0, Name::Other(Text::Part(range)));
    }
    let mut name = [0; NAME_LIMIT];
    let name = &mut name[..text.len()];
    let mut starts_word = true;
    for (byte, letter) in name.iter_mut().zip(text) {
        *byte = if starts_word {
            letter.to_ascii_uppercase()
        } else {
            letter.to_ascii_lowercase()
        };
        // OTP takes a hyphen at the start for the start of the word.
        starts_word = *letter == b'-' && !starts_word;
    }
    for (index, known) in (1..).zip(HEADERS) {
        if known.as_bytes() == name {
            return (index, Name::Known(known));
        }
    }
    let name = if name == text {
        Text::Part(range)
    } else {
        Text::New(name.to_vec())
    };
    (0, Name::Other(name))
}
