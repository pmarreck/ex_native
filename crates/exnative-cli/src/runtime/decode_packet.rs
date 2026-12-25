/// How packets are framed. OTP counts in 32 bits.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Framing {
    Raw,
    /// The length comes first, in this number of bytes.
    Length(u8),
    Line,
    HttpStart,
    HttpHeader,
    /// One that OTP refuses.
    Unknown,
}

/// What the data starts with.
pub enum Found {
    /// A packet of this number of bytes.
    Packet(usize),
    /// Part of a packet, of a length that is known or not.
    More(Option<i32>),
    /// A packet that is too long.
    Invalid,
}

/// How to find packets in data, for a call or for a socket.
#[derive(Clone, Copy, Debug)]
pub struct PacketRules {
    pub framing: Framing,
    /// How long a packet may be, or zero for any length.
    pub packet_size: u32,
    /// Where a line that is longer is cut, or zero.
    pub line_length: u32,
    pub delimiter: u8,
}

pub struct Options {
    rules: PacketRules,
    list: OptionsFault,
}

/// What is wrong with the list of options. OTP says so in this order.
#[derive(PartialEq, PartialOrd)]
enum OptionsFault {
    Good,
    InvalidOption,
    Improper,
    Other,
}

impl Options {
    pub fn new(framing: Framing) -> Self {
        Self {
            rules: PacketRules::new(framing),
            list: OptionsFault::Good,
        }
    }

    fn fail(&mut self, reason: OptionsFault) {
        if self.list < reason {
            self.list = reason;
        }
    }

    /// Takes a pair in the list. OTP takes the last value of an option.
    pub fn set(&mut self, name: Option<&str>, value: Option<u32>) {
        match (name, value) {
            (Some("packet_size"), Some(size)) => self.rules.packet_size = size,
            (Some("line_length"), Some(length)) => self.rules.line_length = length,
            (Some("line_delimiter"), Some(byte)) if self.rules.framing == Framing::Line => {
                match u8::try_from(byte) {
                    Ok(byte) => self.rules.delimiter = byte,
                    Err(_) => self.fail(OptionsFault::InvalidOption),
                }
            }
            _ => self.fail(OptionsFault::InvalidOption),
        }
    }

    /// Finds a term in the list that is no pair.
    pub fn refuse(&mut self) {
        self.fail(OptionsFault::InvalidOption);
    }

    /// Finds a list that does not end in one.
    pub fn end_improperly(&mut self) {
        self.fail(OptionsFault::Improper);
    }

    /// Finds a term that is no list.
    pub fn refuse_list(&mut self) {
        self.fail(OptionsFault::Other);
    }

    /// Finds the packet at the start of the data. Anything but a binary is no
    /// data. The error is what OTP says of the arguments.
    pub fn find(&self, data: Option<&[u8]>) -> Result<Found, Vec<u8>> {
        match data {
            Some(data) if self.list == OptionsFault::Good && self.rules.framing != Framing::Unknown => {
                Ok(self.rules.measure(data))
            }
            _ => Err(self.describe(data.is_some())),
        }
    }

    /// As OTP does, blames the options for a packet type that it refuses.
    fn describe(&self, has_data: bool) -> Vec<u8> {
        let mut text = String::new();
        if self.rules.framing == Framing::Unknown {
            text.push_str("  * 1st argument: invalid packet type\n");
        }
        if !has_data {
            text.push_str("  * 2nd argument: not a binary\n");
        }
        text.push_str(match self.list {
            OptionsFault::Other => "  * 3rd argument: not a list\n",
            OptionsFault::Improper => "  * 3rd argument: not a proper list\n",
            OptionsFault::Good | OptionsFault::InvalidOption if has_data => {
                "  * 3rd argument: invalid option in list\n"
            }
            OptionsFault::Good | OptionsFault::InvalidOption => "",
        });
        text.into_bytes()
    }
}

impl Framing {
    /// How many bytes of a packet tell its length.
    pub fn header_length(self) -> usize {
        match self {
            Self::Length(width) => width.into(),
            _ => 0,
        }
    }
}

impl PacketRules {
    /// The rules of OTP for a packet type, without limits.
    pub fn new(framing: Framing) -> Self {
        Self {
            framing,
            packet_size: 0,
            line_length: 0,
            delimiter: b'\n',
        }
    }

    /// Finds the packet at the start of the data.
    pub fn measure(&self, data: &[u8]) -> Found {
        self.measure_after(data, 0)
    }

    /// The same for data that starts with this many bytes in which an earlier
    /// call for a line has found no end.
    pub fn measure_after(&self, data: &[u8], searched: usize) -> Found {
        match self.framing {
            Framing::Raw if !data.is_empty() => Found::Packet(data.len()),
            Framing::Raw | Framing::Unknown => Found::More(None),
            Framing::Length(width) => self.measure_length(data, width),
            Framing::Line => self.measure_line(data, searched),
            Framing::HttpStart => self.measure_http(data, false),
            Framing::HttpHeader => self.measure_http(data, true),
        }
    }

    fn measure_length(&self, data: &[u8], width: u8) -> Found {
        let Some(prefix) = data.get(..usize::from(width)) else {
            return Found::More(None);
        };
        let length = prefix
            .iter()
            .fold(0_u32, |length, &byte| (length << 8) | u32::from(byte));
        let limit = match self.packet_size {
            0 => i32::MAX.unsigned_abs(),
            limit => limit,
        };
        // A limit above that of the sum's type lets it wrap. OTP then takes zero
        // for an unknown length, and dies of any less than that of the prefix.
        let total = length.wrapping_add(u32::from(width)).cast_signed();
        match usize::try_from(total) {
            _ if length > limit => Found::Invalid,
            Ok(0) => Found::More(None),
            Ok(size) if size < prefix.len() => Found::Invalid,
            Ok(size) if size <= data.len() => Found::Packet(size),
            Ok(_) => Found::More(Some(total)),
            Err(_) => Found::Invalid,
        }
    }

    fn measure_line(&self, data: &[u8], searched: usize) -> Found {
        let end = data[searched..]
            .iter()
            .position(|&byte| byte == self.delimiter);
        let length = end.map_or(data.len(), |end| searched + end + 1);
        let cut = self.line_length as usize;
        if exceeds(length, self.packet_size) {
            Found::Invalid
        } else if cut != 0 && length >= cut {
            Found::Packet(cut)
        } else if end.is_some() {
            Found::Packet(length)
        } else {
            Found::More(None)
        }
    }

    fn measure_http(&self, data: &[u8], is_header: bool) -> Found {
        if matches!(data, b"\n" | b"\r\n") {
            return Found::Packet(data.len());
        }
        let limit = match self.packet_size {
            0 => self.line_length,
            limit => limit,
        };
        let mut length = 0;
        while let Some(end) = data[length..].iter().position(|&byte| byte == b'\n') {
            length += end + 1;
            // The value of a header goes on in a line that starts with a space.
            let goes_on = is_header && length > 2;
            match data.get(length) {
                Some(b' ' | b'\t') if goes_on => {}
                _ if exceeds(length, limit) => return Found::Invalid,
                None if is_header => return Found::More(None),
                _ => return Found::Packet(length),
            }
        }
        if limit != 0 && data.len() >= limit as usize {
            Found::Invalid
        } else {
            Found::More(None)
        }
    }
}

fn exceeds(length: usize, limit: u32) -> bool {
    limit != 0 && length > limit as usize
}
