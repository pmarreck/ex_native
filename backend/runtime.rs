// A process-local term arena. Generated functions use i32 handles; control
// flow, branches, evaluation order and calls live in the generated Wasm.
mod abi;
mod collection;
use collection::Scope;
mod integer;
#[cfg(feature = "promoted")]
type ExnShared<T> = Rc<T>;
mod pattern;
mod take;
include!(env!("FLOAT_SOURCE"));
use abi::Op;
use std::{cell::RefCell, cmp::Ordering, rc::Rc};

fn fail(message: &str) -> ! {
    eprintln!("Runtime error: {message}");
    std::process::exit(1)
}

#[derive(Clone)]
enum Term {
    Atom(Rc<str>),
    Text(Rc<str>),
    Int(i64),
    #[cfg(feature = "promoted")]
    Big(Rc<ibig::IBig>),
    Float(f64),
    Tuple(Vec<i32>),
    List(Vec<i32>),
}
use Term::*;
fn atom(name: &str) -> Term {
    Atom(name.into())
}
fn boolean(v: bool) -> Term {
    atom(if v { "true" } else { "false" })
}
fn text(value: impl Into<Rc<str>>) -> Term {
    Text(value.into())
}
impl Term {
    fn bytes(&self) -> usize {
        match self {
            #[cfg(feature = "promoted")]
            Big(i) => integer::bytes(i),
            Atom(s) | Text(s) => s.len(),
            List(v) | Tuple(v) => v.len() * 4,
            _ => 0,
        }
    }
    fn integer(&self) -> i64 {
        if let Int(i) = self {
            *i
        } else {
            fail("expected an integer")
        }
    }
    fn number(&self) -> f64 {
        match self {
            Int(i) => *i as f64,
            #[cfg(feature = "promoted")]
            Big(i) => integer::float(i),
            Float(f) => *f,
            _ => fail("expected a number"),
        }
    }
    fn string(&self) -> &str {
        if let Text(s) = self {
            s
        } else {
            fail("expected a UTF-8 string")
        }
    }
    fn fields(&self) -> &[i32] {
        match self {
            List(v) | Tuple(v) => v,
            _ => fail("expected a tuple or list"),
        }
    }
    fn rank(&self) -> u8 {
        match self {
            Int(_) | Float(_) => 0,
            #[cfg(feature = "promoted")]
            Big(_) => 0,
            Atom(_) => 1,
            Tuple(_) => 2,
            List(_) => 3,
            Text(_) => 4,
        }
    }
}
// i64::MAX rounds up to 2^63 in f64. Compare the integer
// parts first to avoid losing precision above 2^53.
fn compare_mixed(i: i64, f: f64) -> Ordering {
    if f >= -(i64::MIN as f64) {
        return Ordering::Less;
    }
    if f < i64::MIN as f64 {
        return Ordering::Greater;
    }
    i.cmp(&(f as i64))
        .then_with(|| 0.0f64.partial_cmp(&f.fract()).unwrap())
}
const OPERATIONS: usize = 500_000;
const TERM_LIMIT: usize = 200_001;
const BYTE_LIMIT: usize = 16 * 1024 * 1024;
struct Arena {
    frames: Vec<Scope>,
    interval: usize,
    takes: Vec<take::Take>,
    terms: Vec<Term>,
    fuel: usize,
    work: collection::Work,
    bytes: usize,
}
impl Arena {
    fn get(&self, i: i32) -> &Term {
        &self.terms[i as usize]
    }
    fn save(&mut self, t: Term) -> i32 {
        self.bytes += t.bytes();
        if self.terms.len() >= TERM_LIMIT || self.bytes > BYTE_LIMIT {
            fail("program exceeded the term memory limit")
        }
        self.terms.push(t);
        self.terms.len() as i32 - 1
    }
    fn compare(&self, a: i32, b: i32, strict: bool, depth: u32) -> Ordering {
        if depth > 80 {
            fail("comparison nested too deeply")
        }
        let (x, y) = (self.get(a), self.get(b));
        match (x, y) {
            (Int(i), Int(j)) => i.cmp(j),
            #[cfg(feature = "promoted")]
            (Big(i), Big(j)) => i.cmp(j),
            #[cfg(feature = "promoted")]
            (Big(i), Int(j)) => i.as_ref().cmp(&ibig::IBig::from(*j)),
            #[cfg(feature = "promoted")]
            (Int(i), Big(j)) => ibig::IBig::from(*i).cmp(j.as_ref()),
            #[cfg(feature = "promoted")]
            (Big(i), Float(f)) => integer::compare_float(i, *f, strict),
            #[cfg(feature = "promoted")]
            (Float(f), Big(i)) => integer::compare_float(i, *f, strict).reverse(),
            (Int(_), Float(_)) if strict => Ordering::Less,
            (Float(_), Int(_)) if strict => Ordering::Greater,
            (Int(i), Float(f)) => compare_mixed(*i, *f),
            (Float(f), Int(i)) => compare_mixed(*i, *f).reverse(),
            (Float(i), Float(j)) => i.partial_cmp(j).unwrap(),
            (Text(s), Text(t)) | (Atom(s), Atom(t)) => s.cmp(t),
            (Tuple(s), Tuple(t)) if s.len() != t.len() => s.len().cmp(&t.len()),
            (Tuple(s), Tuple(t)) | (List(s), List(t)) => {
                for (&u, &v) in s.iter().zip(t) {
                    let c = self.compare(u, v, strict, depth + 1);
                    if c != Ordering::Equal {
                        return c;
                    }
                }
                s.len().cmp(&t.len())
            }
            _ => x.rank().cmp(&y.rank()),
        }
    }
    fn render(&self, id: i32, inspect: bool, depth: u32, out: &mut String) {
        use std::fmt::Write;
        if depth > 64 || out.len() > 131072 {
            fail("output too large or too deeply nested")
        }
        match self.get(id) {
            Atom(s) if !inspect && &**s == "nil" => {}
            Atom(s) if !inspect || matches!(&**s, "nil" | "true" | "false") => out.push_str(s),
            Atom(s) if s.starts_with("Elixir.") => out.push_str(&s[7..]),
            Atom(s) => {
                out.push(':');
                out.push_str(s)
            }
            #[cfg(feature = "promoted")]
            Big(i) => write!(out, "{i}").unwrap(),
            Int(i) => write!(out, "{i}").unwrap(),
            Float(f) => with_float_text(*f, |s| out.push_str(std::str::from_utf8(s).unwrap())),
            Text(s) if inspect => quoted(s, out),
            Text(s) => out.push_str(s),
            List(v) if !inspect => {
                for &item in v {
                    match self.get(item) {
                        Int(i) => out.push(
                            u32::try_from(*i)
                                .ok()
                                .and_then(char::from_u32)
                                .unwrap_or_else(|| fail("invalid character")),
                        ),
                        Text(_) | List(_) => self.render(item, false, depth + 1, out),
                        _ => fail("invalid character list"),
                    }
                }
            }
            Tuple(_) if !inspect => fail("cannot convert a tuple to text"),
            List(v)
                if !v.is_empty()
                    && v.iter()
                        .all(|&id| matches!(self.get(id), Int(7..=13 | 27 | 32..=126))) =>
            {
                out.push_str("~c");
                let chars: String = v
                    .iter()
                    .map(|&id| self.get(id).integer() as u8 as char)
                    .collect();
                quoted(&chars, out)
            }
            List(v) | Tuple(v) => {
                if v.len() > 200 {
                    fail("inspection of more than 200 elements is unsupported")
                }
                let (open, close) = if matches!(self.get(id), Tuple(_)) {
                    ('{', '}')
                } else {
                    ('[', ']')
                };
                out.push(open);
                for (i, &item) in v.iter().enumerate() {
                    if i != 0 {
                        out.push_str(", ")
                    }
                    self.render(item, true, depth + 1, out);
                }
                out.push(close);
            }
        }
    }
    fn operate(&mut self, a: i32, b: i32, op: Op) -> i32 {
        if !matches!(op, Op::Enter | Op::Leave | Op::KeepState) {
            self.fuel = self
                .fuel
                .checked_sub(1)
                .unwrap_or_else(|| fail("operation limit exceeded"));
        }
        let bits = (a as u32 as u64) | ((b as u32 as u64) << 32);
        let x = || self.get(a);
        let y = || self.get(b);
        let value = match op {
            Op::Tick => {
                if b == 0 {
                    return a;
                }
                if self.frames.is_empty() {
                    self.interval = b as usize;
                    self.frames.push(Scope::new(self));
                }
                let frame = self.frames.last_mut().unwrap();
                return frame.keep(&mut self.terms, &mut self.bytes, &mut self.work, a);
            }
            Op::Enter => {
                self.frames.push(Scope::new(self));
                return a;
            }
            Op::Leave => {
                let mut frame = self.frames.pop().expect("active call");
                return frame.keep(&mut self.terms, &mut self.bytes, &mut self.work, a);
            }
            Op::StartTake => {
                let n = x().integer();
                self.takes.push(take::Take::new(n, self));
                return i32::from(n != 0);
            }
            Op::TakeBatch => {
                let pending = self.takes.last_mut().expect("active stream");
                return i32::from(pending.accept(&self.terms[a as usize]));
            }
            Op::KeepState => {
                let pending = self.takes.last_mut().expect("active stream");
                return pending.keep(&mut self.terms, &mut self.bytes, &mut self.work, a, false);
            }
            Op::FinishTake => {
                let mut pending = self.takes.pop().expect("active stream");
                pending.keep(&mut self.terms, &mut self.bytes, &mut self.work, 0, true);
                pending.finish()
            }
            Op::JoinList => {
                let separator = y().string();
                let mut out = String::new();
                for (i, &v) in x().fields().iter().enumerate() {
                    if i > 0 {
                        out.push_str(separator);
                    }
                    self.render(v, false, 0, &mut out);
                }
                text(out)
            }
            Op::Fail => fail("no matching clause or pattern"),
            Op::Int => Int(bits as i64),
            Op::Float => Float(f64::from_bits(bits)),
            Op::Binary | Op::Atom => {
                let n = a as usize;
                if n > 65536 {
                    fail("literal too long")
                }
                // Wasm instances are single-threaded. The generator fills
                // exactly this prefix immediately before calling us.
                let bytes = unsafe { std::slice::from_raw_parts(space(), n) };
                let s = std::str::from_utf8(bytes).unwrap_or_else(|_| fail("non-UTF-8 literal"));
                if matches!(op, Op::Atom) {
                    atom(s)
                } else {
                    text(s)
                }
            }
            Op::Args => List(
                std::env::args()
                    .skip(1)
                    .map(|s| self.save(text(s)))
                    .collect(),
            ),
            Op::List => List(vec![]),
            Op::Tuple => Tuple(vec![]),
            Op::Append => {
                // Only Body::collection emits Append. Its fresh container
                // cannot be observed until the last element has been added.
                let (Tuple(v) | List(v)) = &mut self.terms[a as usize] else {
                    fail("invalid collection")
                };
                self.bytes += 4;
                if self.bytes > BYTE_LIMIT {
                    fail("program exceeded the term memory limit")
                }
                v.push(b);
                return a;
            }
            Op::Item => {
                return *x()
                    .fields()
                    .get(b as usize)
                    .unwrap_or_else(|| fail("element out of bounds"));
            }
            Op::Rest => List(
                x().fields()
                    .get(b as usize..)
                    .unwrap_or_else(|| fail("empty list"))
                    .to_vec(),
            ),
            Op::ExactLength | Op::MinLength => {
                return if let List(v) = x() {
                    i32::from(if matches!(op, Op::ExactLength) {
                        v.len() == b as usize
                    } else {
                        v.len() >= b as usize
                    })
                } else {
                    0
                };
            }
            Op::Truth => return i32::from(!matches!(x(),Atom(s) if matches!(&**s,"false"|"nil"))),
            Op::Not => boolean(match x() {
                Atom(s) if &**s == "true" => false,
                Atom(s) if &**s == "false" => true,
                _ => fail("expected a boolean"),
            }),
            Op::Print | Op::Inspect | Op::Stringify => {
                let mut out = String::new();
                self.render(a, matches!(op, Op::Inspect), 0, &mut out);
                if matches!(op, Op::Print) {
                    if b & 1 != 0 {
                        out.push('\n')
                    }
                    if b & 2 != 0 {
                        eprint!("{out}")
                    } else {
                        print!("{out}")
                    }
                    atom("ok")
                } else {
                    text(out)
                }
            }
            Op::Join => text(format!("{}{}", x().string(), y().string())),
            Op::Parse => integer::parse(x().string()),
            Op::Format => text(integer::format(x())),
            #[cfg(feature = "sine")]
            Op::Sin => Float(core_math_rs::sin(x().number())),
            #[cfg(not(feature = "sine"))]
            Op::Sin => fail("sine was not linked"),
            #[cfg(feature = "cosine")]
            Op::Cos => Float(core_math_rs::cos(x().number())),
            #[cfg(not(feature = "cosine"))]
            Op::Cos => fail("cosine was not linked"),
            Op::Sqrt => Float(x().number().sqrt()),
            Op::Neg | Op::Abs => match x() {
                Float(f) => Float(if matches!(op, Op::Abs) { f.abs() } else { -f }),
                t => integer::unary(op, t),
            },
            Op::Add | Op::Sub | Op::Mul if matches!(x(), Float(_)) || matches!(y(), Float(_)) => {
                let (l, r) = (x().number(), y().number());
                Float(match op {
                    Op::Add => l + r,
                    Op::Sub => l - r,
                    _ => l * r,
                })
            }
            Op::Ratio => Float(x().number() / y().number()),
            Op::Add | Op::Sub | Op::Mul | Op::Div | Op::Rem => integer::binary(op, x(), y()),
            Op::Eq | Op::Ne | Op::StrictEq | Op::StrictNe | Op::Lt | Op::Le | Op::Gt | Op::Ge => {
                let c = self.compare(a, b, matches!(op, Op::StrictEq | Op::StrictNe), 0);
                boolean(match op {
                    Op::Eq | Op::StrictEq => c.is_eq(),
                    Op::Ne | Op::StrictNe => c.is_ne(),
                    Op::Lt => c.is_lt(),
                    Op::Le => c.is_le(),
                    Op::Gt => c.is_gt(),
                    _ => c.is_ge(),
                })
            }
            Op::Match => boolean(pattern::matches(x().string(), y().string())),
        };
        if matches!(value,Float(f) if !f.is_finite()) {
            fail("invalid floating point operation")
        }
        self.save(value)
    }
}
thread_local! {
    static HEAP: RefCell<Arena> = RefCell::new(Arena {
        frames: vec![],
        interval: 0,
        takes: vec![],
        terms: vec![atom("nil")],
        fuel: OPERATIONS,
        // Allow 16 scanned handles per operation across the whole run.
        work: collection::Work(16 * OPERATIONS),
        bytes: 0,
    });
}
static mut BUFFER: [u8; 65536] = [0; 65536];
#[unsafe(no_mangle)]
pub extern "C" fn space() -> *mut u8 {
    (&raw mut BUFFER).cast()
}
#[unsafe(no_mangle)]
pub extern "C" fn term(a: i32, b: i32, tag: i32) -> i32 {
    HEAP.with_borrow_mut(|h| h.operate(a, b, Op::try_from(tag).unwrap()))
}
// The linker replaces only this function body. Every generated Elixir
// function takes a handle to its argument tuple and returns a term handle.
#[unsafe(no_mangle)]
#[inline(never)]
pub extern "C" fn program_entry(args: i32) -> i32 {
    std::hint::black_box(args)
}
fn main() {
    let _ = program_entry(0);
}

fn quoted(s: &str, out: &mut String) {
    use std::fmt::Write;
    out.push('"');
    let mut chars = s.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '\u{7}' => out.push_str("\\a"),
            '\u{8}' => out.push_str("\\b"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\u{b}' => out.push_str("\\v"),
            '\u{c}' => out.push_str("\\f"),
            '\r' => out.push_str("\\r"),
            '\u{1b}' => out.push_str("\\e"),
            '\u{7f}' => out.push_str("\\d"),
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '#' if chars.peek() == Some(&'{') => out.push_str("\\#"),
            c if c.is_control() => write!(out, "\\x{:02X}", c as u32).unwrap(),
            c => out.push(c),
        }
    }
    out.push('"')
}
