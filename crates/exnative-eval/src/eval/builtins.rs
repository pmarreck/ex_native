//! Pure operations used while evaluating generated definitions.
//! Loaded modules always have precedence over these fallbacks.
mod enum_extra;
mod enum_ops;
mod etf_md5;
mod extra;
mod helpers;
mod macro_ops;
mod path_ops;
mod phash2;
mod uri;
pub use path_ops::join_under;

use super::{Evaluated, Frame, Value, unsupported};
use crate::bigint::Big;
use crate::comprehensions::elements_in;
use extra::{
    access_fetch, access_fetch_bang, access_get, array_from_orddict, array_resize,
    array_to_orddict, date_gregorian_days, enum_count, enum_empty, enum_join, enum_uniq,
    io_lib_format, module_concat, module_split, naive_gregorian_seconds, split_patterns,
    time_to_seconds,
};
use helpers::{
    chardata_to_string, enum_concat, enum_concat_pair, enum_in, enum_intersperse, enum_reverse,
    enum_reverse_onto, macro_env_location, map_keys, path_expand, split_binary, split_binary_opts,
    split_whitespace, string_contains, string_replace, string_to_integer, string_trim,
    string_trim_leading, string_trim_trailing, zip,
};

impl Frame<'_> {
    fn with_index(
        &self,
        input: &Value,
        mut index: Big,
        callback: Option<&Value>,
    ) -> Evaluated<Value> {
        let mut output = Vec::new();
        let one = Big::from_i64(1);
        for item in elements_in(input.clone(), self.program.deterministic_map_order())? {
            let next = index.add(&one);
            let pair = vec![item, Value::integer(index)];
            output.push(match callback {
                Some(fun) => self.apply(fun.clone(), pair)?,
                None => Value::tuple(pair),
            });
            index = next;
        }
        Ok(Value::list(output))
    }

    fn flat_map(&self, input: &Value, callback: &Value) -> Evaluated<Value> {
        let mut output = Vec::new();
        for item in elements_in(input.clone(), self.program.deterministic_map_order())? {
            let nested = self.apply(callback.clone(), vec![item])?;
            output.extend(elements_in(nested, self.program.deterministic_map_order())?);
        }
        Ok(Value::list(output))
    }

    pub(super) fn builtin(
        &self,
        module: &str,
        name: &str,
        args: &[Value],
    ) -> Option<Evaluated<Value>> {
        match (module, name, args) {
            (_, "behaviour_info", [_]) => {
                let interface = crate::behaviour::Behaviour::otp(module)?;
                Some(
                    self.program
                        .run_generated(module, interface.definition(), args),
                )
            }
            ("Elixir.RuntimeError", "exception", [message @ Value::Binary(_)]) => {
                Some(Ok(Value::map(vec![
                    (Value::atom("__struct__"), Value::atom(module)),
                    (Value::atom("__exception__"), Value::boolean(true)),
                    (Value::atom("message"), message.clone()),
                ])))
            }
            ("Elixir.Range", "new", [first, last]) => {
                let descending = first.as_big()?.compare(&last.as_big()?).is_gt();
                Some(Ok(range(
                    first,
                    last,
                    Value::Int(if descending { -1 } else { 1 }),
                )))
            }
            ("Elixir.Range", "new", [first, last, step]) => {
                first.as_big()?;
                last.as_big()?;
                (step.as_big()?.to_i64() != Some(0)).then(|| Ok(range(first, last, step.clone())))
            }
            // Interpolation dispatches through String.Chars. In particular,
            // nil differs from Atom.to_string/1 and binaries stay byte-exact.
            ("Elixir.Function", "identity", [value]) => Some(Ok(value.clone())),
            ("exnative_bif", function, args) => self.exnative_bif(function, args),
            ("Elixir.IO", "warn", [_]) | ("Elixir.IO", "warn", [_, _]) => {
                Some(Ok(Value::atom("ok")))
            }
            ("Elixir.IO", "iodata_to_binary", [value]) => {
                Some(crate::erlang::call("iolist_to_binary", vec![value.clone()]))
            }
            ("Elixir.Atom", "to_string", [Value::Atom(name)]) => {
                Some(Ok(Value::Binary(name.as_bytes().to_vec())))
            }
            ("Elixir.String", "duplicate", [Value::Binary(bytes), Value::Int(count)]) => {
                Some(path_ops::string_duplicate(bytes, *count))
            }
            ("Elixir.String.Chars", "to_string", [value]) => match value {
                Value::Binary(_) => Some(Ok(value.clone())),
                Value::Atom(atom) if atom == "nil" => Some(Ok(Value::Binary(Vec::new()))),
                Value::Atom(_) => Some(crate::erlang::call("atom_to_binary", args.to_vec())),
                Value::Int(_) | Value::Big(_) => {
                    Some(crate::erlang::call("integer_to_binary", args.to_vec()))
                }
                Value::List { .. } => Some(chardata_to_string(value)),
                _ => None,
            },
            ("Elixir.String", "downcase", [Value::Binary(text)]) => {
                let text = std::str::from_utf8(text).ok()?;
                Some(Ok(Value::Binary(text.to_lowercase().into_bytes())))
            }
            ("Elixir.String", "upcase", [Value::Binary(text)]) => {
                let text = std::str::from_utf8(text).ok()?;
                Some(Ok(Value::Binary(text.to_uppercase().into_bytes())))
            }
            ("Elixir.String", "to_atom", [Value::Binary(_)]) => Some(crate::erlang::call(
                "binary_to_atom",
                vec![args[0].clone(), Value::atom("utf8")],
            )),
            ("Elixir.String", "to_existing_atom", [Value::Binary(_)]) => Some(crate::erlang::call(
                "binary_to_existing_atom",
                vec![args[0].clone(), Value::atom("utf8")],
            )),
            ("Elixir.String", "starts_with?", [Value::Binary(text), Value::Binary(prefix)]) => {
                Some(Ok(Value::boolean(text.starts_with(prefix))))
            }
            ("Elixir.String", "ends_with?", [Value::Binary(text), Value::Binary(suffix)]) => {
                Some(Ok(Value::boolean(text.ends_with(suffix))))
            }
            ("Elixir.String", "contains?", [Value::Binary(text), pattern]) => {
                Some(string_contains(text, pattern))
            }
            ("Elixir.String", "trim_leading", [Value::Binary(text)]) => {
                Some(string_trim_leading(text, None))
            }
            ("Elixir.String", "trim_leading", [Value::Binary(text), Value::Binary(pat)]) => {
                Some(string_trim_leading(text, Some(pat)))
            }
            ("Elixir.String", "trim_trailing", [Value::Binary(text)]) => {
                Some(string_trim_trailing(text, None))
            }
            ("Elixir.String", "trim_trailing", [Value::Binary(text), Value::Binary(pat)]) => {
                Some(string_trim_trailing(text, Some(pat)))
            }
            ("Elixir.String", "split", [Value::Binary(text)]) => Some(Ok(split_whitespace(text))),
            ("Elixir.String", "split", [Value::Binary(text), Value::Binary(pattern)])
                if !pattern.is_empty() =>
            {
                Some(Ok(split_binary(text, pattern)))
            }
            ("Elixir.String", "split", [Value::Binary(text), patterns @ Value::List { .. }]) => {
                Some(split_patterns(text, patterns, &Value::list(vec![])))
            }
            (
                "Elixir.String",
                "split",
                [
                    Value::Binary(text),
                    Value::Binary(pattern),
                    opts @ Value::List { .. },
                ],
            ) if !pattern.is_empty() => Some(split_binary_opts(text, pattern, opts)),
            (
                "Elixir.String",
                "split",
                [
                    Value::Binary(text),
                    patterns @ Value::List { .. },
                    opts @ Value::List { .. },
                ],
            ) => Some(split_patterns(text, patterns, opts)),
            ("Elixir.String", "trim", [Value::Binary(text)]) => Some(string_trim(text)),
            ("Elixir.Map", "keys", [Value::Map(entries)]) => Some(Ok(map_keys(
                entries,
                self.program.deterministic_map_order(),
            ))),
            ("Elixir.Map", "new", [input, callback]) => Some(self.map_new(input, callback)),
            ("Elixir.String", "replace", [Value::Binary(text), pattern, Value::Binary(rep)]) => {
                Some(string_replace(text, pattern, rep, &[]))
            }
            (
                "Elixir.String",
                "replace",
                [
                    Value::Binary(text),
                    pattern,
                    Value::Binary(rep),
                    Value::List { items, tail: None },
                ],
            ) => Some(string_replace(text, pattern, rep, items)),
            ("Elixir.String", "to_integer", [Value::Binary(text)]) => {
                Some(string_to_integer(text, 10))
            }
            ("erlang", "phash2", [term]) => Some(phash2::phash2(term, None)),
            ("erlang", "phash2", [term, range]) => Some(phash2::phash2(term, Some(range))),
            ("erlang", "term_to_binary", [term]) => Some(etf_md5::term_to_binary(term)),
            ("erlang", "md5", [data]) => Some(etf_md5::md5(data)),
            ("crypto", "hash", [Value::Atom(alg), data]) if alg == "md5" => {
                Some(etf_md5::md5(data))
            }
            ("Elixir.String", "to_integer", [Value::Binary(text), Value::Int(base)])
                if (2..=36).contains(base) =>
            {
                Some(string_to_integer(text, *base as u32))
            }
            ("Elixir.Macro.Env", "location", [env]) => Some(macro_env_location(env)),
            ("re", "import", [compiled]) => Some(Ok(compiled.clone())),
            ("Elixir.Regex", "escape", [Value::Binary(input)]) => Some(Ok(Value::Binary(
                crate::regex_escape::escape_regex_bytes(input).unwrap_or_else(|| input.clone()),
            ))),
            ("Elixir.Macro", function, args) => self.macro_builtin(function, args),
            ("Elixir.List", "to_string", [value])
            | ("unicode", "characters_to_binary", [value]) => Some(chardata_to_string(value)),
            ("io_lib", "format", [fmt, args]) => Some(io_lib_format(fmt, args)),
            ("Elixir.Path", "expand", [Value::Binary(path)]) => Some(path_expand(path)),
            ("Elixir.Path", "join", [Value::List { items, tail: None }]) => {
                Some(path_ops::path_join_list(items))
            }
            ("Elixir.Path", "join", [_, _]) => Some(path_ops::path_join_list(args)),
            ("Elixir.Path", "absname", [Value::Binary(path), Value::Binary(root)]) => {
                if path.starts_with(b"/") {
                    Some(Ok(Value::Binary(path.clone())))
                } else {
                    Some(join_under(root, &args[..1]))
                }
            }
            ("Elixir.Path", function, args) => path_ops::path_builtin(function, args),
            ("Elixir.URI", "parse", [Value::Binary(bytes)]) => uri::relative(bytes).map(Ok),
            ("Elixir.URI", "new!", [Value::Binary(bytes)]) => uri::checked(bytes).map(Ok),
            ("Elixir.URI", "new", [Value::Binary(bytes)]) => {
                uri::checked(bytes).map(|value| Ok(Value::tuple(vec![Value::atom("ok"), value])))
            }
            ("Elixir.URI", name, args) => uri::codec(self, name, args),
            ("Elixir.System", "version", []) => Some(Ok(Value::Binary(b"1.20.5".to_vec()))),
            ("Elixir.System", "otp_release", []) => Some(Ok(Value::Binary(b"28".to_vec()))),
            // A malformed byte is a single codepoint for String.codepoints/1.
            // Preserve it exactly, including each byte of an incomplete suffix.
            ("Elixir.String", "codepoints", [Value::Binary(bytes)]) => {
                let mut points = Vec::new();
                for chunk in bytes.utf8_chunks() {
                    for ch in chunk.valid().chars() {
                        points.push(Value::Binary(
                            ch.encode_utf8(&mut [0; 4]).as_bytes().to_vec(),
                        ));
                    }
                    points.extend(
                        chunk
                            .invalid()
                            .iter()
                            .map(|&byte| Value::Binary(vec![byte])),
                    );
                }
                Some(Ok(Value::list(points)))
            }
            ("Elixir.Access", "get", [container, key]) => {
                Some(access_get(container, key, &Value::nil()))
            }
            ("Elixir.Access", "get", [container, key, default]) => {
                Some(access_get(container, key, default))
            }
            ("Elixir.Access", "fetch", [container, key]) => Some(access_fetch(container, key)),
            ("Elixir.Access", "fetch!", [container, key]) => {
                Some(access_fetch_bang(container, key))
            }
            ("Elixir.Module", "concat" | "safe_concat", [list]) => Some(module_concat(list)),
            ("Elixir.Module", "concat" | "safe_concat", [left, right]) => {
                Some(module_concat(&Value::list(vec![
                    left.clone(),
                    right.clone(),
                ])))
            }
            ("Elixir.Module", "split", [module]) => Some(module_split(module)),
            ("Elixir.Enum", "__in__", [needle, enumerable])
            | ("Elixir.Enum", "member?", [enumerable, needle]) => Some(enum_in(
                needle,
                enumerable,
                self.program.deterministic_map_order(),
            )),
            ("Elixir.Enum", "all?", [input]) => Some(self.enum_all(input, None)),
            ("Elixir.Enum", "all?", [input, callback]) => {
                Some(self.enum_all(input, Some(callback)))
            }
            ("Elixir.Enum", "any?", [input]) => Some(self.enum_any(input, None)),
            ("Elixir.Enum", "any?", [input, callback]) => {
                Some(self.enum_any(input, Some(callback)))
            }
            ("Elixir.Enum", "filter", [input, callback]) => {
                Some(self.enum_filter(input, callback, true))
            }
            ("Elixir.Enum", "reject", [input, callback]) => {
                Some(self.enum_filter(input, callback, false))
            }
            ("Elixir.Enum", "find", [input, callback]) => {
                Some(self.enum_find(input, &Value::nil(), callback))
            }
            ("Elixir.Enum", "find", [input, default, callback]) => {
                Some(self.enum_find(input, default, callback))
            }
            ("Elixir.Enum", "join", [input]) => Some(enum_join(
                input,
                b"",
                self.program.deterministic_map_order(),
            )),
            ("Elixir.Enum", "join", [input, Value::Binary(sep)]) => Some(enum_join(
                input,
                sep,
                self.program.deterministic_map_order(),
            )),
            ("Elixir.Enum", "count", [input]) => {
                Some(enum_count(input, self.program.deterministic_map_order()))
            }
            ("Elixir.Enum", "empty?", [input]) => {
                Some(enum_empty(input, self.program.deterministic_map_order()))
            }
            ("Elixir.Enum", "zip", [left, right]) => {
                Some(zip(left, right, self.program.deterministic_map_order()))
            }
            ("Elixir.Enum", "with_index", [input]) => {
                Some(self.with_index(input, Big::from_i64(0), None))
            }
            ("Elixir.Enum", "with_index", [input, callback @ Value::Fun(fun)])
                if fun.arity() == 2 =>
            {
                Some(self.with_index(input, Big::from_i64(0), Some(callback)))
            }
            ("Elixir.Enum", "with_index", [input, offset]) => {
                Some(self.with_index(input, offset.as_big()?, None))
            }
            ("Elixir.Enum", "flat_map", [input, callback @ Value::Fun(fun)])
                if fun.arity() == 1 =>
            {
                Some(self.flat_map(input, callback))
            }
            ("Elixir.Enum", "map", [input, callback]) => Some(self.enum_map(input, callback)),
            ("Elixir.Enum", "map_intersperse", [input, sep, callback]) => {
                Some(self.enum_map_intersperse(input, sep, callback))
            }
            ("Elixir.Enum", "find_value", [input, callback]) => {
                Some(self.enum_find_value(input, &Value::nil(), callback))
            }
            ("Elixir.Enum", "find_value", [input, default, callback]) => {
                Some(self.enum_find_value(input, default, callback))
            }
            ("Elixir.Enum", "take", [input, Value::Int(count)]) => {
                Some(self.enum_take(input, *count))
            }
            ("Elixir.Enum", "drop", [input, Value::Int(count)]) => {
                Some(self.enum_drop(input, *count))
            }
            ("Elixir.Enum", "at", [input, Value::Int(index)]) => {
                Some(self.enum_at(input, *index, &Value::nil()))
            }
            ("Elixir.Enum", "at", [input, Value::Int(index), default]) => {
                Some(self.enum_at(input, *index, default))
            }
            ("Elixir.Enum", "map_reduce", [input, acc, callback]) => {
                Some(self.enum_map_reduce(input, acc, callback))
            }
            ("Elixir.Enum", "flat_map_reduce", [input, acc, callback]) => {
                Some(self.enum_flat_map_reduce(input, acc, callback))
            }
            ("Elixir.Enum", "map_join", [input, callback]) => {
                Some(self.enum_map_join(input, b"", callback))
            }
            ("Elixir.Enum", "map_join", [input, Value::Binary(sep), callback]) => {
                Some(self.enum_map_join(input, sep, callback))
            }
            ("Elixir.Enum", "each", [input, callback]) => Some(self.enum_each(input, callback)),
            ("Elixir.Enum", "reverse", [input]) => {
                Some(enum_reverse(input, self.program.deterministic_map_order()))
            }
            ("Elixir.Enum", "reverse", [input, tail]) => Some(enum_reverse_onto(
                input,
                tail,
                self.program.deterministic_map_order(),
            )),
            ("Elixir.Enum" | "Elixir.Stream", "concat", [input]) => {
                Some(enum_concat(input, self.program.deterministic_map_order()))
            }
            ("Elixir.Enum" | "Elixir.Stream", "concat", [left, right]) => Some(enum_concat_pair(
                left,
                right,
                self.program.deterministic_map_order(),
            )),
            ("Elixir.Enum", "intersperse", [input, sep]) => Some(enum_intersperse(
                input,
                sep,
                self.program.deterministic_map_order(),
            )),
            ("Elixir.Enum", "sort", [input]) => Some(self.enum_sort(input, None)),
            ("Elixir.Enum", "sort", [input, sorter]) => Some(self.enum_sort(input, Some(sorter))),
            ("Elixir.Enum", "sort_by", [input, mapper]) => {
                Some(self.enum_sort_by(input, mapper, None))
            }
            ("Elixir.Enum", "sort_by", [input, mapper, sorter]) => {
                Some(self.enum_sort_by(input, mapper, Some(sorter)))
            }
            ("Elixir.Enum", "uniq", [input]) => {
                Some(enum_uniq(input, self.program.deterministic_map_order()))
            }
            ("Elixir.Enum", "uniq_by", [input, callback]) => {
                Some(self.enum_uniq_by(input, callback))
            }
            ("Elixir.Enum", function, args) => self.enum_extra(function, args),
            ("Elixir.Date", "to_gregorian_days", [date]) => Some(date_gregorian_days(date)),
            ("Elixir.NaiveDateTime", "to_gregorian_seconds", [ndt]) => {
                Some(naive_gregorian_seconds(ndt))
            }
            ("calendar", "time_to_seconds", [time]) => Some(time_to_seconds(time)),
            ("math", "log", [arg]) => {
                let value = match arg {
                    Value::Float(value) => *value,
                    other => other.as_big()?.to_f64()?,
                };
                (value > 0.0 && value.is_finite()).then(|| Ok(Value::Float(value.ln())))
            }
            ("math", "log2", [arg]) => {
                let value = match arg {
                    Value::Float(value) => *value,
                    other => other.as_big()?.to_f64()?,
                };
                (value > 0.0 && value.is_finite()).then(|| Ok(Value::Float(value.log2())))
            }
            ("array", "from_orddict", [list, default]) => Some(array_from_orddict(list, default)),
            ("array", "resize", [Value::Int(size), array]) if *size >= 0 => {
                Some(array_resize(*size as usize, array))
            }
            ("array", "to_orddict", [array]) => Some(array_to_orddict(array)),
            ("crypto", "mod_pow", [base, Value::Int(exp), modulus]) if *exp >= 0 => {
                Some(power(base.as_big()?, *exp as u64, modulus.as_big()?))
            }
            ("crypto", "bytes_to_integer", [Value::Binary(bytes)]) => {
                let mut bytes = bytes.clone();
                bytes.reverse();
                Some(Ok(Value::integer(Big::from_le_bytes(false, &bytes))))
            }
            _ => None,
        }
    }
}

fn range(first: &Value, last: &Value, step: Value) -> Value {
    Value::Map(vec![
        (Value::atom("__struct__"), Value::atom("Elixir.Range")),
        (Value::atom("first"), first.clone()),
        (Value::atom("last"), last.clone()),
        (Value::atom("step"), step),
    ])
}

// Repeated squaring keeps intermediates within twice the modulus width.
// Erlang returns the unsigned big-endian magnitude. Zero has no bytes.
fn power(base: Big, mut exponent: u64, modulus: Big) -> Evaluated<Value> {
    if base.is_negative() || modulus.is_negative() || modulus == Big::from_i64(0) {
        return unsupported("mod_pow outside nonnegative inputs with positive modulus");
    }
    let reduce = |n: Big| n.div_rem(&modulus).expect("positive modulus").1;
    let mut result = reduce(Big::from_i64(1));
    let mut factor = reduce(base);
    while exponent > 0 {
        if exponent & 1 != 0 {
            result = reduce(result.mul(&factor));
        }
        exponent >>= 1;
        if exponent > 0 {
            factor = reduce(factor.mul(&factor));
        }
    }
    let (_, mut bytes) = result.to_le_bytes();
    bytes.reverse();
    Ok(Value::Binary(bytes))
}

#[test]
fn modular_powers_use_the_shortest_unsigned_magnitude() {
    for (base, exponent, modulus, expected) in [
        (2, 8, 257, vec![1, 0]),
        (7, 6, 77, vec![70]),
        (0, 2, 5, vec![]),
        (2, 0, 1, vec![]),
    ] {
        let result = power(Big::from_i64(base), exponent, Big::from_i64(modulus)).unwrap();
        assert!(matches!(result, Value::Binary(bytes) if bytes == expected));
    }
}
