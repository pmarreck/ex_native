/// The value of an error message over several lines, as Exception shows it
/// with inspect/2 and `pretty: true`: 80 columns wide, then indented by
/// four. `text` is the value on one line. Linear in the length of the text.
fn message_term(text: &str) -> String {
    // What fits into the width has no line break, and too few items to hide
    // one.
    if text.len() <= 80 /*exn:unmarked*/ {
        return text.to_owned();
    }
    let mut term = MessageTerm {
        text: text.as_bytes(),
        layout: InspectionLayout::new(80),
        shown: Vec::with_capacity(text.len()),
        next: 0,
        remaining: 200,
        hidden: false,
    };
    while term.next < text.len() {
        term.part(0);
        term.take(1);
    }
    let mut lines = Vec::with_capacity(text.len() * 2);
    for byte in term.layout.format(term.shown, &[]) {
        lines.push(byte);
        if byte == b'\n' {
            lines.extend_from_slice(b"    ");
        }
    }
    String::from_utf8_lossy(&lines).into_owned()
}

/// Reads the text of a value once and finds its containers. The text has
/// no other line breaks, brackets or quotes than those of the syntax: a
/// string and a quoted atom escape theirs, and an operator such as `:{}`
/// is skipped as a whole.
struct MessageTerm<'a> {
    text: &'a [u8],
    layout: InspectionLayout,
    shown: Vec<u8>,
    next: usize,
    /// How many more items the whole value shows, as the `limit` option.
    remaining: usize,
    /// Inside of what the limit leaves out.
    hidden: bool,
}

impl MessageTerm<'_> {
    fn take(&mut self, length: usize) {
        let end = self.text.len().min(self.next + length);
        if !self.hidden {
            self.shown.extend_from_slice(&self.text[self.next..end]);
        }
        self.next = end;
    }

    /// Up to `close`, a separator or the end of the text.
    fn part(&mut self, close: u8) {
        while let Some(&byte) = self.text.get(self.next) {
            let rest = &self.text[self.next..];
            match byte {
                b'"' => self.quoted(),
                /*exn:own text*/
                /*exn:library text*/
                b',' => return,
                b'|' if rest.starts_with(b"| ") && close == b']' => return,
                b'>' if close == b'>' => return,
                _ if byte == close => return,
                b'#' => self.named(rest),
                b'{' | b'[' | b'%' | b'<' | b'>' | b'|' | b':' => self.symbol(rest),
                _ => self.take(1),
            }
        }
    }

    fn quoted(&mut self) {
        let mut length = 1;
        while let Some(&byte) = self.text.get(self.next + length) {
            length += if byte == b'\\' { 2 } else { 1 };
            if byte == b'"' {
                break;
            }
        }
        self.take(length);
    }

    /// `#Name<field: value, ...>` of a derived Inspect is a container. A
    /// process, a function or a reference is not.
    fn named(&mut self, rest: &[u8]) {
        let Some(open) = rest.iter().position(|&byte| byte == b'<') else {
            return self.take(1);
        };
        if matches!(
            &rest[1..open],
            b"PID" | b"Function" | b"Reference" | b"Port"
        ) {
            let close = rest.iter().position(|&byte| byte == b'>');
            self.take(close.map_or(rest.len(), |close| close + 1));
        } else {
            self.container(open + 1, (b'>', 1), SectionStyle::Strict);
        }
    }

    /// An operator as an atom or as the key of a pair, or a container.
    fn symbol(&mut self, rest: &[u8]) {
        let atom = rest[0] == b':' && !matches!(rest.get(1), None | Some(b' ' | b'"'));
        let name = &rest[usize::from(atom)..];
        let length = [&b"%{}"[..], b"{}", b"<<>>"]
            .into_iter()
            .find(|operator| name.starts_with(operator))
            .map_or_else(
                || {
                    name.iter()
                        .take_while(|byte| b"<>|~&=^*+-/.!@%".contains(byte))
                        .count()
                },
                <[u8]>::len,
            );
        if atom {
            self.take(1 + length);
        } else if length > 0 && name[length..].starts_with(b": ") {
            self.take(length);
        } else if rest.starts_with(b"<<") {
            self.container(2, (b'>', 2), SectionStyle::Bitstring);
        } else if rest[0] == b'{' {
            self.container(1, (b'}', 1), SectionStyle::Flexible);
        } else if rest[0] == b'[' {
            self.container(1, (b']', 1), SectionStyle::List);
        } else if rest[0] == b'%'
            && let Some(name) = rest.iter().position(|&byte| byte == b'{')
        {
            self.container(name + 1, (b'}', 1), SectionStyle::Strict);
        } else {
            self.take(1);
        }
    }

    /// A container whose opening text has the length `open`, and which ends
    /// with `length` times the byte `close`.
    fn container(&mut self, open: usize, (close, length): (u8, usize), style: SectionStyle) {
        let hidden = self.hidden;
        let start = self.shown.len();
        self.take(open);
        let style = if matches!(style, SectionStyle::List) && self.keywords() {
            SectionStyle::Keywords
        } else {
            style
        };
        if !hidden {
            self.layout.begin_container(style, start, self.shown.len());
        }
        // The part after `|` does not count toward what follows the list.
        let mut before_tail = None;
        while self.text.get(self.next).is_some_and(|&byte| byte != close) {
            if !self.hidden {
                if self.remaining == 0 && before_tail.is_none() {
                    self.shown.extend_from_slice(b"...");
                    self.hidden = true;
                } else {
                    self.remaining = self.remaining.saturating_sub(1);
                }
            }
            self.part(close);
            match self.text.get(self.next) {
                Some(b',') => self.take(1),
                Some(b'|') => {
                    self.take(1);
                    before_tail = Some(self.remaining);
                }
                _ => break,
            }
            if !self.hidden {
                self.layout.separate_at(self.shown.len());
            }
            self.take(1);
        }
        self.hidden = hidden;
        self.remaining = before_tail.unwrap_or(self.remaining);
        let closing = self.shown.len();
        self.take(length);
        if !hidden {
            self.layout.end_section(closing, self.shown.len());
        }
    }

    /// Whether the first item of a list is a pair such as `key: 1`.
    fn keywords(&self) -> bool {
        let rest = &self.text[self.next..];
        let mut quoted = false;
        let mut escaped = false;
        for (index, &byte) in rest.iter().enumerate() {
            match byte {
                _ if escaped => escaped = false,
                b'\\' => escaped = true,
                b'"' => quoted = !quoted,
                _ if quoted => {}
                /*exn:library item*/
                b':' if index > 0 => return rest.get(index + 1) == Some(&b' '),
                b'{' if rest.get(index + 1) == Some(&b'}') => {}
                b':' | b',' | b'[' | b']' | b'{' | b'#' | b' ' | b'\x01' => return false,
                _ => {}
            }
        }
        false
    }
}
