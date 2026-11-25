#[derive(PartialEq)]
enum RegexInspectOption {
    Atom(&'static str),
    NewlineAnyCrlf,
    Other,
}

fn regex_modifiers(options: impl Iterator<Item = RegexInspectOption>) -> Option<String> {
    use RegexInspectOption::*;
    let mut options = options.peekable();
    let mut modifiers = Vec::new();
    while let Some(option) = options.next() {
        modifiers.push(match option {
            Atom("dotall") if options.next_if_eq(&NewlineAnyCrlf).is_some() => 's',
            Atom("unicode") if options.next_if_eq(&Atom("ucp")).is_some() => 'u',
            Atom("caseless") => 'i',
            Atom("extended") => 'x',
            Atom("firstline") => 'f',
            Atom("ungreedy") => 'U',
            Atom("multiline") => 'm',
            Atom("export") => 'E',
            _ => return None,
        });
    }
    Some(modifiers.into_iter().rev().collect())
}
