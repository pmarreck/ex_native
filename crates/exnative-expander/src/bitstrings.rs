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
use crate::kernel;
use crate::meta::{self, atom, is_literal, list, triple};
use crate::state::{Context, Env, ExState, Prematch};
use crate::{Expanded, function_error, raise, unsupported};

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
                let (left, (sl, original), el) = expand_expr(left, pair, e)?;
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
                concat_or_prepend(meta, left, spec, &mut acc, &es, match_or_require_size)?;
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
                let (left, next, es) = expand_expr(arg, pair, e)?;
                validate_expr(&meta, &left, &es)?;
                let match_or_require_size =
                    require_size || (rest_nonempty && es.context == Context::Match);
                let spec = infer_spec(expr_type(&left), &meta);
                let inferred = meta::prepend(&meta, "inferred_bitstring_spec", Term::atom("true"));
                concat_or_prepend(&inferred, left, spec, &mut acc, &es, match_or_require_size)?;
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
fn expand_expr(expr: &Term, pair: Pair, e: Env) -> Expanded<(Term, Pair, Env)> {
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
    function_error(at, e, "unknown_match")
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
                    function_error(meta, e, "unaligned_binary")?;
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

/// What a segment's size must be: `optional`, `required`, or inferred
/// from a pinned variable (`{infer, PinnedVar}`).
enum ExpectSize {
    Optional,
    Required,
    Infer(Term),
}

/// A specification's settings, `default` where not given.
#[derive(Default)]
struct Specs {
    size: Option<Term>,
    unit: Option<Term>,
    sign: Option<String>,
    kind: Option<String>,
    endianness: Option<String>,
}

/// `expand_specs/7`: a segment's type specification, its alignment, and
/// the states after its size and unit.
fn expand_specs(
    expr_type: ExprType,
    meta: &Term,
    info: &Term,
    s: ExState,
    original: &ExState,
    e: Env,
    expect_size: &ExpectSize,
) -> Expanded<(Term, Alignment, ExState, Env)> {
    let mut specs = Specs::default();
    let (mut s, mut e) = (s, e);
    let mut items = Vec::new();
    unpack_specs(info, &mut items);
    // `expand_each_spec/6`: Elixir logs each specification it cannot
    // read and goes on without it.
    for item in items {
        let Some((Term::Atom(name), _, args)) = triple(&item) else {
            function_error(meta, &e, "undefined_bittype")?;
            continue;
        };
        let args = match args {
            Term::Atom(_) => None,
            other => list(other),
        };
        let Some((key, arg)) = validate_spec(name, args) else {
            // A name no macro defines; one of Kernel's would expand.
            if kernel::contains(kernel::KERNEL_MACROS, name, args.map_or(0, <[Term]>::len)) {
                return unsupported(format!("the bitstring type {name}, a macro"));
            }
            function_error(meta, &e, format!("undefined_bittype {name}"))?;
            continue;
        };
        let value = match arg {
            Some(arg) => {
                let (value, next_s, next_e) = expand_spec_arg(arg, s, original, e)?;
                (s, e) = (next_s, next_e);
                Some(value)
            }
            None => None,
        };
        if key == "unit" && !matches!(value, Some(Term::Integer(_))) {
            function_error(meta, &e, "bad_unit_argument")?;
        }
        let atom_value = || name.clone();
        let duplicate =
            |stored: Option<&Term>, given: &Term| stored.is_some_and(|stored| stored != given);
        match key {
            "size" => {
                let value = value.unwrap_or_else(|| Term::atom("nil"));
                if duplicate(specs.size.as_ref(), &value) {
                    function_error(meta, &e, "bittype_mismatch size")?;
                }
                specs.size = Some(value);
            }
            "unit" => {
                let value = value.unwrap_or_else(|| Term::atom("nil"));
                if duplicate(specs.unit.as_ref(), &value) {
                    function_error(meta, &e, "bittype_mismatch unit")?;
                }
                specs.unit = Some(value);
            }
            _ => {
                let given = spec_value(name);
                let slot = match key {
                    "type" => &mut specs.kind,
                    "sign" => &mut specs.sign,
                    _ => &mut specs.endianness,
                };
                if slot.as_ref().is_some_and(|stored| *stored != given) {
                    function_error(meta, &e, format!("bittype_mismatch {key}"))?;
                }
                let _ = atom_value;
                *slot = Some(given);
            }
        }
    }
    let merged = merge_type(meta, &e, expr_type, specs.kind.as_deref())?;
    if matches!(expect_size, ExpectSize::Required)
        && expr_type == ExprType::Default
        && matches!(merged.as_str(), "binary" | "bitstring")
        && specs.size.is_none()
    {
        function_error(meta, &e, "unsized_binary")?;
    }
    // `size_and_unit/5`: a literal's size or unit is logged and dropped.
    let mut size_and_unit = Vec::new();
    match expr_type {
        ExprType::Bitstring if specs.size.is_some() || specs.unit.is_some() => {
            function_error(meta, &e, "bittype_literal_bitstring")?;
        }
        ExprType::Binary if specs.size.is_some() || specs.unit.is_some() => {
            function_error(meta, &e, "bittype_literal_string")?;
        }
        _ => {
            if let Some(unit) = &specs.unit {
                size_and_unit.push(spec_call("unit", Some(unit.clone())));
            }
            if let Some(size) = &specs.size {
                size_and_unit.insert(0, spec_call("size", Some(size.clone())));
                // `add_arg(unit, Unit, add_arg(size, Size, []))` puts the
                // unit first.
                size_and_unit.rotate_left(1);
            }
        }
    }
    let alignment = compute_alignment(&merged, specs.size.as_ref(), specs.unit.as_ref());
    if let ExpectSize::Infer(pinned) = expect_size
        && size_and_unit.is_empty()
        && matches!(merged.as_str(), "binary" | "bitstring")
    {
        let function = if merged == "binary" {
            "byte_size"
        } else {
            "bit_size"
        };
        let size = crate::rewrite::remote(
            meta,
            Term::atom("erlang"),
            function,
            meta,
            vec![pinned.clone()],
        );
        size_and_unit = vec![Term::call(
            Term::atom("size"),
            meta.clone(),
            Term::list(vec![size]),
        )];
    }
    let built = build_spec(meta, &e, &merged, &specs, size_and_unit)?;
    let mut built = built.into_iter();
    // `[H | T] = build_spec(...)`: Elixir's own match fails on a spec its
    // builder left empty.
    let Some(first) = built.next() else {
        return raise("Elixir.MatchError");
    };
    let spec = built.fold(first, |acc, item| {
        Term::call(Term::atom("-"), meta.clone(), Term::list(vec![acc, item]))
    });
    Ok((spec, alignment, s, e))
}

/// The value a type, sign or endianness specification records.
fn spec_value(name: &str) -> String {
    match name {
        "bytes" => "binary".to_owned(),
        "bits" => "bitstring".to_owned(),
        other => other.to_owned(),
    }
}

/// `{key, [], [arg]}`, or `{key, [], nil}` without one.
fn spec_call(key: &str, arg: Option<Term>) -> Term {
    let args = arg.map_or_else(|| Term::atom("nil"), |arg| Term::list(vec![arg]));
    Term::call(Term::atom(key), Term::list(vec![]), args)
}

/// `unpack_specs/2`: `a-b` and `size*unit` taken apart.
fn unpack_specs(info: &Term, acc: &mut Vec<Term>) {
    let empty = || Term::list(vec![]);
    match triple(info) {
        Some((Term::Atom(name), _, args))
            if name == "-" && list(args).is_some_and(|a| a.len() == 2) =>
        {
            let args = list(args).unwrap_or_default();
            unpack_specs(&args[0], acc);
            unpack_specs(&args[1], acc);
        }
        Some((Term::Atom(name), _, args))
            if name == "*" && list(args).is_some_and(|a| a.len() == 2) =>
        {
            let args = list(args).unwrap_or_default();
            let is_underscore =
                matches!(triple(&args[0]), Some((Term::Atom(u), _, Term::Atom(_))) if u == "_");
            if !is_underscore {
                acc.push(Term::call(
                    Term::atom("size"),
                    empty(),
                    Term::list(vec![args[0].clone()]),
                ));
            }
            acc.push(Term::call(
                Term::atom("unit"),
                empty(),
                Term::list(vec![args[1].clone()]),
            ));
        }
        Some((Term::Atom(name), meta, args)) => {
            let args = match args {
                Term::Atom(_) => Term::atom("nil"),
                other => other.clone(),
            };
            acc.push(Term::call(Term::atom(name), meta.clone(), args));
        }
        _ if matches!(info, Term::Integer(_)) => {
            acc.push(Term::call(
                Term::atom("size"),
                empty(),
                Term::list(vec![info.clone()]),
            ));
        }
        _ => acc.push(info.clone()),
    }
}

/// `validate_spec/2`: the setting a specification gives and its argument.
fn validate_spec<'a>(
    name: &str,
    args: Option<&'a [Term]>,
) -> Option<(&'static str, Option<&'a Term>)> {
    let args = args.filter(|args| !args.is_empty());
    match (name, args) {
        ("big" | "little" | "native", None) => Some(("endianness", None)),
        ("size", Some([size])) => Some(("size", Some(size))),
        ("unit", Some([unit])) => Some(("unit", Some(unit))),
        (
            "integer" | "float" | "binary" | "bytes" | "bitstring" | "bits" | "utf8" | "utf16"
            | "utf32",
            None,
        ) => Some(("type", None)),
        ("signed" | "unsigned", None) => Some(("sign", None)),
        _ => None,
    }
}

/// `expand_spec_arg/4`: a size or unit, read in a pattern as a guard may.
fn expand_spec_arg(arg: &Term, s: ExState, original: &ExState, e: Env) -> Expanded<Out> {
    if matches!(arg, Term::Atom(_) | Term::Integer(_)) {
        return Ok((arg.clone(), s, e));
    }
    if e.context == Context::Match {
        let Prematch::Match { read, .. } = &s.prematch else {
            return unsupported("a bitstring size in a pattern outside a match");
        };
        let old = s.prematch.clone();
        let bitsize = ExState {
            prematch: Prematch::Bitsize {
                read: read.clone(),
                original: original.read.clone(),
            },
            ..s
        };
        let (value, se, ee) = expand(arg, bitsize, e.with_context(Context::Guard))?;
        return Ok((
            value,
            ExState {
                prematch: old,
                ..se
            },
            ee.with_context(Context::Match),
        ));
    }
    expand(arg, s.reset_read(original), e)
}

/// `type/4`: the segment's type from its value's and its specification's.
/// `type/4`: a mismatch Elixir logs, and goes on with the type given.
fn merge_type(meta: &Term, e: &Env, expr_type: ExprType, given: Option<&str>) -> Expanded<String> {
    let merged = match (expr_type, given) {
        (ExprType::Default, None) => "integer",
        (ExprType::Integer, None) => "integer",
        (ExprType::Float, None) => "float",
        (ExprType::Binary, None) => "binary",
        (ExprType::Bitstring, None) => "bitstring",
        (ExprType::Binary, Some(t @ ("binary" | "bitstring" | "utf8" | "utf16" | "utf32"))) => t,
        (ExprType::Bitstring, Some(t @ ("binary" | "bitstring"))) => t,
        (ExprType::Integer, Some(t @ ("integer" | "float" | "utf8" | "utf16" | "utf32"))) => t,
        (ExprType::Float, Some("float")) => "float",
        (ExprType::Default, Some(t)) => t,
        (_, Some(t)) => {
            function_error(meta, e, "bittype_mismatch type")?;
            t
        }
    };
    Ok(merged.to_owned())
}

/// `compute_alignment/3`.
fn compute_alignment(kind: &str, size: Option<&Term>, unit: Option<&Term>) -> Alignment {
    let int = |term: Option<&Term>| match term {
        Some(Term::Integer(Integer::Small(value))) => Some(*value),
        _ => None,
    };
    if let (Some(size), Some(unit)) = (int(size), int(unit)) {
        return Alignment::Bits(size.wrapping_mul(unit));
    }
    match kind {
        "integer" => {
            let size = if size.is_none() { Some(8) } else { int(size) };
            let unit = if unit.is_none() { Some(1) } else { int(unit) };
            match (size, unit) {
                (Some(size), Some(unit)) => Alignment::Bits(size.wrapping_mul(unit)),
                _ => Alignment::Unknown,
            }
        }
        "bitstring" if unit.is_none() => match int(size) {
            Some(size) => Alignment::Bits(size),
            None => Alignment::Unknown,
        },
        "binary" | "float" | "utf8" | "utf16" | "utf32" => Alignment::Bits(0),
        _ => Alignment::Unknown,
    }
}

/// `build_spec/8`: the type, endianness and sign, then the size and unit.
/// `build_spec/8`: the specification Elixir writes. What it logs, it goes
/// on past, but for a float's size or a unit without a size, after which
/// it builds nothing.
fn build_spec(
    meta: &Term,
    e: &Env,
    kind: &str,
    specs: &Specs,
    size_and_unit: Vec<Term>,
) -> Expanded<Vec<Term>> {
    let add = |name: Option<&String>, mut spec: Vec<Term>| {
        if let Some(name) = name {
            spec.insert(0, spec_call(name, None));
        }
        spec
    };
    let kind_name = kind.to_owned();
    match kind {
        "utf8" | "utf16" | "utf32" => {
            if specs.size.is_some() || specs.unit.is_some() {
                function_error(meta, e, "bittype_utf")?;
            } else if specs.sign.is_some() {
                function_error(meta, e, "bittype_signed")?;
            }
            Ok(add(
                Some(&kind_name),
                add(specs.endianness.as_ref(), size_and_unit),
            ))
        }
        "binary" | "bitstring" => {
            let unit_one = matches!(&specs.unit, Some(Term::Integer(Integer::Small(1))));
            if kind == "bitstring" && specs.unit.is_some() && !unit_one {
                function_error(meta, e, "bittype_mismatch unit")?;
            } else if specs.sign.is_some() {
                function_error(meta, e, "bittype_signed")?;
            }
            Ok(add(Some(&kind_name), size_and_unit))
        }
        _ => {
            // `number_size/2` multiplies an integer size by the unit given,
            // which raises when that unit, already logged, is no number.
            if let (Some(Term::Integer(_)), Some(unit)) = (&specs.size, &specs.unit)
                && !meta::is_number(unit)
            {
                return raise("Elixir.ArithmeticError");
            }
            let number_size = match (&specs.size, &specs.unit) {
                (Some(Term::Integer(Integer::Small(size))), None) => Some(*size),
                (
                    Some(Term::Integer(Integer::Small(size))),
                    Some(Term::Integer(Integer::Small(unit))),
                ) => Some(size * unit),
                _ => None,
            };
            if kind == "float"
                && let Some(size) = number_size
                && !matches!(size, 16 | 32 | 64)
            {
                function_error(meta, e, "bittype_float_size")?;
                return Ok(Vec::new());
            }
            if specs.size.is_none() && specs.unit.is_some() {
                function_error(meta, e, "bittype_unit")?;
                return Ok(Vec::new());
            }
            Ok(add(
                Some(&kind_name),
                add(
                    specs.endianness.as_ref(),
                    add(specs.sign.as_ref(), size_and_unit),
                ),
            ))
        }
    }
}
