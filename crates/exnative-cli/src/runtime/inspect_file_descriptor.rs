impl ValueInspection<'_> {
    fn raw_file_descriptor(&mut self, binary: bool, owner: &str, id: u64, read_ahead: usize) {
        self.sequence(
            "{",
            "}",
            SectionStyle::Flexible,
            0..3,
            |out, index| match index {
                0 => out.colored_text(":file_descriptor", InspectColor::Atom),
                1 => out.colored_text(
                    if binary {
                        ":prim_file"
                    } else {
                        ":raw_file_io_list"
                    },
                    InspectColor::Atom,
                ),
                2 if binary => out.raw_file_fields(owner, id, read_ahead),
                2 => out.raw_file_descriptor(true, owner, id, read_ahead),
                _ => unreachable!("file descriptor field"),
            },
        );
    }

    fn raw_file_fields(&mut self, owner: &str, id: u64, read_ahead: usize) {
        use std::io::Write as _;

        self.sequence("%{", "}", SectionStyle::Strict, 0..4, |out, index| {
            let key = ["handle", "owner", "r_buffer", "r_ahead_size"][index];
            out.keyword(key);
            match index {
                // The second component keeps these display identities distinct
                // from actor references, which use zero in that component.
                0 => write!(out.text, "#Reference<0.1.0.{id}>").unwrap(),
                1 => out.text.push_str(owner),
                2 => write!(out.text, "#Reference<0.1.1.{id}>").unwrap(),
                3 => match out.modes.radix {
                    InspectRadix::Decimal => out.number_text(&read_ahead.to_string()),
                    InspectRadix::Binary => out.number_text(&format!("{read_ahead:b}")),
                    InspectRadix::Octal => out.number_text(&format!("{read_ahead:o}")),
                    InspectRadix::Hex => out.number_text(&format!("{read_ahead:X}")),
                },
                _ => unreachable!("file descriptor metadata field"),
            }
        });
    }
}
