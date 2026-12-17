//! Pure operations used while evaluating generated definitions.
//! Loaded modules always have precedence over these fallbacks.
use super::{Evaluated, Frame, Value, unsupported};
use crate::bigint::Big;
use crate::comprehensions::elements;

impl Frame<'_> {
    pub(super) fn builtin(
        &self,
        module: &str,
        name: &str,
        args: &[Value],
    ) -> Option<Evaluated<Value>> {
        match (module, name, args) {
            ("Elixir.String", "ends_with?", [Value::Binary(text), Value::Binary(suffix)]) => {
                Some(Ok(Value::boolean(text.ends_with(suffix))))
            }
            ("Elixir.Enum", "zip", [left, right]) => Some(zip(left, right)),
            ("Elixir.Enum", "map", [input, callback]) => Some(self.enum_map(input, callback)),
            ("math", "log", [arg]) => {
                let value = match arg {
                    Value::Float(value) => *value,
                    other => other.as_big()?.to_f64()?,
                };
                (value > 0.0 && value.is_finite()).then(|| Ok(Value::Float(value.ln())))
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

fn zip(left: &Value, right: &Value) -> Evaluated<Value> {
    Ok(Value::list(
        elements(left.clone())?
            .zip(elements(right.clone())?)
            .map(|(a, b)| Value::tuple(vec![a, b]))
            .collect(),
    ))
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
