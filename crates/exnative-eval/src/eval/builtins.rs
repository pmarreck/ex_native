//! Pure operations used while evaluating generated definitions.
//! Loaded modules always have precedence over these fallbacks.
use super::{Evaluated, Frame, Value, unsupported};
use crate::bigint::Big;
use crate::comprehensions::elements;

impl Frame<'_> {
    fn with_index(
        &self,
        input: &Value,
        mut index: Big,
        callback: Option<&Value>,
    ) -> Evaluated<Value> {
        let mut output = Vec::new();
        let one = Big::from_i64(1);
        for item in elements(input.clone())? {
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
        for item in elements(input.clone())? {
            let nested = self.apply(callback.clone(), vec![item])?;
            output.extend(elements(nested)?);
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
            ("Elixir.String.Chars", "to_string", [value]) => match value {
                Value::Binary(_) => Some(Ok(value.clone())),
                Value::Atom(atom) if atom == "nil" => Some(Ok(Value::Binary(Vec::new()))),
                Value::Atom(_) => Some(crate::erlang::call("atom_to_binary", args.to_vec())),
                Value::Int(_) | Value::Big(_) => {
                    Some(crate::erlang::call("integer_to_binary", args.to_vec()))
                }
                _ => None,
            },
            ("Elixir.String", "starts_with?", [Value::Binary(text), Value::Binary(prefix)]) => {
                Some(Ok(Value::boolean(text.starts_with(prefix))))
            }
            ("Elixir.String", "ends_with?", [Value::Binary(text), Value::Binary(suffix)]) => {
                Some(Ok(Value::boolean(text.ends_with(suffix))))
            }
            ("Elixir.String", "split", [Value::Binary(text), Value::Binary(pattern)])
                if !pattern.is_empty() =>
            {
                Some(Ok(split_binary(text, pattern)))
            }
            ("Elixir.Macro", "var", [Value::Atom(var_name), Value::Atom(context)]) => {
                Some(Ok(Value::tuple(vec![
                    Value::atom(var_name),
                    Value::list(vec![]),
                    Value::atom(context),
                ])))
            }
            ("Elixir.Path", "join", [Value::List { items, tail: None }]) => {
                Some(path_join_list(items))
            }
            ("Elixir.Path", "join", [Value::Binary(left), Value::Binary(right)]) => {
                Some(path_join_pair(left, right))
            }
            ("Elixir.Path", "absname", [Value::Binary(path), Value::Binary(root)]) => {
                if path.starts_with(b"/") {
                    Some(Ok(Value::Binary(path.clone())))
                } else {
                    Some(path_join_pair(root, path))
                }
            }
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
            ("Elixir.Enum", "zip", [left, right]) => Some(zip(left, right)),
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
            ("Elixir.Enum", "into", [input, target]) => Some(enum_into(input, target)),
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

    fn enum_map(&self, input: &Value, callback: &Value) -> Evaluated<Value> {
        elements(input.clone())?
            .map(|item| self.apply(callback.clone(), vec![item]))
            .collect::<Evaluated<_>>()
            .map(Value::list)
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

fn zip(left: &Value, right: &Value) -> Evaluated<Value> {
    Ok(Value::list(
        elements(left.clone())?
            .zip(elements(right.clone())?)
            .map(|(a, b)| Value::tuple(vec![a, b]))
            .collect(),
    ))
}

fn split_binary(text: &[u8], pattern: &[u8]) -> Value {
    let mut parts = Vec::new();
    let mut start = 0;
    let mut i = 0;
    while i + pattern.len() <= text.len() {
        if &text[i..i + pattern.len()] == pattern {
            parts.push(Value::Binary(text[start..i].to_vec()));
            i += pattern.len();
            start = i;
        } else {
            i += 1;
        }
    }
    parts.push(Value::Binary(text[start..].to_vec()));
    Value::list(parts)
}

fn path_join_list(items: &[Value]) -> Evaluated<Value> {
    let mut acc = Vec::new();
    for item in items {
        let Value::Binary(seg) = item else {
            return unsupported("Path.join/1 with a non-binary segment");
        };
        if acc.is_empty() {
            acc.extend_from_slice(seg);
        } else {
            let trimmed = seg.strip_prefix(b"/").unwrap_or(seg);
            if trimmed.is_empty() {
                continue;
            }
            while acc.len() > 1 && acc.ends_with(b"/") {
                acc.pop();
            }
            if !acc.ends_with(b"/") {
                acc.push(b'/');
            }
            acc.extend_from_slice(trimmed);
        }
    }
    Ok(Value::Binary(acc))
}

fn path_join_pair(left: &[u8], right: &[u8]) -> Evaluated<Value> {
    path_join_list(&[Value::Binary(left.to_vec()), Value::Binary(right.to_vec())])
}

fn enum_into(input: &Value, target: &Value) -> Evaluated<Value> {
    match target {
        Value::List { items, tail: None } => {
            let mut out = items.clone();
            out.extend(elements(input.clone())?);
            Ok(Value::list(out))
        }
        Value::Map(entries) => {
            let mut map = entries.clone();
            for item in elements(input.clone())? {
                let Value::Tuple(pair) = item else {
                    return unsupported("Enum.into/2 into a map with a non-pair element");
                };
                let [key, val] = pair.as_slice() else {
                    return unsupported("Enum.into/2 into a map with a non-pair element");
                };
                if let Some(existing) = map
                    .iter_mut()
                    .find(|(k, _)| crate::order::exactly_equal(k, key))
                {
                    existing.1 = val.clone();
                } else {
                    map.push((key.clone(), val.clone()));
                }
            }
            Ok(Value::map(map))
        }
        _ => unsupported("Enum.into/2 into a non-list, non-map target"),
    }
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
