// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2021 The Elixir Team
// SPDX-FileCopyrightText: 2012 Plataformatec
//
// Adapted into Rust by ExNative from the Erlang code of Elixir's
// lib/elixir/src/elixir_bitstring.erl.

//! Bitstrings, `<<...>>`: each segment's value and its type specification,
//! normalized as Elixir writes them (`integer-size(8)` and the like, with
//! empty metadata), the alignment Elixir computes in the bitstring's
//! metadata, and nested bitstrings spliced in where their alignment allows.

use exnative_syntax::term::{Integer, Term};

use crate::expand::{Out, expand};
use crate::meta::{self, atom, is_literal, list, triple};
use crate::quoted;
use crate::state::{Context, Env, ExState};
use crate::{Expanded, function_error, unsupported, worded};

mod specs;
use specs::{ExpectSize, expand_specs};

/// `elixir_bitstring:expand/5`.
pub fn expand_bitstring(
    meta: &Term,
    args: &[Term],
    require_size: bool,
    s: ExState,
    e: Env,
) -> Expanded<Out> {
    let in_match = e.context == Context::Match;
    let pair = if in_match {
        (s.clone(), s.clone())
    } else {
        (s.clone().prepare_write_always(), s.clone())
    };
    let (segments, alignment, (sa, _), ea) = expand_segments(meta, args, pair, e, require_size)?;
    let meta = meta::prepend(meta, "alignment", alignment.term());
    let bitstring = Term::call(Term::atom("<<>>"), meta, Term::list(segments));
    if in_match {
        Ok((bitstring, sa, ea))
    } else {
        Ok((bitstring, sa.close_write(&s), ea))
    }
}

/// A bitstring's alignment: its bits modulo 8, or unknown.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Alignment {
    Bits(i64),
    Unknown,
}

impl Alignment {
    fn term(self) -> Term {
        match self {
            Self::Bits(bits) => Term::int(bits),
            Self::Unknown => Term::atom("unknown"),
        }
    }

    /// `alignment/2`.
    fn add(self, other: Self) -> Self {
        match (self, other) {
            (Self::Bits(a), Self::Bits(b)) => Self::Bits((a + b).rem_euclid(8)),
            _ => Self::Unknown,
        }
    }
}

/// The state of a segment's expansion and the state at the bitstring's
/// start, Elixir's `{S, OriginalS}`.
type Pair = (ExState, ExState);

/// `expand/8`: the segments in order, the alignment, and the states.
fn expand_segments(
    bitstring_meta: &Term,
    args: &[Term],
    mut pair: Pair,
    mut e: Env,
    require_size: bool,
) -> Expanded<(Vec<Term>, Alignment, Pair, Env)> {
    let mut acc: Vec<Term> = Vec::new();
    let mut alignment = Alignment::Bits(0);
    for (index, arg) in args.iter().enumerate() {
        let rest_nonempty = index + 1 < args.len();
        let typed = triple(arg).and_then(|(name, meta, parts)| match (atom(name), list(parts)) {
            (Some("::"), Some([left, right])) => Some((meta, left, right)),
            _ => None,
        });
        match typed {
            Some((meta, left, right)) => {
                let before = (pair.0.read.clone(), pair.0.write.clone());
                let (left, (sl, original), el) =
                    expand_expr(left, pair, e, require_size || rest_nonempty)?;
                validate_expr(meta, &left, &el)?;
                let after = (sl.read.clone(), sl.write.clone());
                let match_or_require_size =
                    require_size || (rest_nonempty && el.context == Context::Match);
                let expr_type = expr_type(&left);
                let expect_size = if !match_or_require_size {
                    ExpectSize::Optional
                } else if is_pinned_var(&left) {
                    ExpectSize::Infer(left.clone())
                } else {
                    ExpectSize::Required
                };
                let sl = ExState {
                    read: before.0,
                    write: before.1,
                    ..sl
                };
                let (spec, spec_alignment, ss, es) =
                    expand_specs(expr_type, meta, right, sl, &original, el, &expect_size)?;
                concat_or_prepend(
                    meta,
                    left,
                    spec,
                    &mut acc,
                    &es,
                    match_or_require_size && !explicit_nested(arg),
                )?;
                pair = (
                    ExState {
                        read: after.0,
                        write: after.1,
                        ..ss
                    },
                    original,
                );
                e = es;
                alignment = alignment.add(spec_alignment);
            }
            None => {
                let meta = match triple(arg) {
                    Some((_, meta, _)) => meta.clone(),
                    None => bitstring_meta.clone(),
                };
                let (left, next, es) = expand_expr(arg, pair, e, require_size || rest_nonempty)?;
                validate_expr(&meta, &left, &es)?;
                let match_or_require_size =
                    require_size || (rest_nonempty && es.context == Context::Match);
                let spec = infer_spec(expr_type(&left), &meta);
                let inferred = meta::prepend(&meta, "inferred_bitstring_spec", Term::atom("true"));
                concat_or_prepend(
                    &inferred,
                    left,
                    spec,
                    &mut acc,
                    &es,
                    match_or_require_size && !explicit_nested(arg),
                )?;
                pair = next;
                e = es;
            }
        }
    }
    Ok((acc, alignment, pair, e))
}

/// `expand_expr/4`: a segment's value, an argument outside a match and a
/// pattern in one; in a match or guard, an interpolated literal string
/// is the string itself.
fn expand_expr(expr: &Term, pair: Pair, e: Env, require_size: bool) -> Expanded<(Term, Pair, Env)> {
    // A nested binary pattern has the same size requirement as the
    // enclosing segment. Apply it before flattening, so an unsized
    // trailing field cannot consume the rest of a generator.
    if require_size
        && e.context == Context::Match
        && let Some((op, meta, parts)) = triple(expr)
        && atom(op) == Some("<<>>")
        && let Some(parts) = list(parts)
    {
        let (s, original) = pair;
        let (expr, s, e) = expand_bitstring(meta, parts, true, s, e)?;
        return Ok((expr, (s, original), e));
    }
    if e.context != Context::None
        && let Some((dot, _, args)) = triple(expr)
        && let Some((Term::Atom(name), _, dot_args)) = triple(dot)
        && name == "."
        && let Some([module, Term::Atom(function)]) = list(dot_args)
        && function == "to_string"
        && matches!(atom(module), Some("Elixir.Kernel" | "Elixir.String.Chars"))
        && let Some([arg]) = list(args)
    {
        let (value, next, ee) = expand_one(arg, pair.clone(), e.clone())?;
        if matches!(value, Term::Binary(_)) {
            return Ok((value, next, ee));
        }
    }
    expand_one(expr, pair, e)
}

/// `expand_match/3` in a match, `elixir_expand:expand_arg/3` elsewhere.
fn expand_one(expr: &Term, (s, original): Pair, e: Env) -> Expanded<(Term, Pair, Env)> {
    if e.context == Context::Match {
        let (expr, se, ee) = expand(expr, s, e)?;
        return Ok((expr, (se, original), ee));
    }
    if is_literal(expr) {
        return Ok((expr.clone(), (s, original), e));
    }
    let (expr, se, ee) = expand(expr, s.reset_read(&original), e)?;
    Ok((expr, (se, original), ee))
}

/// `validate_expr/3`: what a segment of a pattern may be. Elixir logs
/// anything else, at the segment's own metadata or the bitstring's, and
/// goes on.
fn validate_expr(meta: &Term, expr: &Term, e: &Env) -> Expanded<()> {
    if e.context != Context::Match {
        return Ok(());
    }
    let valid = match triple(expr) {
        Some((Term::Atom(name), _, Term::Atom(_))) => !name.is_empty(),
        Some((Term::Atom(name), _, _)) => name == "<<>>" || name == "^",
        _ => meta::is_number(expr) || matches!(expr, Term::Binary(_)),
    };
    if valid {
        return Ok(());
    }
    let at = triple(expr).map_or(meta, |(_, expr_meta, _)| expr_meta);
    let message = quoted::to_string(expr).map(|expr| {
        format!(
            "a bitstring only accepts binaries, numbers, and variables inside a match, got: {expr}"
        )
    });
    function_error(at, e, worded("unknown_match", message))
}

fn is_pinned_var(expr: &Term) -> bool {
    matches!(triple(expr), Some((Term::Atom(name), _, args)) if name == "^" && matches!(list(args), Some([var]) if triple(var).is_some()))
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum ExprType {
    Integer,
    Float,
    Binary,
    Bitstring,
    Default,
}

impl ExprType {
    /// The atom Elixir names the type by.
    fn name(self) -> &'static str {
        match self {
            ExprType::Integer => "integer",
            ExprType::Float => "float",
            ExprType::Binary => "binary",
            ExprType::Bitstring => "bitstring",
            ExprType::Default => "default",
        }
    }
}

/// `expr_type/1`.
fn expr_type(expr: &Term) -> ExprType {
    match expr {
        Term::Integer(_) => ExprType::Integer,
        Term::Float(_) => ExprType::Float,
        Term::Binary(_) => ExprType::Binary,
        _ if matches!(triple(expr), Some((Term::Atom(name), _, _)) if name == "<<>>") => {
            ExprType::Bitstring
        }
        _ => ExprType::Default,
    }
}

/// `infer_spec/2`.
fn infer_spec(expr_type: ExprType, meta: &Term) -> Term {
    let name = match expr_type {
        ExprType::Bitstring => "bitstring",
        ExprType::Binary => "binary",
        ExprType::Float => "float",
        ExprType::Integer | ExprType::Default => "integer",
    };
    Term::call(Term::atom(name), meta.clone(), Term::atom("nil"))
}

/// `concat_or_prepend_bitstring/6`: the segment, or a nested bitstring's
/// segments where it is a whole number of bytes or a bitstring.
fn concat_or_prepend(
    meta: &Term,
    left: Term,
    spec: Term,
    acc: &mut Vec<Term>,
    e: &Env,
    require_size: bool,
) -> Expanded<()> {
    if let Some((Term::Atom(name), parts_meta, parts)) = triple(&left)
        && name == "<<>>"
        && let Some(parts) = list(parts)
    {
        if parts.is_empty() {
            return Ok(());
        }
        if e.context == Context::Match && require_size {
            return unsupported("a nested bitstring in a pattern that needs its size");
        }
        let spec_name = match triple(&spec) {
            Some((Term::Atom(name), _, Term::Atom(nil))) if nil == "nil" => Some(name.as_str()),
            _ => None,
        };
        match spec_name {
            Some("binary") => match meta::get(parts_meta, "alignment") {
                Some(Term::Integer(Integer::Small(0))) => {
                    acc.extend(parts.iter().cloned());
                    return Ok(());
                }
                // Logged, and spliced all the same.
                Some(Term::Integer(_)) => {
                    let message = quoted::to_string(&left).map(|left| {
                        format!("expected {left} to be a binary but its number of bits is not divisible by 8")
                    });
                    function_error(meta, e, worded("unaligned_binary", message))?;
                    acc.extend(parts.iter().cloned());
                    return Ok(());
                }
                _ => {}
            },
            Some("bitstring") => {
                acc.extend(parts.iter().cloned());
                return Ok(());
            }
            _ => {}
        }
    }
    acc.push(Term::call(
        Term::atom("::"),
        meta.clone(),
        Term::list(vec![left, spec]),
    ));
    Ok(())
}

fn explicit_nested(expr: &Term) -> bool {
    let segment = match triple(expr) {
        Some((op, _, args)) if atom(op) == Some("::") => {
            list(args).and_then(|items| items.first()).unwrap_or(expr)
        }
        _ => expr,
    };
    matches!(triple(segment), Some((op, _, _)) if atom(op) == Some("<<>>"))
}
