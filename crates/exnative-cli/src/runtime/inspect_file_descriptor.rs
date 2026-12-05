impl ValueInspection {
    fn raw_file_descriptor(&mut self, binary: bool, owner: &str, id: u64) {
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
                2 if binary => out.raw_file_fields(owner, id),
                2 => out.raw_file_descriptor(true, owner, id),
                _ => unreachable!("file descriptor field"),
            },
        );
    }

    fn raw_file_fields(&mut self, owner: &str, id: u64) {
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
                3 => out.number_text("0"),
                _ => unreachable!("file descriptor metadata field"),
            }
        });
    }
}
