//! Read directives in source order. Definitions store unexpanded tokens,
//! so a replacement observes the macros visible where it is invoked.
mod expand;

use super::{BTreeMap, Result, Token};

type Lines = BTreeMap<usize, String>;

struct Definition<'a> {
    parameters: BTreeMap<&'a str, usize>,
    body: Vec<Token<'a>>,
}

#[derive(Default)]
struct Definitions<'a> {
    file: Option<&'a str>,
    module: Option<&'a str>,
    otp_release: Option<&'a str>,
    entries: BTreeMap<&'a str, BTreeMap<Option<usize>, Definition<'a>>>,
}

struct Branch<'a> {
    start: Token<'a>,
    parent: bool,
    alternate: bool,
    matched: bool,
}

// Keep the generated digits alive until parsing finishes. No allocation
// is needed for modules that do not use the LINE macro.
pub(super) fn line_numbers(input: &[Token<'_>]) -> Lines {
    if !input
        .iter()
        .any(|token| matches!(token.text, "LINE" | "include" | "include_lib"))
    {
        return Lines::new();
    }
    input
        .iter()
        .filter(|token| token.text == "?")
        .map(|t| (t.line, t.line.to_string()))
        .collect()
}

fn name(token: Token<'_>) -> Result<&str> {
    if token.variable() {
        Ok(token.text)
    } else {
        token
            .atom()
            .ok_or_else(|| token.error("expected Erlang macro name"))
    }
}

fn argument<'a>(form: &[Token<'a>]) -> Result<&'a str> {
    if let [_, _, open, id, close, _] = form
        && open.text == "("
        && close.text == ")"
    {
        return name(*id);
    }
    Err(form[1].error("expected one macro name"))
}

fn reserved(id: &str) -> bool {
    matches!(
        id,
        "MODULE"
            | "MODULE_STRING"
            | "FILE"
            | "LINE"
            | "FUNCTION_NAME"
            | "FUNCTION_ARITY"
            | "MACHINE"
            | "OTP_RELEASE"
            | "BEAM"
    )
}

impl<'a> Definitions<'a> {
    fn defined(&self, id: &str) -> bool {
        match id {
            "MODULE" | "MODULE_STRING" => self.module.is_some(),
            _ => reserved(id) || self.entries.contains_key(id),
        }
    }

    fn define(&mut self, form: &[Token<'a>]) -> Result<()> {
        let malformed = || form[1].error("malformed Erlang macro definition");
        let [_, _, open, id, rest @ .., close, _] = form else {
            return Err(malformed());
        };
        if open.text != "(" || close.text != ")" {
            return Err(malformed());
        }
        let key = name(*id)?;
        if reserved(key) {
            return Err(id.error("predefined Erlang macro"));
        }
        let mut parameters = BTreeMap::new();
        let mut index = 0;
        let mut eat = |text: &str| {
            if rest.get(index).is_some_and(|t| t.text == text) {
                index += 1;
                true
            } else {
                false
            }
        };
        let parametric = eat("(");
        if parametric && !eat(")") {
            loop {
                let param = rest.get(index).ok_or_else(malformed)?;
                if !param.variable() {
                    return Err(param.error("expected macro parameter"));
                }
                if parameters.insert(param.text, parameters.len()).is_some() {
                    return Err(param.error("duplicate macro parameter"));
                }
                index += 1;
                match rest.get(index).map(|t| t.text) {
                    Some(")") => {
                        index += 1;
                        break;
                    }
                    Some(",") => index += 1,
                    _ => return Err(malformed()),
                }
            }
        }
        if rest.get(index).is_none_or(|t| t.text != ",") {
            return Err(malformed());
        }
        let arity = parametric.then_some(parameters.len());
        let definition = Definition {
            parameters,
            body: rest[index + 1..].to_vec(),
        };
        if self
            .entries
            .entry(key)
            .or_default()
            .insert(arity, definition)
            .is_some()
        {
            return Err(id.error("redefined Erlang macro"));
        }
        Ok(())
    }
}

use std::cell::OnceCell;

pub(super) struct Header {
    quoted_id: String,
    id: String,
    text: String,
    lines: OnceCell<Lines>,
}

pub(super) fn storage(input: &[Token<'_>]) -> Vec<OnceCell<Header>> {
    // A bounded arena keeps slices borrowed by definitions valid across
    // subsequent includes, without leaking the contents between modules.
    if input
        .iter()
        .any(|t| matches!(t.text, "include" | "include_lib"))
    {
        std::iter::repeat_with(OnceCell::new).take(256).collect()
    } else {
        Vec::new()
    }
}

type Loader<'a> = dyn FnMut(Option<&str>, &str, bool) -> Result<(String, String)> + 'a;
struct Reader<'a, 'b> {
    definitions: Definitions<'a>,
    output: Vec<Token<'a>>,
    budget: usize,
    storage: std::slice::Iter<'a, OnceCell<Header>>,
    load: &'b mut Loader<'b>,
}

pub(super) fn preprocess<'a, 'b>(
    input: &[Token<'a>],
    lines: &'a Lines,
    storage: &'a [OnceCell<Header>],
    file: Option<&'a str>,
    otp_release: Option<&'a str>,
    load: &'b mut Loader<'b>,
) -> Result<Vec<Token<'a>>> {
    let mut reader = Reader {
        definitions: Definitions {
            file,
            otp_release,
            ..Definitions::default()
        },
        output: Vec::with_capacity(input.len()),
        budget: 1_000_000usize.saturating_add(input.len().saturating_mul(16)),
        storage: storage.iter(),
        load,
    };
    reader.forms(input, lines, 0)?;
    reader
        .output
        .push(*input.last().expect("lexer provides EOF"));
    Ok(reader.output)
}

impl<'a> Reader<'a, '_> {
    // Limit evaluation to explicit constant tests. Other guards require
    // the Erlang evaluator and must never silently select the else arm.
    fn condition(&mut self, form: &[Token<'a>], lines: &'a Lines) -> Result<bool> {
        let error = || form[1].error("unsupported Erlang conditional");
        let [_, _, open, condition @ .., close, _] = form else {
            return Err(error());
        };
        if open.text != "(" || close.text != ")" {
            return Err(error());
        }
        let mut expanded = vec![];
        self.definitions
            .expand(condition, lines, &mut self.budget, 0, &mut expanded)?;
        match expanded.as_slice() {
            [flag] if flag.text == "true" => Ok(true),
            [flag] if flag.text == "false" => Ok(false),
            [lhs, op, rhs] => {
                let a = lhs.text.parse::<u64>().map_err(|_| error())?;
                let b = rhs.text.parse::<u64>().map_err(|_| error())?;
                match op.text {
                    ">" => Ok(a > b),
                    ">=" => Ok(a >= b),
                    "<" => Ok(a < b),
                    "=<" => Ok(a <= b),
                    "==" | "=:=" => Ok(a == b),
                    "/=" | "=/=" => Ok(a != b),
                    _ => Err(error()),
                }
            }
            _ => Err(error()),
        }
    }

    fn include(&mut self, form: &[Token<'a>], depth: usize) -> Result<()> {
        let at = form[1];
        let invalid = || at.error("expected a literal Erlang header filename");
        let [_, _, left, path, right, _] = form else {
            return Err(invalid());
        };
        if left.text != "(" || right.text != ")" {
            return Err(invalid());
        }
        let name = path
            .text
            .strip_prefix('"')
            .and_then(|s| s.strip_suffix('"'))
            .filter(|s| !s.is_empty() && !s.contains(['\\', '"']))
            .ok_or_else(invalid)?;
        if depth >= 8 {
            return Err(at.error("Erlang include depth exceeded"));
        }
        let slot = self
            .storage
            .next()
            .ok_or_else(|| at.error("too many Erlang includes"))?;
        let (id, text) =
            (self.load)(at.header, name, at.text == "include_lib").map_err(|e| at.error(e))?;
        let header = slot.get_or_init(|| Header {
            quoted_id: quoted_file(&id),
            id,
            text,
            lines: OnceCell::new(),
        });
        let mut tokens =
            super::lex::tokens(&header.text).map_err(|e| format!("{}:{e}", header.id))?;
        for token in &mut tokens {
            token.header = Some(&header.id);
        }
        let lines = header.lines.get_or_init(|| line_numbers(&tokens));
        let previous = self.definitions.file.replace(&header.quoted_id);
        let result = self.forms(&tokens, lines, depth + 1);
        self.definitions.file = previous;
        result
    }

    fn forms(&mut self, input: &[Token<'a>], lines: &'a Lines, depth: usize) -> Result<()> {
        let (_, source) = input.split_last().expect("lexer provides EOF");
        let mut stack = Vec::new();
        let mut active = true;
        for form in source.split_inclusive(|token| token.ends_form) {
            let directive = if form.len() >= 2 && form[0].text == "-" {
                form[1].text
            } else {
                ""
            };
            if !form.last().unwrap().ends_form {
                return Err(form[0].error("unterminated Erlang form"));
            }
            match directive {
                "if" | "ifdef" | "ifndef" => {
                    let matched = if directive == "if" {
                        active && self.condition(form, lines)?
                    } else {
                        let id = argument(form)?;
                        active && self.definitions.defined(id) == (directive == "ifdef")
                    };
                    stack.push(Branch {
                        start: form[1],
                        parent: active,
                        matched,
                        alternate: false,
                    });
                    active = matched;
                }
                "elif" => {
                    let Some(branch) = stack.last_mut().filter(|b| !b.alternate) else {
                        return Err(form[1].error("unexpected -elif"));
                    };
                    active = branch.parent && !branch.matched && self.condition(form, lines)?;
                    branch.matched |= active;
                }
                "else" => {
                    let Some(branch) = stack.last_mut().filter(|b| !b.alternate && form.len() == 3)
                    else {
                        return Err(form[1].error("unexpected -else"));
                    };
                    branch.alternate = true;
                    active = branch.parent && !branch.matched;
                }
                "endif" => {
                    let Some(branch) = stack.pop().filter(|_| form.len() == 3) else {
                        return Err(form[1].error("unexpected -endif"));
                    };
                    active = branch.parent;
                }
                _ if !active => (),
                "include" | "include_lib" => self.include(form, depth)?,
                "define" => self.definitions.define(form)?,
                "undef" => {
                    let id = argument(form)?;
                    if reserved(id) {
                        return Err(form[1].error("cannot remove predefined Erlang macro"));
                    }
                    self.definitions.entries.remove(id);
                }
                _ => {
                    let start = self.output.len();
                    self.definitions
                        .expand(form, lines, &mut self.budget, 0, &mut self.output)?;
                    expand::resolve_caller(&mut self.output[start..])?;
                    if directive == "module"
                        && let [_, _, _, id, _, _] = &self.output[start..]
                    {
                        self.definitions.module = Some(id.text);
                    }
                }
            }
        }
        if let Some(branch) = stack.last() {
            return Err(branch.start.error("missing -endif"));
        }
        Ok(())
    }
}

#[test]
fn charge_argument_copies_before_expanding_them() {
    let input = super::lex::tokens("-define(TWICE(X), X X).").unwrap();
    let mut defs = Definitions::default();
    defs.define(&input[..input.len() - 1]).unwrap();
    let call = super::lex::tokens("?TWICE(1+2)").unwrap();
    let mut output = Vec::new();
    let lines = Lines::new();
    let err = defs
        .expand(&call, &lines, &mut 7, 0, &mut output)
        .unwrap_err();
    assert!(err.contains("token limit"), "{err}");
    assert!(output.is_empty());
}

pub(super) fn quoted_file(path: &str) -> String {
    let mut result = String::from("\"");
    for ch in path.chars() {
        match ch {
            '\\' => result.push_str("\\\\"),
            '"' => result.push_str("\\\""),
            '\n' => result.push_str("\\n"),
            '\r' => result.push_str("\\r"),
            '\t' => result.push_str("\\t"),
            _ => result.push(ch),
        }
    }
    result.push('"');
    result
}
