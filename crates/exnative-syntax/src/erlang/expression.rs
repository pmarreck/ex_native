//! Pratt parser for patterns, guards and ordinary expressions. Keep
//! Erlang's precedence and operator spelling independent of Elixir's.
use super::{Mode, Parser, Result, Term, Token};

pub(super) fn builtin(name: &str, arity: usize) -> bool {
    matches!(
        (name, arity),
        ("node" | "self" | "make_ref", 0)
            | (
                "is_atom"
                    | "is_binary"
                    | "is_boolean"
                    | "is_float"
                    | "is_function"
                    | "is_integer"
                    | "is_list"
                    | "is_map"
                    | "is_number"
                    | "is_pid"
                    | "is_tuple"
                    | "length"
                    | "byte_size"
                    | "bit_size"
                    | "tuple_size"
                    | "map_size"
                    | "hd"
                    | "tl"
                    | "spawn"
                    | "abs"
                    | "get"
                    | "erase"
                    | "throw"
                    | "exit"
                    | "error",
                1
            )
            | (
                "is_function"
                    | "process_flag"
                    | "put"
                    | "element"
                    | "map_get"
                    | "is_map_key"
                    | "error",
                2
            )
            | ("apply", 3)
    )
}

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
        "bxor" | "or" | "xor" => (6, 7, text),
        "and" => (7, 8, text),
        "+" | "-" => (6, 7, text),
        "*" | "/" | "rem" | "div" => (7, 8, text),
        _ => return None,
    })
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
            if matches!(op.text, "bxor" | "and" | "or" | "xor") {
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
            "catch" if mode == Mode::Value => self.caught(t),
            "fun" if mode == Mode::Value => self.anonymous(t),
            "case" | "if" | "try" | "receive" if mode == Mode::Value => self.branch(t),
            "not" | "+" | "-" => Ok(t.call(t.text, vec![self.expression(8, mode)?])),
            s if s.starts_with('"') => self.string(t),
            s if s.as_bytes()[0].is_ascii_digit() => self.number(t),
            _ if t.variable() => {
                if t.text.starts_with("__") {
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
                let value = self.expression(8, mode)?;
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
