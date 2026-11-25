struct ValueInspection {
    text: String,
    remaining: usize,
    printable_limit: usize,
    layout: Option<InspectionLayout>,
}

impl ValueInspection {
    fn new(remaining: usize, printable_limit: usize, width: Option<usize>) -> Self {
        Self {
            text: String::new(),
            remaining,
            printable_limit,
            layout: width.map(InspectionLayout::new),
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

    fn binary(&mut self, rendered: &str) {
        if self.layout.is_some()
            && let Some(segments) = rendered
                .strip_prefix("<<")
                .and_then(|text| text.strip_suffix(">>"))
        {
            self.begin("<<", SectionStyle::Bitstring);
            for (index, segment) in segments.split(", ").enumerate() {
                if index > 0 {
                    self.separator(",");
                }
                self.text.push_str(segment);
            }
            self.end(">>");
        } else {
            self.text.push_str(rendered);
        }
    }

    fn ascii_list<T>(
        &mut self,
        items: impl Iterator<Item = T>,
        length: usize,
        code: impl Fn(T) -> Option<u8>,
    ) -> bool {
        if length == 0 {
            return false;
        }

        let bytes = items
            .take(self.printable_limit)
            .map(|item| code(item).filter(|byte| matches!(byte, 7..=13 | 27 | 32..=126)))
            .collect::<Option<Vec<_>>>();
        let Some(bytes) = bytes else {
            return false;
        };

        self.text.push_str("~c");
        self.text
            .push_str(&quote_bytes(&bytes, self.printable_limit));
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
