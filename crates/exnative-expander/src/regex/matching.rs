//! Execute regexes in user macros. Keep compiled programs in the evaluator
//! and only expose ordinary Elixir terms for the captures.

use super::{Compiled, compile, compile_options};
use exnative_eval::value::{Pattern, get};
use exnative_eval::{Evaluated, Host, Value, unsupported};
use std::rc::Rc;

use exnative_eval::Stop as RuntimeError;
use std::ffi::{c_int, c_void};
use std::ptr::{NonNull, null_mut};

type RegexProgram = Compiled;
include!("matching/pcre.rs");
include!("matching/scan.rs");

#[repr(u32)]
enum RegexProperty {
    AllOptions = 0,
    CaptureCount = 4,
    Newline = 20,
}

fn regex_allocation_error() -> RuntimeError {
    RuntimeError::Unsupported("PCRE2 allocation".into())
}
fn regex_metadata_error() -> RuntimeError {
    RuntimeError::Unsupported("PCRE2 metadata".into())
}
fn regex_info_error(code: c_int) -> RuntimeError {
    RuntimeError::Unsupported(format!("PCRE2 pattern information ({code})"))
}

impl Compiled {
    fn unicode_option(&self) -> bool {
        self.1 & 0x0008_0000 != 0
    }

    fn unsupported_utf_step() -> RuntimeError {
        RuntimeError::Unsupported(
            "(*UTF) byte step inside a character after an empty match during expansion".into(),
        )
    }

    fn pattern_pointer(&self) -> *const c_void {
        self.0.as_ptr()
    }

    fn execute_match<const JIT: bool>(
        &self,
        flags: u32,
        execute: impl Fn(u32, *mut c_void) -> c_int,
    ) -> Evaluated<Option<usize>> {
        // Expansion always uses the interpreter. Never turn a match
        // failure into a missing capture or a false predicate.
        match execute(flags, null_mut()) {
            -1 => Ok(None),
            n if n > 0 => Ok(Some(n as usize)),
            code => unsupported(format!("PCRE2 match failed ({code}) during expansion")),
        }
    }

    fn group(&self, name: &[u8]) -> Evaluated<Option<usize>> {
        let mut found = None;
        for (key, index) in self.capture_name_table()? {
            if key == name && found.replace(index).is_some() {
                return unsupported("duplicate regex capture name");
            }
        }
        Ok(found)
    }
}

impl RegexMatchData {
    fn first<'a>(&'a mut self, code: &Compiled, subject: &[u8]) -> Evaluated<Option<&'a [usize]>> {
        let count = code.match_count::<false>(subject, 0, 0, self)?;
        Ok(count.map(|n| self.offsets(n)))
    }
}

pub(crate) fn call(name: &str, args: &[Value]) -> Option<Evaluated<Value>> {
    match (name, args) {
        ("compile!", [Value::Binary(text)]) => Some(build(text, vec![])),
        ("compile!", [Value::Binary(text), Value::Binary(flags)]) => {
            Some(modifiers(flags).and_then(|opts| build(text, opts)))
        }
        ("compile!", [Value::Binary(text), Value::List { items, tail: None }]) => {
            Some(build(text, items.clone()))
        }
        ("scan" | "run" | "match?", [Value::Map(regex), rest @ ..]) if matches!(get(regex, &Value::atom("__struct__")), Some(Value::Atom(s)) if s == "Elixir.Regex") =>
        {
            let Value::Tuple(parts) = get(regex, &Value::atom("re_pattern"))? else {
                return None;
            };
            match parts.as_slice() {
                [Value::Atom(tag), _, _, _, Value::PatternRef(reference)]
                    if tag == "re_pattern" =>
                {
                    let Pattern::Regex(pattern) = &reference.kind else {
                        return None;
                    };
                    pattern.call("Elixir.Regex", name, rest)
                }
                // The literal sigil expansion can carry an export. Compile its
                // source locally, never deserialize bytes from the program.
                [
                    Value::Atom(tag),
                    _,
                    Value::Binary(source),
                    Value::List { items, tail: None },
                    _,
                ] if tag == "re_exported_pattern" => Some(
                    compile_options(items)
                        .and_then(|(flags, newline, _)| compile(source, flags, newline))
                        .and_then(|pattern| pattern.execute(name, rest)),
                ),
                _ => None,
            }
        }
        _ => None,
    }
}

fn modifiers(flags: &[u8]) -> Evaluated<Vec<Value>> {
    let mut options = Vec::new();
    for &flag in flags.iter().rev() {
        match flag {
            b's' => options.extend([
                Value::atom("dotall"),
                Value::tuple(vec![Value::atom("newline"), Value::atom("anycrlf")]),
            ]),
            b'u' => options.extend([Value::atom("unicode"), Value::atom("ucp")]),
            _ => options.push(Value::atom(match flag {
                b'i' => "caseless",
                b'm' => "multiline",
                b'x' => "extended",
                b'f' => "firstline",
                b'U' | b'r' => "ungreedy",
                _ => return unsupported("compile-time Regex.compile! modifier"),
            })),
        }
    }
    Ok(options)
}

fn build(text: &[u8], options: Vec<Value>) -> Evaluated<Value> {
    let (flags, newline, export) = compile_options(&options)?;
    if export {
        return unsupported("dynamic regex export during expansion");
    }
    let code = match compile(text, flags, newline) {
        // Literal validation uses an internal exception tag. Dynamic calls
        // must not expose that atom as an ErlangError to a macro's rescue.
        Err(RuntimeError::Raised { .. }) => {
            return unsupported("invalid Regex.compile! during expansion");
        }
        other => other?,
    };
    let pattern = Value::tuple(vec![
        Value::atom("re_pattern"),
        Value::Int(code.pattern_info(RegexProperty::CaptureCount)?.into()),
        // This field records the :unicode option, even when (*UTF)
        // independently puts PCRE2 in UTF mode.
        Value::Int(code.unicode_option().into()),
        Value::Int(code.crlf()?.into()),
        Value::pattern_ref(Pattern::Regex(Rc::new(code)))?,
    ]);
    Ok(Value::map(vec![
        (Value::atom("__struct__"), Value::atom("Elixir.Regex")),
        (Value::atom("source"), Value::Binary(text.to_vec())),
        (Value::atom("opts"), Value::list(options)),
        (Value::atom("re_pattern"), pattern),
    ]))
}

impl Host for Compiled {
    fn call(&self, module: &str, name: &str, args: &[Value]) -> Option<Evaluated<Value>> {
        (module == "Elixir.Regex").then(|| self.execute(name, args))
    }
}

impl Compiled {
    fn execute(&self, name: &str, args: &[Value]) -> Evaluated<Value> {
        let (subject, options) = match args {
            [Value::Binary(subject)] => (subject.as_slice(), &[][..]),
            [Value::Binary(subject), Value::List { items, tail: None }] if name != "match?" => {
                (subject.as_slice(), items.as_slice())
            }
            _ => return unsupported(format!("compile-time Regex.{name} arguments")),
        };
        let capture = self.selection(options)?;
        if name != "scan" {
            let mut data = RegexMatchData::new(self)?;
            let found = data.first(self, subject)?;
            if name == "match?" {
                return Ok(Value::boolean(found.is_some()));
            }
            return match found {
                Some(offsets) => capture.read(subject, offsets),
                None => Ok(Value::nil()),
            };
        }
        let mut rows = Vec::new();
        self.scan(subject, 0, |offsets| {
            if !matches!(capture, Selection::None) {
                rows.push(capture.read(subject, offsets)?);
            }
            Ok(())
        })?;
        Ok(Value::list(rows))
    }

    fn selection(&self, options: &[Value]) -> Evaluated<Selection> {
        if options.is_empty() {
            return Ok(Selection::All(0));
        }
        if let [Value::Tuple(pair)] = options
            && let [Value::Atom(key), value] = pair.as_slice()
            && key == "capture"
        {
            return match value {
                Value::Atom(s) if s == "all" => Ok(Selection::All(0)),
                Value::Atom(s) if s == "all_but_first" => Ok(Selection::All(1)),
                Value::Atom(s) if s == "first" => Ok(Selection::Groups(vec![Some(0)])),
                Value::Atom(s) if s == "none" => Ok(Selection::None),
                Value::List { items, tail: None } if items.is_empty() => Ok(Selection::None),
                Value::List { items, tail: None } => {
                    let mut groups = Vec::new();
                    for item in items {
                        groups.push(match item {
                            Value::Binary(name) => self.group(name)?,
                            Value::Int(n) if (0..=65535).contains(n) => Some(*n as usize),
                            _ => return unsupported("regex capture selector"),
                        });
                    }
                    Ok(Selection::Groups(groups))
                }
                _ => unsupported("regex capture option"),
            };
        }
        unsupported("compile-time regex match options")
    }
}

enum Selection {
    All(usize),
    Groups(Vec<Option<usize>>),
    None,
}

impl Selection {
    fn read(&self, subject: &[u8], offsets: &[usize]) -> Evaluated<Value> {
        let capture = |group: Option<usize>| -> Evaluated<Value> {
            let Some(pair) = group.and_then(|i| offsets.as_chunks::<2>().0.get(i)) else {
                return Ok(Value::Binary(vec![]));
            };
            if pair[0] == usize::MAX {
                return Ok(Value::Binary(vec![]));
            }
            let Some(bytes) = subject.get(pair[0]..pair[1]) else {
                return unsupported("invalid regex capture range");
            };
            Ok(Value::Binary(bytes.to_vec()))
        };
        let fields = match self {
            Self::All(first) => (*first..offsets.len() / 2)
                .map(Some)
                .map(capture)
                .collect::<Evaluated<_>>()?,
            Self::Groups(ids) => ids.iter().copied().map(capture).collect::<Evaluated<_>>()?,
            Self::None => Vec::new(),
        };
        Ok(Value::list(fields))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::regex::compile;
    use exnative_eval::Stop;

    #[test]
    fn exact_lengths_unset_groups_and_private_match_data() {
        let pattern = compile(b"(?<x>a)?(\0)", 0, false).unwrap();
        assert_eq!(
            pattern.pattern_info(RegexProperty::CaptureCount).unwrap(),
            2
        );
        assert_eq!(pattern.group(b"x").unwrap(), Some(1));
        assert_eq!(pattern.group(b"missing").unwrap(), None);
        assert_eq!(pattern.group(b"x\0other").unwrap(), None);
        let mut first = RegexMatchData::new(&pattern).unwrap();
        let mut second = RegexMatchData::new(&pattern).unwrap();
        let offsets = first.first(&pattern, b"a\0").unwrap().unwrap();
        assert_eq!(
            second.first(&pattern, b"\0").unwrap().unwrap(),
            &[0, 1, usize::MAX, usize::MAX, 0, 1]
        );
        assert_eq!(offsets, &[0, 2, 0, 1, 1, 2]);
        assert!(first.first(&pattern, b"x").unwrap().is_none());
    }

    #[test]
    fn inline_utf_changes_the_engine_but_not_the_otp_step() {
        let inline = compile(b"(*UTF)x*", 0, false).unwrap();
        assert!(matches!(
            inline.scan("éx".as_bytes(), 0, |_| Ok(())),
            Err(Stop::Unsupported(_))
        ));
        let unicode = compile(b"(*UTF)x*", 0x0008_0000, false).unwrap();
        let mut rows = Vec::new();
        unicode
            .scan("éx".as_bytes(), 0, |offsets| {
                rows.push(offsets.to_vec());
                Ok(())
            })
            .unwrap();
        assert_eq!(rows, [[0, 0], [2, 3], [3, 3]]);
    }

    #[test]
    fn errors_are_never_misses() {
        assert!(matches!(build(b"(", vec![]), Err(Stop::Unsupported(_))));
        let pattern = compile(b"(*UTF)(?J)(?<x>a)|(?<x>b)", 0, false).unwrap();
        assert!(pattern.group(b"x").is_err());
        let mut data = RegexMatchData::new(&pattern).unwrap();
        assert!(matches!(
            data.first(&pattern, b"\xff"),
            Err(Stop::Unsupported(_))
        ));
        let limited = compile(b"(*LIMIT_MATCH=1)(a+)+$", 0, false).unwrap();
        let mut data = RegexMatchData::new(&limited).unwrap();
        assert!(matches!(
            data.first(&limited, b"aaaaaaaaa!"),
            Err(Stop::Unsupported(_))
        ));
    }
}
