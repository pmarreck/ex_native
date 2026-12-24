// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2021 The Elixir Team
// SPDX-FileCopyrightText: 2012 Plataformatec
//
// Adapted into Rust by ExNative from the Erlang code of Elixir's
// lib/elixir/src/elixir_bitstring.erl.

//! A segment's type specification, `integer-size(8)` and the like: each
//! part read, checked and merged with the type its value implies, the
//! specification Elixir writes, and the alignment it gives the bitstring.

use exnative_syntax::term::{Integer, Term};

use super::{Alignment, ExprType};
use crate::expand::{Out, expand};
use crate::kernel;
use crate::meta::{self, list, triple};
use crate::quoted;
use crate::rewrite;
use crate::state::{Context, Env, ExState, Prematch};
use crate::warnings::{Reason, file_warn};
use crate::{Expanded, function_error, raise, unsupported, worded};

/// What a segment's size must be: `optional`, `required`, or inferred
/// from a pinned variable (`{infer, PinnedVar}`).
pub(super) enum ExpectSize {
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
pub(super) fn expand_specs(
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
    let mut index = 0;
    let mut expansions = 0usize;
    while index < items.len() {
        let item = items[index].clone();
        index += 1;
        let Some((Term::Atom(name), item_meta, args)) = triple(&item) else {
            if expansions < 64
                && let Some(expanded) = crate::macro_expand::once(&item, &e)?
            {
                expansions += 1;
                let mut more = Vec::new();
                unpack_specs(&expanded, &mut more);
                items.splice(index..index, more);
                continue;
            }
            function_error(
                meta,
                &e,
                worded("undefined_bittype", undefined_bittype(&item)),
            )?;
            continue;
        };
        let args = match args {
            Term::Atom(_) => None,
            other => list(other),
        };
        let Some((key, arg)) = validate_spec(name, args) else {
            // A name written as a variable is called as a macro of no
            // arguments, with a warning.
            if args.is_none() {
                let message = format!(
                    "bitstring specifier \"{name}\" does not exist and is being expanded to \"{name}()\", please use parentheses to remove the ambiguity.\nYou may run \"mix format --migrate\" to fix this warning automatically."
                );
                file_warn(meta, &e, Reason::UnknownBittype, message);
            }
            // A name no macro defines; one of Kernel's would expand.
            if name != "@"
                && kernel::contains(kernel::KERNEL_MACROS, name, args.map_or(0, <[Term]>::len))
            {
                return unsupported(format!("the bitstring type {name}, a macro"));
            }
            let call = if args.is_none() {
                Term::call(Term::atom(name), item_meta.clone(), Term::list(vec![]))
            } else {
                item.clone()
            };
            if expansions < 64
                && let Some(expanded) = crate::macro_expand::once(&call, &e)?
            {
                expansions += 1;
                let mut more = Vec::new();
                unpack_specs(&expanded, &mut more);
                items.splice(index..index, more);
                continue;
            }
            function_error(
                meta,
                &e,
                worded("undefined_bittype", undefined_bittype(&item)),
            )?;
            continue;
        };
        if args.is_some_and(<[Term]>::is_empty) {
            let message = format!(
                "extra parentheses on a bitstring specifier \"{name}()\" have been deprecated. Please remove the parentheses: \"{name}\".\nYou may run \"mix format --migrate\" to fix this warning automatically."
            );
            file_warn(meta, &e, Reason::ParensBittype, message);
        }
        let value = match arg {
            Some(arg) => {
                let (value, next_s, next_e) = expand_spec_arg(arg, s, original, e)?;
                (s, e) = (next_s, next_e);
                Some(value)
            }
            None => None,
        };
        if key == "unit" && !matches!(value, Some(Term::Integer(_))) {
            let message = value.as_ref().and_then(quoted::to_string).map(|unit| {
                format!("unit in bitstring expects an integer as argument, got: {unit}")
            });
            function_error(meta, &e, worded("bad_unit_argument", message))?;
        }
        let atom_value = || name.clone();
        let duplicate =
            |stored: Option<&Term>, given: &Term| stored.is_some_and(|stored| stored != given);
        match key {
            "size" => {
                let value = value.unwrap_or_else(|| Term::atom("nil"));
                if let Some(stored) = specs
                    .size
                    .as_ref()
                    .filter(|stored| duplicate(Some(stored), &value))
                {
                    let message = mismatch("size", &value, stored);
                    function_error(meta, &e, worded("bittype_mismatch", message))?;
                }
                specs.size = Some(value);
            }
            "unit" => {
                let value = value.unwrap_or_else(|| Term::atom("nil"));
                if let Some(stored) = specs
                    .unit
                    .as_ref()
                    .filter(|stored| duplicate(Some(stored), &value))
                {
                    let message = mismatch("unit", &value, stored);
                    function_error(meta, &e, worded("bittype_mismatch", message))?;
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
                if let Some(stored) = slot.as_ref().filter(|stored| **stored != given) {
                    let message = mismatch(key, &Term::atom(&given), &Term::atom(stored));
                    function_error(meta, &e, worded("bittype_mismatch", message))?;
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
        function_error(
            meta,
            &e,
            worded("unsized_binary", UNSIZED_BINARY.to_owned()),
        )?;
    }
    // `size_and_unit/5`: a literal's size or unit is logged and dropped.
    let mut size_and_unit = Vec::new();
    match expr_type {
        ExprType::Bitstring if specs.size.is_some() || specs.unit.is_some() => {
            let message = "literal <<>> in bitstring supports only type specifiers, which must be one of: binary or bitstring";
            function_error(
                meta,
                &e,
                worded("bittype_literal_bitstring", message.to_owned()),
            )?;
        }
        ExprType::Binary if specs.size.is_some() || specs.unit.is_some() => {
            let message = "literal string in bitstring supports only endianness and type specifiers, which must be one of: little, big, native, utf8, utf16, utf32, bits, bytes, binary or bitstring";
            function_error(
                meta,
                &e,
                worded("bittype_literal_string", message.to_owned()),
            )?;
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
        let size = rewrite::remote(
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
        (expr, Some(t)) => {
            let message = mismatch("type", &Term::atom(t), &Term::atom(expr.name()));
            function_error(meta, e, worded("bittype_mismatch", message))?;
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
                let message = "size and unit are not supported on utf types";
                function_error(meta, e, worded("bittype_utf", message.to_owned()))?;
            } else if specs.sign.is_some() {
                function_error(meta, e, worded("bittype_signed", SIGNED.to_owned()))?;
            }
            Ok(add(
                Some(&kind_name),
                add(specs.endianness.as_ref(), size_and_unit),
            ))
        }
        "binary" | "bitstring" => {
            let unit_one = matches!(&specs.unit, Some(Term::Integer(Integer::Small(1))));
            if let Some(unit) = specs
                .unit
                .as_ref()
                .filter(|_| kind == "bitstring" && !unit_one)
            {
                let message = mismatch("unit", unit, &Term::int(1));
                function_error(meta, e, worded("bittype_mismatch", message))?;
            } else if specs.sign.is_some() {
                function_error(meta, e, worded("bittype_signed", SIGNED.to_owned()))?;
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
                let message =
                    format!("float requires size*unit to be 16, 32, or 64 (default), got: {size}");
                function_error(meta, e, worded("bittype_float_size", message))?;
                return Ok(Vec::new());
            }
            if specs.size.is_none() && specs.unit.is_some() {
                let message = "integer and float types require a size specifier if the unit specifier is given";
                function_error(meta, e, worded("bittype_unit", message.to_owned()))?;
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

/// The message of `unsized_binary`.
const UNSIZED_BINARY: &str = "a binary field without size is only allowed at the end of a binary pattern, at the right side of binary concatenation and never allowed in binary generators. The following examples are invalid:\n\n    rest <> \"foo\"\n    <<rest::binary, \"foo\">>\n\nThey are invalid because there is a bits/bitstring component not at the end. However, the \"reverse\" would work:\n\n    \"foo\" <> rest\n    <<\"foo\", rest::binary>>\n\n";

/// The message of `bittype_signed`.
const SIGNED: &str = "signed and unsigned specifiers are supported only on integer and float types";

/// The message of `{undefined_bittype, Expr}`.
fn undefined_bittype(spec: &Term) -> Option<String> {
    quoted::to_string(spec).map(|spec| format!("unknown bitstring specifier: {spec}"))
}

/// The message of `{bittype_mismatch, Value, Other, Where}`, whose values
/// Erlang's `~p` prints: here an atom of a lowercase name or an integer.
fn mismatch(key: &str, value: &Term, other: &Term) -> Option<String> {
    let printed = |term: &Term| match term {
        Term::Integer(Integer::Small(value)) => Some(value.to_string()),
        Term::Atom(name)
            if name.starts_with(|c: char| c.is_ascii_lowercase())
                && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') =>
        {
            Some(name.clone())
        }
        _ => None,
    };
    Some(format!(
        "conflicting {key} specification for bit field: \"{}\" and \"{}\"",
        printed(value)?,
        printed(other)?
    ))
}
