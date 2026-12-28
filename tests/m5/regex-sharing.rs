//! Exercise the generated runtime directly. The worker holding the last
//! reference is neither the compiling thread nor one of the matching threads.
#![allow(dead_code)]
use std::sync::{Arc as ExnShared, Barrier};
use std::thread;

#[derive(Debug)]
enum RuntimeError {
    RegexOptions,
    SystemLimit,
    RegexCompile(i32, usize),
    RegexLimit(String, &'static str),
    InvalidChardata,
    RegexPattern(String, usize),
    ExplicitRuntime(Vec<u8>),
}

fn escape_regex_sigil(_: &[u8]) -> String {
    panic!("unexpected regex diagnostic")
}

fn inspect_binary(_: &[u8]) -> String {
    panic!("unexpected regex diagnostic")
}

mod regex_runtime {
    use super::RuntimeError;
    include!("regex.rs");
    include!("pcre.rs");
    include!("regex_scan.rs");
    include!("scan.rs");
    include!("regex_jit.rs");
}
use regex_runtime::{RegexDisplay, RegexProgram};

fn exercise(workers: usize) {
    let original = {
        let source = Vec::from(b"^(?<key>[a-z]+)=(?<value>[0-9]+)$");
        RegexProgram::compile_dynamic(&source, 0, true, false, RegexDisplay::Sigil("")).unwrap()
    };
    let mut fast = original.clone();
    fast.jit().unwrap();
    let gate = Barrier::new(workers);
    thread::scope(|scope| {
        for worker in 0..workers {
            let (plain, jit, gate) = (&original, &fast, &gate);
            scope.spawn(move || {
                let input = if worker % 2 == 0 {
                    "a=123"
                } else {
                    "longname=5678"
                };
                let pos = input.find('=').unwrap();
                gate.wait();
                for _ in 0..12_500 {
                    let found = jit
                        .match_subject::<true>(input.as_bytes(), 0)
                        .unwrap()
                        .unwrap();
                    let ranges = jit.named_ranges(&found.captures(), None).unwrap();
                    assert_eq!(ranges, [Some(0..pos), Some(pos + 1..input.len())]);
                    assert_eq!(jit.is_match::<true>(b"a=?").unwrap(), "false");
                    assert_eq!(plain.is_match::<false>(input.as_bytes()).unwrap(), "true");
                }
            });
        }
    });
    thread::spawn(move || {
        assert_eq!(fast.is_match::<true>(b"final=1").unwrap(), "true");
        drop(fast);
    })
    .join()
    .unwrap();
}

fn main() {
    let inline =
        RegexProgram::compile(b"(*UTF)", 0, false, false, RegexDisplay::Sigil("")).unwrap();
    assert!(matches!(
        inline.scan_subject("é".as_bytes(), 0, |_| Ok(())),
        Err(RuntimeError::ExplicitRuntime(message)) if message.starts_with(b"unsupported (*UTF)")
    ));
    let start = Barrier::new(8);
    thread::scope(|scope| {
        for _ in 0..8 {
            scope.spawn(|| {
                let mut pattern =
                    RegexProgram::compile(b"^a$", 0, false, false, RegexDisplay::Sigil(""))
                        .unwrap();
                start.wait();
                pattern.jit().unwrap();
                assert_eq!(pattern.is_match::<true>(b"a").unwrap(), "true");
            });
        }
    });
    for workers in [1, 2, 4, 8] {
        exercise(workers);
    }
}
