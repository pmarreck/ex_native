trait InspectionText {
    fn push_str(&mut self, text: &str);
}

impl InspectionText for Vec<u8> {
    fn push_str(&mut self, text: &str) {
        self.extend_from_slice(text.as_bytes());
    }
}

struct ValueInspection<'a> {
    sort_maps: bool,
    text: Vec<u8>,
    remaining: usize,
    #[allow(dead_code, reason = "only programs that print binaries or charlists read it")]
    printable_limit: usize,
    layout: Option<InspectionLayout>,
    #[allow(dead_code, reason = "only programs that print numbers, binaries or charlists read it")]
    modes: InspectModes,
    colors: &'a [(InspectColor, &'static str)],
    reset_color: &'static str,
    #[allow(dead_code, reason = "only programs with their own Inspect implementation read it")]
    custom_site: Option<usize>,
    /*exn:actor field*/
    colored: Vec<ColoredSection>,
}

impl<'a> ValueInspection<'a> {
    fn new(
        remaining: usize,
        printable_limit: usize,
        width: Option<usize>,
        modes: InspectModes,
        colors: &'a [(InspectColor, &'static str)],
        reset_color: &'static str,
        custom_site: Option<usize>,
    ) -> Self {
        Self {
            text: Vec::new(),
            sort_maps: false,
            remaining,
            printable_limit,
            layout: width.map(InspectionLayout::new),
            modes,
            colors,
            reset_color,
            custom_site,
            /*exn:no actor*/
            colored: Vec::new(),
        }
    }

    fn finish(self) -> Vec<u8> {
        if let Some(layout) = self.layout {
            layout.format(self.text, &self.colored)
        } else if self.colored.is_empty() {
            self.text
        } else {
            let mut painted = Vec::with_capacity(self.text.len());
            write_colored(
                &mut painted,
                &self.text,
                0,
                self.text.len(),
                &mut self.colored.as_slice(),
            );
            painted
        }
    }

    fn iso_date<T: std::fmt::Display>(&mut self, year: &T, month: &T, day: &T, sigil: bool) {
        use std::io::Write as _;

        if sigil {
            self.text.push_str("~D[");
            self.iso_date_part([year, month, day]);
            self.text.push(b']');
        } else {
            write!(self.text, "Date.new!({year}, {month}, {day})").unwrap();
        }
    }

    fn iso_time(&mut self, time: [i64; 5]) {
        self.text.push_str("~T[");
        self.iso_time_part(time);
        self.text.push(b']');
    }

    fn iso_naive_datetime<T: std::fmt::Display>(
        &mut self,
        date: [&T; 3],
        time: [i64; 5],
        sigil: bool,
    ) {
        use std::io::Write as _;

        if sigil {
            self.text.push_str("~N[");
            self.iso_datetime_parts(date, time);
            self.text.push(b']');
        } else {
            let [year, month, day] = date;
            let [hour, minute, second, microsecond, precision] = time;
            write!(
                self.text,
                "NaiveDateTime.new!({year}, {month}, {day}, {hour}, {minute}, {second}, {{{microsecond}, {precision}}})"
            )
            .unwrap();
        }
    }

    fn iso_datetime(
        &mut self,
        date: [&impl std::fmt::Display; 3],
        time: [i64; 5],
        sigil_year: bool,
        zone: &[u8],
        abbreviation: &[u8],
        offset: i64,
    ) {
        use std::io::Write as _;

        let utc = zone == b"Etc/UTC";
        let sigil = utc && sigil_year;
        self.text.push_str(if sigil { "~U[" } else { "#DateTime<" });
        self.iso_datetime_parts(date, time);
        if utc {
            self.text.push(b'Z');
        } else {
            let sign = if offset < 0 { '-' } else { '+' };
            let magnitude = offset.unsigned_abs();
            let hours = magnitude / 3600;
            let minutes = magnitude % 3600 / 60;
            write!(self.text, "{sign}{hours:02}:{minutes:02} ").unwrap();
            self.text.extend_from_slice(abbreviation);
            self.text.push(b' ');
            self.text.extend_from_slice(zone);
        }
        self.text.push(if sigil { b']' } else { b'>' });
    }

    fn iso_datetime_parts(&mut self, date: [&impl std::fmt::Display; 3], time: [i64; 5]) {
        self.iso_date_part(date);
        self.text.push(b' ');
        self.iso_time_part(time);
    }

    fn iso_date_part(&mut self, [year, month, day]: [&impl std::fmt::Display; 3]) {
        self.padded_decimal(year, 4);
        self.text.push(b'-');
        self.padded_decimal(month, 2);
        self.text.push(b'-');
        self.padded_decimal(day, 2);
    }

    fn iso_time_part(&mut self, [hour, minute, second, microsecond, precision]: [i64; 5]) {
        use std::io::Write as _;

        write!(self.text, "{hour:02}:{minute:02}:{second:02}").unwrap();
        if precision != 0 {
            let fraction = microsecond / 10_i64.pow(6 - precision as u32);
            let digits = precision as usize;
            write!(self.text, ".{fraction:0digits$}").unwrap();
        }
    }

    fn padded_decimal(&mut self, value: &impl std::fmt::Display, width: usize) {
        use std::io::Write as _;

        let start = self.text.len();
        write!(self.text, "{value}").unwrap();
        let digits = start + usize::from(self.text[start] == b'-');
        let end = self.text.len();
        let padding = width.saturating_sub(end - digits);
        if padding != 0 {
            self.text.resize(end + padding, b'0');
            self.text.copy_within(digits..end, digits + padding);
            self.text[digits..digits + padding].fill(b'0');
        }
    }

    fn paint(&mut self, color: InspectColor, render: impl FnOnce(&mut Self)) {
        let start = self.text.len();
        render(self);
        let end = self.text.len();
        if let Some((_, open)) = self.colors.iter().find(|(kind, _)| *kind == color) {
            debug_assert!(start < end);
            self.colored.push(ColoredSection {
                start,
                end,
                open,
                close: self.reset_color,
            });
        }
    }

    fn colored_text(&mut self, text: &str, color: InspectColor) {
        self.paint(color, |out| out.text.push_str(text));
    }

    fn version_requirement(&mut self, source: &[u8]) {
        self.text.push_str("Version.parse_requirement!(");
        self.paint(InspectColor::String, |out| {
            out.text.push(b'"');
            out.text.extend_from_slice(source);
            out.text.push(b'"');
        });
        self.text.push(b')');
    }

    fn begin(&mut self, open: &str, style: SectionStyle) {
        let start = self.text.len();
        self.colored_text(open, style.section_color());
        if let Some(layout) = &mut self.layout {
            layout.begin_container(style, start, self.text.len());
        }
    }

    fn end(&mut self, close: &str, style: SectionStyle) {
        let start = self.text.len();
        self.colored_text(close, style.section_color());
        if let Some(layout) = &mut self.layout {
            layout.end_section(start, self.text.len());
        }
    }

    fn separator(&mut self, prefix: &str, color: Option<InspectColor>) {
        if let Some(color) = color {
            self.colored_text(prefix, color);
        } else {
            self.text.push_str(prefix);
        }
        if let Some(layout) = &mut self.layout {
            layout.separate_at(self.text.len());
        }
        self.text.push(b' ');
    }

    fn begin_group(&mut self) {
        if let Some(layout) = &mut self.layout {
            layout.begin_group(self.text.len());
        }
    }

    fn document_break(&mut self, separator: &[u8], padding: u32) {
        let start = self.text.len();
        self.text.extend_from_slice(separator);
        if let Some(layout) = &mut self.layout {
            layout.group_break(start..self.text.len(), padding);
        }
    }

    fn end_group(&mut self) {
        let end = self.text.len();
        if let Some(layout) = &mut self.layout {
            layout.end_section(end, end);
        }
    }

    fn items<T>(
        &mut self,
        items: impl Iterator<Item = T>,
        color: InspectColor,
        mut render: impl FnMut(&mut Self, T),
    ) {
        for (index, item) in items.enumerate() {
            if index > 0 {
                self.separator(",", Some(color));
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
        let mut items = items.peekable();
        if matches!(style, SectionStyle::List | SectionStyle::Keywords) && items.peek().is_none() {
            self.colored_text("[]", InspectColor::List);
            return;
        }
        self.begin(open, style);
        self.items(items, style.section_color(), render);
        self.end(close, style);
    }

    fn cons(
        &mut self,
        heads: usize,
        mut render_head: impl FnMut(&mut Self, usize),
        render_tail: impl FnOnce(&mut Self),
    ) {
        let mut visited = 0;
        self.begin("[", SectionStyle::List);
        self.items(0..heads, InspectColor::List, |output, index| {
            render_head(output, index);
            visited += 1;
        });
        if visited == heads {
            self.separator(" |", None);
            let remaining = self.remaining;
            self.remaining = remaining.saturating_sub(1);
            render_tail(self);
            self.remaining = remaining;
        }
        self.end("]", SectionStyle::List);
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
            self.colored_text(
                &quote_bytes(prefix, self.printable_limit),
                InspectColor::String,
            );
        } else {
            self.segments(bytes.iter().map(|&byte| (u64::from(byte), 8)), bytes.len());
        }
    }

    fn segments(&mut self, bytes: impl Iterator<Item = (u64, usize)>, size: usize) {
        use std::io::Write as _;
        if size == 0 {
            self.colored_text("<<>>", InspectColor::Binary);
            return;
        }
        self.begin("<<", SectionStyle::Bitstring);
        for (index, (value, width)) in bytes.enumerate() {
            if index > 0 {
                self.separator(",", None);
            }
            if index >= self.remaining {
                self.text.push_str("...");
                break;
            }
            self.paint(InspectColor::Number, |out| match out.modes.radix {
                InspectRadix::Decimal => write!(out.text, "{value}").unwrap(),
                InspectRadix::Binary => write!(out.text, "0b{value:b}").unwrap(),
                InspectRadix::Octal => write!(out.text, "0o{value:o}").unwrap(),
                InspectRadix::Hex => write!(out.text, "0x{value:X}").unwrap(),
            });
            if width != 8 {
                write!(self.text, "::size({width})").unwrap();
            }
        }
        self.end(">>", SectionStyle::Bitstring);
        self.remaining = self.remaining.saturating_sub(size);
    }

    fn number_text(&mut self, digits: &str) {
        let magnitude = if let Some(magnitude) = digits.strip_prefix('-') {
            self.text.push(b'-');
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

        self.paint(InspectColor::Charlist, |out| {
            out.text.push_str("~c");
            out.text
                .push_str(&quote_bytes(text.as_bytes(), out.printable_limit));
            if length > out.printable_limit {
                out.text.push_str(" ++ ...");
            }
        });
        true
    }

    fn keyword(&mut self, atom: &str) {
        if atom == "Elixir" {
            self.colored_text("\"Elixir\":", InspectColor::Atom);
        } else {
            let literal = inspect_atom_value(atom);
            let label = literal
                .as_bytes()
                .strip_prefix(b":")
                .unwrap_or(literal.as_bytes());
            self.paint(InspectColor::Atom, |out| {
                out.text
                    .push_str(std::str::from_utf8(label).expect("atom inspection is UTF-8"));
                out.text.push(b':');
            });
        }
        self.text.push(b' ');
    }
}
