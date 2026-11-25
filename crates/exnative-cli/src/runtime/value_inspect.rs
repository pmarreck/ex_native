struct ValueInspection {
    text: String,
    remaining: usize,
    printable_limit: usize,
}

impl ValueInspection {
    fn new(remaining: usize, printable_limit: usize) -> Self {
        Self {
            text: String::new(),
            remaining,
            printable_limit,
        }
    }

    fn sequence<T>(
        &mut self,
        open: &str,
        close: &str,
        items: impl Iterator<Item = T>,
        mut render: impl FnMut(&mut Self, T),
    ) {
        self.text.push_str(open);
        for (index, item) in items.enumerate() {
            if index > 0 {
                self.text.push_str(", ");
            }
            if self.remaining == 0 {
                self.text.push_str("...");
                break;
            }
            self.remaining -= 1;
            render(self, item);
        }
        self.text.push_str(close);
    }

    fn cons(
        &mut self,
        heads: usize,
        mut render_head: impl FnMut(&mut Self, usize),
        render_tail: impl FnOnce(&mut Self),
    ) {
        let mut visited = 0;
        self.sequence("[", "", 0..heads, |output, index| {
            render_head(output, index);
            visited += 1;
        });
        if visited == heads {
            self.text.push_str(" | ");
            let remaining = self.remaining;
            self.remaining = remaining.saturating_sub(1);
            render_tail(self);
            self.remaining = remaining;
        }
        self.text.push(']');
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
        self.text.push_str(&quote_bytes(&bytes, self.printable_limit));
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
