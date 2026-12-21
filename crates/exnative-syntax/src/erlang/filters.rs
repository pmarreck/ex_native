//! A guard expression used as an Erlang comprehension filter rejects
//! the current element on failure. Ordinary function calls still raise.
use super::{Term, Token};

// Ordinary filters must return a boolean. Evaluate the expression once,
// preserving exceptions and the original value of a bad filter.
fn ordinary_filter(start: Token<'_>, expression: Term) -> Term {
    let value = Term::call(
        Term::atom("bad_filter_value"),
        start.meta(),
        Term::atom("Elixir.ExNative.Erlang"),
    );
    let reason = start.call("{}", vec![Term::atom("bad_filter"), value.clone()]);
    let error = start.remote(Term::atom("erlang"), "error", vec![reason]);
    let branch = |pattern, result| start.call("->", vec![Term::list(vec![pattern]), result]);
    let clauses = vec![
        branch(Term::atom("true"), Term::atom("true")),
        branch(Term::atom("false"), Term::atom("false")),
        branch(value, error),
    ];
    start.call(
        "case",
        vec![
            expression,
            Term::keywords(vec![("do", Term::list(clauses))]),
        ],
    )
}

// In a bit field the parser constructs size/1 for both X:N and
// X:N/integer. A local function by that name elsewhere is a normal call.
fn guard_spec(term: &Term) -> bool {
    let Term::Tuple(parts) = term else {
        return false;
    };
    match parts.as_slice() {
        [Term::Atom(_), _, Term::Atom(_)] => true,
        [Term::Atom(name), _, Term::List { items, tail: None }] => {
            match (name.as_str(), items.as_slice()) {
                ("size", [size]) => guard_expression(size),
                ("-", [kind, size]) => guard_expression(kind) && guard_spec(size),
                _ => false,
            }
        }
        _ => false,
    }
}

pub(super) fn filter(start: Token<'_>, expression: Term) -> Term {
    if !guard_expression(&expression) {
        return ordinary_filter(start, expression);
    }
    let guard = start.call("when", vec![Term::atom("true"), expression]);
    let wildcard = Term::call(Term::atom("_"), start.meta(), Term::atom("nil"));
    let clauses = vec![
        start.call("->", vec![Term::list(vec![guard]), Term::atom("true")]),
        start.call("->", vec![Term::list(vec![wildcard]), Term::atom("false")]),
    ];
    start.call(
        "case",
        vec![
            Term::atom("true"),
            Term::keywords(vec![("do", Term::list(clauses))]),
        ],
    )
}

// Check the entire expression. Even an equality is an ordinary filter
// when an operand calls a local function or invokes a fun.
fn guard_expression(term: &Term) -> bool {
    match term {
        Term::List { items, tail } => {
            items.iter().all(guard_expression) && tail.as_deref().is_none_or(guard_expression)
        }
        Term::Tuple(parts) => match parts.as_slice() {
            [key, value] => guard_expression(key) && guard_expression(value),
            [Term::Atom(_), _, Term::Atom(_)] => true,
            [
                name,
                _,
                Term::List {
                    items: args,
                    tail: None,
                },
            ] => match (name, args.as_slice()) {
                (Term::Atom(op), [value, spec]) if op == "::" => {
                    guard_expression(value) && guard_spec(spec)
                }
                _ => guard_call(name, args.len()) && args.iter().all(guard_expression),
            },
            _ => false,
        },
        Term::Map(entries) => entries
            .iter()
            .all(|(k, v)| guard_expression(k) && guard_expression(v)),
        Term::Atom(_)
        | Term::Integer(_)
        | Term::Float(_)
        | Term::Binary(_)
        | Term::BitBinary { .. } => true,
    }
}

fn guard_call(name: &Term, arity: usize) -> bool {
    match name {
        Term::Atom(op) => matches!(
            op.as_str(),
            "{}" | "%{}"
                | "<<"
                | "<<>>"
                | "|"
                | "not"
                | "and"
                | "or"
                | "+"
                | "-"
                | "*"
                | "/"
                | "div"
                | "rem"
                | "=="
                | "!="
                | "==="
                | "!=="
                | "<"
                | ">"
                | "<="
                | ">="
        ),
        Term::Tuple(dot) => {
            let [Term::Atom(operator), _, Term::List { items, tail: None }] = dot.as_slice() else {
                return false;
            };
            let [Term::Atom(module), Term::Atom(function)] = items.as_slice() else {
                return false;
            };
            operator == "."
                && module == "erlang"
                && matches!(
                    (function.as_str(), arity),
                    ("node" | "self", 0)
                        | (
                            "is_atom"
                                | "is_binary"
                                | "is_bitstring"
                                | "is_boolean"
                                | "is_float"
                                | "is_integer"
                                | "is_list"
                                | "is_map"
                                | "is_number"
                                | "is_pid"
                                | "is_tuple"
                                | "is_reference"
                                | "is_function"
                                | "is_port"
                                | "length"
                                | "byte_size"
                                | "bit_size"
                                | "tuple_size"
                                | "map_size"
                                | "hd"
                                | "tl"
                                | "abs"
                                | "float"
                                | "round"
                                | "trunc"
                                | "ceil"
                                | "floor"
                                | "node",
                            1
                        )
                        | (
                            "element"
                                | "map_get"
                                | "is_map_key"
                                | "is_function"
                                | "bxor"
                                | "min"
                                | "max",
                            2
                        )
                )
        }
        _ => false,
    }
}
