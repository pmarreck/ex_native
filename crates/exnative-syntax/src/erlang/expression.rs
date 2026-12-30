//! Pratt parser for patterns, guards and ordinary expressions. Keep
//! Erlang's precedence and operator spelling independent of Elixir's.
use super::{Mode, Parser, Result, Term, Token};

pub(super) use super::builtins::builtin;

// Erlang returns the right operand verbatim. Only an invalid left operand
// raises {badarg, Value}. The case evaluates it once and keeps the generated
// binding separate from names in user expressions.
fn short_circuit(op: Token<'_>, left: Term, right: Term) -> Term {
    let (skip, take) = match op.text {
        "andalso" => ("false", "true"),
        "orelse" => ("true", "false"),
        _ => unreachable!("short-circuit operator"),
    };
    let invalid = Term::call(
        Term::atom("invalid_operand"),
        op.meta(),
        Term::atom("Elixir.ExNative.Erlang"),
    );
    let reason = Term::tuple(vec![Term::atom("badarg"), invalid.clone()]);
    let error = op.remote(Term::atom("erlang"), "error", vec![reason]);
    let clause = |head, body| op.call("->", vec![Term::list(vec![head]), body]);
    let cases = Term::list(vec![
        clause(Term::atom(skip), Term::atom(skip)),
        clause(Term::atom(take), right),
        clause(invalid, error),
    ]);
    op.call("case", vec![left, Term::keywords(vec![("do", cases)])])
}

fn infix(text: &str) -> Option<(u8, u8, &str)> {
    Some(match text {
        "=" => (1, 1, "="),
        "!" => (1, 1, "!"),
        "orelse" => (2, 2, "or"),
        "andalso" => (3, 3, "and"),
        "==" | ">" | ">=" | "<" => (4, 5, text),
        "=:=" => (4, 5, "==="),
        "=/=" => (4, 5, "!=="),
        "/=" => (4, 5, "!="),
        "=<" => (4, 5, "<="),
        "++" | "--" => (5, 5, text),
        "bxor" | "bor" | "bsl" | "bsr" | "or" | "xor" => (6, 7, text),
        "band" | "and" => (7, 8, text),
        "+" | "-" => (6, 7, text),
        "*" | "/" | "rem" | "div" => (7, 8, text),
        _ => return None,
    })
}

pub(super) fn is_reserved_var(name: &str) -> bool {
    name.starts_with("__") && name.ends_with("__")
}

impl<'a> Parser<'a> {
    pub(super) fn expression(&mut self, minimum: u8, mode: Mode) -> Result<Term> {
        if self.depth >= 128 {
            return Err(self.peek().error("Erlang expression nested too deeply"));
        }
        self.depth += 1;
        let mut left = self.primary(mode)?;
        let mut chain = 0;
        while !self.peek().text.is_empty() {
            let op = self.peek();
            chain += 1;
            if chain > 128 {
                return Err(op.error("Erlang operator chain too long"));
            }
            if op.text == "#" && mode == Mode::Value {
                self.take()?;
                left = if self.eat("{") {
                    self.update_map(op, left)?
                } else {
                    self.record_update(op, left)?
                };
                continue;
            }
            let Some((precedence, next, name)) = infix(op.text) else {
                break;
            };
            if precedence < minimum {
                break;
            }
            if op.text == "=" && mode == Mode::Value {
                return Err(op.error("Erlang match must be a standalone statement"));
            }
            self.take()?;
            let right = self.expression(next, mode)?;
            // Guard failures fall through to the next clause. Keep those
            // expressions in guard form instead of introducing a case.
            if !self.in_guard && matches!(op.text, "andalso" | "orelse") {
                left = short_circuit(op, left, right);
                continue;
            }
            if matches!(
                op.text,
                "band" | "bor" | "bxor" | "bsl" | "bsr" | "and" | "or" | "xor"
            ) {
                left = op.remote(Term::atom("erlang"), name, vec![left, right]);
                continue;
            }
            left = if name == "!" {
                op.remote(Term::atom("erlang"), "send", vec![left, right])
            } else {
                op.call(name, vec![left, right])
            };
        }
        self.depth -= 1;
        Ok(left)
    }

    fn primary(&mut self, mode: Mode) -> Result<Term> {
        let t = self.take()?;
        match t.text {
            "(" => {
                let value = self.expression(0, mode)?;
                self.require(")")?;
                Ok(value)
            }
            "{" => Ok(t.call("{}", self.arguments("}", mode)?)),
            "[" => self.list_expr(t, mode),
            "<<" => self.binary(t, mode),
            "#" if self.eat("{") => self.map(t, mode),
            "#" => self.record_literal(t, mode),
            "begin" if mode == Mode::Value => {
                let value = self.sequence()?;
                self.require("end")?;
                Ok(value)
            }
            "catch" if mode == Mode::Value => self.caught(t),
            "fun" if mode == Mode::Value => self.anonymous(t),
            "case" | "if" | "try" | "receive" if mode == Mode::Value => self.branch(t),
            "bnot" => Ok(t.remote(
                Term::atom("erlang"),
                "bnot",
                vec![self.expression(8, mode)?],
            )),
            "not" | "+" | "-" => Ok(t.call(t.text, vec![self.expression(8, mode)?])),
            s if s.starts_with('$') => self.char_literal(t),
            s if s.starts_with('"') => self.string(t),
            s if s.as_bytes()[0].is_ascii_digit() => self.number(t),
            _ if t.variable() => {
                if is_reserved_var(t.text) {
                    return Err(t.error("reserved quoted variable name"));
                }
                let var = Term::call(Term::atom(t.text), t.meta(), Term::atom("nil"));
                if mode == Mode::Pattern {
                    return Ok(self.pattern_variable(t, var));
                }
                if self.eat("(") {
                    let args = self.arguments(")", Mode::Value)?;
                    if let Some((name, helper, arity)) = &self.recursive
                        && t.text == name
                    {
                        if *arity != args.len() || self.bound.contains(name) {
                            return Err(t.error("invalid or shadowed recursive call"));
                        }
                        return Ok(t.call(helper, args));
                    }
                    return Ok(Term::call(
                        t.call(".", vec![var]),
                        t.meta(),
                        Term::list(args),
                    ));
                }
                if mode == Mode::Value && self.peek().text == ":" && self.is_remote() {
                    self.remote_call(t, var)
                } else {
                    Ok(var)
                }
            }
            _ => {
                let name = t
                    .atom()
                    .ok_or_else(|| t.error("expected an Erlang expression"))?;
                let atom = Term::atom(name);
                if self.peek().text == ":" && self.is_remote() {
                    self.remote_call(t, atom)
                } else if self.eat("(") {
                    let args = self.arguments(")", Mode::Value)?;
                    if builtin(name, args.len()) {
                        Ok(t.remote(Term::atom("erlang"), name, args))
                    } else {
                        self.calls.entry((name.to_owned(), args.len())).or_insert(t);
                        Ok(t.call(name, args))
                    }
                } else {
                    Ok(atom)
                }
            }
        }
    }

    fn is_remote(&self) -> bool {
        self.tokens
            .get(self.index + 1)
            .and_then(Token::atom)
            .is_some()
            && self
                .tokens
                .get(self.index + 2)
                .is_some_and(|next| next.text == "(")
    }

    fn remote_call(&mut self, t: Token<'_>, receiver: Term) -> Result<Term> {
        self.require(":")?;
        let function = self.name()?;
        self.require("(")?;
        let args = self.arguments(")", Mode::Value)?;
        // OTP inlines maps:size/1 to the map_size guard BIF.
        if receiver == Term::atom("maps") && function == "size" && args.len() == 1 {
            return Ok(t.remote(Term::atom("erlang"), "map_size", args));
        }
        Ok(t.remote(receiver, &function, args))
    }

    fn list_expr(&mut self, t: Token<'_>, mode: Mode) -> Result<Term> {
        if self.eat("]") {
            return Ok(Term::list(vec![]));
        }
        let first = self.expression(0, mode)?;
        if mode == Mode::Value && self.eat("||") {
            let mut clauses = Vec::new();
            loop {
                let start = self.peek();
                let left = self.expression(0, Mode::Value)?;
                let arrow = self.peek();
                if self.eat("<-") {
                    clauses.push(arrow.call("<-", vec![left, self.expression(0, Mode::Value)?]));
                } else if arrow.text == "<=" {
                    clauses.push(self.bit_generator_clause(left, arrow)?);
                } else {
                    clauses.push(super::filters::filter(start, left));
                }
                if self.eat("]") {
                    break;
                }
                self.require(",")?;
            }
            clauses.push(Term::keywords(vec![("do", first)]));
            return Ok(t.call("for", clauses));
        }
        let mut values = vec![first];
        while self.eat(",") {
            values.push(self.expression(0, mode)?);
        }
        let bar = self.peek();
        if self.eat("|") {
            let last = values.pop().ok_or_else(|| bar.error("missing list head"))?;
            let tail = self.expression(0, mode)?;
            values.push(bar.call("|", vec![last, tail]));
        }
        self.require("]")?;
        Ok(Term::list(values))
    }

    fn map(&mut self, t: Token<'_>, mode: Mode) -> Result<Term> {
        let mut pairs = Vec::new();
        if !self.eat("}") {
            loop {
                let key = self.expression(0, Mode::Value)?;
                let key = if mode == Mode::Pattern
                    && matches!(&key,Term::Tuple(parts) if matches!(parts.as_slice(),[Term::Atom(_),_,Term::Atom(_)]))
                {
                    t.call("^", vec![key])
                } else {
                    key
                };
                self.require(if mode == Mode::Pattern { ":=" } else { "=>" })?;
                pairs.push(Term::tuple(vec![key, self.expression(0, mode)?]));
                if self.eat("}") {
                    break;
                }
                self.require(",")?;
            }
        }
        Ok(t.call("%{}", pairs))
    }

    fn binary(&mut self, t: Token<'_>, mode: Mode) -> Result<Term> {
        let mut fields = self.segments(mode)?;
        if self.eat("||") {
            if mode != Mode::Value || fields.len() != 1 {
                return Err(t.error("invalid Erlang binary comprehension"));
            }
            return self.binary_generator(t, fields.remove(0));
        }
        self.require(">>")?;
        Ok(t.call("<<>>", fields))
    }

    pub(super) fn segments(&mut self, mode: Mode) -> Result<Vec<Term>> {
        let mut fields = Vec::new();
        if self.peek().text != ">>" {
            loop {
                let is_string = self.peek().text.starts_with('"');
                let raw_value = self.expression(8, mode)?;
                let token = self.peek();
                let size = if self.eat(":") {
                    Some(token.call("size", vec![self.expression(8, Mode::Value)?]))
                } else {
                    None
                };
                let kind = if self.eat("/") {
                    let name = self.take()?;
                    if !matches!(
                        name.text,
                        "integer" | "binary" | "bitstring" | "utf8" | "bits" | "little" | "big"
                    ) {
                        return Err(name.error("unsupported Erlang bit syntax"));
                    }
                    Some(Term::call(
                        Term::atom(if name.text == "bits" {
                            "bitstring"
                        } else {
                            name.text
                        }),
                        name.meta(),
                        Term::atom("nil"),
                    ))
                } else {
                    None
                };
                let value = if is_string && let Term::List { items, tail: None } = &raw_value {
                    let mut bytes = Vec::with_capacity(items.len());
                    let is_utf8 = matches!(&kind, Some(Term::Tuple(p)) if matches!(p.first(), Some(Term::Atom(a)) if a == "utf8"));
                    for item in items {
                        let Term::Integer(crate::term::Integer::Small(code)) = item else {
                            return Err(token.error("unsupported Erlang string bitstring segment"));
                        };
                        if is_utf8 {
                            let Some(ch) = u32::try_from(*code).ok().and_then(char::from_u32)
                            else {
                                return Err(token.error("invalid utf8 codepoint in bitstring"));
                            };
                            let mut buf = [0u8; 4];
                            bytes.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
                        } else {
                            bytes.push(*code as u8);
                        }
                    }
                    Term::Binary(bytes)
                } else {
                    raw_value
                };
                let spec = match (kind, size) {
                    (Some(kind), Some(size)) => Some(token.call("-", vec![kind, size])),
                    (kind, size) => kind.or(size),
                };
                fields.push(match spec {
                    Some(spec) => token.call("::", vec![value, spec]),
                    None => value,
                });
                if matches!(self.peek().text, ">>" | "||") {
                    break;
                }
                self.require(",")?;
            }
        }
        Ok(fields)
    }
}

#[test]
fn strict_booleans_call_the_erlang_operator() {
    let body = |expr: &str| {
        super::module(&format!("-module(t). f() -> {expr}."))
            .unwrap()
            .forms
    };
    for name in ["and", "or", "xor"] {
        assert_eq!(
            body(&format!("true {name} false")),
            body(&format!("     erlang:'{name}'(true,false)"))
        );
    }
    assert_ne!(body("true and false"), body("true andalso false"));
    assert_ne!(body("true or false"), body("true orelse false"));
}

#[test]
fn automatic_function_guards_are_checked_by_arity() {
    for args in ["F", "F, 4"] {
        let parsed =
            super::module(&format!("-module(m). f(F) ->        is_function({args}).")).unwrap();
        let explicit =
            super::module(&format!("-module(m). f(F) -> erlang:is_function({args}).")).unwrap();
        let (mut actual, mut reference) = (parsed.forms, explicit.forms);
        super::clear_columns(&mut actual);
        super::clear_columns(&mut reference);
        assert_eq!(actual, reference);
    }
    assert!(
        super::module("-module(m). f(F) -> is_function(F,1,2).")
            .unwrap_err()
            .contains("undefined Erlang function is_function/3")
    );
}
