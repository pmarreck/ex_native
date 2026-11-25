struct ValueInspection {
    text: String,
    remaining: usize,
    printable_limit: usize,
    layout: Option<InspectionLayout>,
    modes: InspectModes,
}

impl ValueInspection {
    fn new(
        remaining: usize,
        printable_limit: usize,
        width: Option<usize>,
        modes: InspectModes,
    ) -> Self {
        Self {
            text: String::new(),
            remaining,
            printable_limit,
            layout: width.map(InspectionLayout::new),
            modes,
        }
    }

    fn finish(self) -> String {
        match self.layout {
            Some(layout) => layout.format(self.text),
            None => self.text,
        }
    }

    fn begin(&mut self, open: &str, style: SectionStyle) {
        let start = self.text.len();
        self.text.push_str(open);
        if let Some(layout) = &mut self.layout {
            layout.begin(style, start, self.text.len());
        }
    }

    fn end(&mut self, close: &str) {
        let start = self.text.len();
        self.text.push_str(close);
        if let Some(layout) = &mut self.layout {
            layout.end(start, self.text.len());
        }
    }

    fn separator(&mut self, prefix: &str) {
        self.text.push_str(prefix);
        if let Some(layout) = &mut self.layout {
            layout.separator(self.text.len());
        }
        self.text.push(' ');
    }

    fn items<T>(&mut self, items: impl Iterator<Item = T>, mut render: impl FnMut(&mut Self, T)) {
        for (index, item) in items.enumerate() {
            if index > 0 {
                self.separator(",");
            }
            if self.remaining == 0 {
                self.text.push_str("...");
                break;
            }
            self.remaining -= 1;
            render(self, item);
        }
    }

    fn sequence<T>(
        &mut self,
        open: &str,
        close: &str,
        style: SectionStyle,
        items: impl Iterator<Item = T>,
        render: impl FnMut(&mut Self, T),
    ) {
        self.begin(open, style);
        self.items(items, render);
        self.end(close);
    }

    fn cons(
        &mut self,
        heads: usize,
        mut render_head: impl FnMut(&mut Self, usize),
        render_tail: impl FnOnce(&mut Self),
    ) {
        let mut visited = 0;
        self.begin("[", SectionStyle::List);
        self.items(0..heads, |output, index| {
            render_head(output, index);
            visited += 1;
        });
        if visited == heads {
            self.separator(" |");
            let remaining = self.remaining;
            self.remaining = remaining.saturating_sub(1);
            render_tail(self);
            self.remaining = remaining;
        }
        self.end("]");
    }

    fn byte_string(&mut self, bytes: &[u8]) {
        let prefix = printable_prefix(bytes, self.printable_limit);
        let quoted = match self.modes.binaries {
            InspectBinaries::AsStrings => true,
            InspectBinaries::AsBinaries => false,
            InspectBinaries::Infer => {
                self.modes.radix == InspectRadix::Decimal
                    && utf8_items(prefix)
                        .take(self.printable_limit)
                        .all(|item| item.is_ok_and(printable_codepoint))
            }
        };
        if quoted {
            self.text
                .push_str(&quote_bytes(prefix, self.printable_limit));
        } else {
            self.segments(bytes.iter().map(|&byte| (u64::from(byte), 8)), bytes.len());
        }
    }

    fn segments(&mut self, bytes: impl Iterator<Item = (u64, usize)>, size: usize) {
        use std::fmt::Write as _;
        self.begin("<<", SectionStyle::Bitstring);
        for (index, (value, width)) in bytes.enumerate() {
            if index > 0 {
                self.separator(",");
            }
            if index >= self.remaining {
                self.text.push_str("...");
                break;
            }
            match self.modes.radix {
                InspectRadix::Decimal => write!(self.text, "{value}").unwrap(),
                InspectRadix::Binary => write!(self.text, "0b{value:b}").unwrap(),
                InspectRadix::Octal => write!(self.text, "0o{value:o}").unwrap(),
                InspectRadix::Hex => write!(self.text, "0x{value:X}").unwrap(),
            }
            if width != 8 {
                write!(self.text, "::size({width})").unwrap();
            }
        }
        self.end(">>");
        self.remaining = self.remaining.saturating_sub(size);
    }

    fn number_text(&mut self, digits: &str) {
        let magnitude = if let Some(magnitude) = digits.strip_prefix('-') {
            self.text.push('-');
            magnitude
        } else {
            digits
        };
        self.text.push_str(self.modes.radix.prefix());
        self.text.push_str(magnitude);
    }

    fn list_text<T>(
        &mut self,
        items: impl Iterator<Item = T>,
        length: usize,
        code: impl Fn(T) -> Option<char>,
    ) -> bool {
        if length == 0 || self.modes.charlists == InspectCharlists::AsLists {
            return false;
        }
        let text = items
            .take(self.printable_limit)
            .map(|item| {
                code(item).filter(|&point| {
                    self.modes.charlists == InspectCharlists::AsCharlists
                        || matches!(point, '\u{7}'..='\u{d}' | '\u{1b}' | ' '..='~')
                })
            })
            .collect::<Option<String>>();
        let Some(text) = text else {
            return false;
        };

        self.text.push_str("~c");
        self.text
            .push_str(&quote_bytes(text.as_bytes(), self.printable_limit));
        if length > self.printable_limit {
            self.text.push_str(" ++ ...");
        }
        true
    }

    fn keyword(&mut self, atom: &str) {
        if atom == "Elixir" {
            self.text.push_str("\"Elixir\": ");
        } else {
            let literal = inspect_atom_value(atom);
            let label = literal
                .as_bytes()
                .strip_prefix(b":")
                .unwrap_or(literal.as_bytes());
            self.text
                .push_str(std::str::from_utf8(label).expect("atom inspection is UTF-8"));
            self.text.push_str(": ");
        }
    }
}
