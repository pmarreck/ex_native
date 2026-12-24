//! Pure-Rust OTP External Term Format (`:erlang.term_to_binary/1`) and
//! RFC 1321 MD5 (`:erlang.md5/1`, `:crypto.hash(:md5, data)`).

use crate::{Evaluated, Value, unsupported};

pub(super) fn term_to_binary(term: &Value) -> Evaluated<Value> {
    let mut out = vec![131u8];
    encode_term(term, &mut out)?;
    Ok(Value::Binary(out))
}

pub(super) fn md5(input: &Value) -> Evaluated<Value> {
    let bytes = match input {
        Value::Binary(b) => b.clone(),
        other => match crate::erlang::call("iolist_to_binary", vec![other.clone()])? {
            Value::Binary(b) => b,
            _ => return unsupported("md5 on non-iodata"),
        },
    };
    Ok(Value::Binary(md5_digest(&bytes).to_vec()))
}

fn encode_term(term: &Value, out: &mut Vec<u8>) -> Evaluated<()> {
    match term {
        Value::Int(n) => {
            encode_int(*n, out);
            Ok(())
        }
        Value::Big(big) => {
            if let Some(n) = big.to_i64() {
                encode_int(n, out);
            } else {
                let (neg, mut bytes) = big.to_le_bytes();
                while bytes.last() == Some(&0) {
                    bytes.pop();
                }
                let sign = u8::from(neg);
                if let Ok(len) = u8::try_from(bytes.len()) {
                    out.push(110);
                    out.push(len);
                    out.push(sign);
                    out.extend_from_slice(&bytes);
                } else {
                    out.push(111);
                    out.extend_from_slice(&(bytes.len() as u32).to_be_bytes());
                    out.push(sign);
                    out.extend_from_slice(&bytes);
                }
            }
            Ok(())
        }
        Value::Float(f) => {
            out.push(70);
            out.extend_from_slice(&f.to_bits().to_be_bytes());
            Ok(())
        }
        Value::Atom(name) => {
            let bytes = name.as_bytes();
            if name.is_ascii() && bytes.len() <= 255 {
                out.push(100);
                out.extend_from_slice(&(bytes.len() as u16).to_be_bytes());
                out.extend_from_slice(bytes);
            } else if bytes.len() <= 255 {
                out.push(119);
                out.push(bytes.len() as u8);
                out.extend_from_slice(bytes);
            } else {
                out.push(118);
                out.extend_from_slice(&(bytes.len() as u16).to_be_bytes());
                out.extend_from_slice(bytes);
            }
            Ok(())
        }
        Value::Binary(bytes) => {
            out.push(109);
            out.extend_from_slice(&(bytes.len() as u32).to_be_bytes());
            out.extend_from_slice(bytes);
            Ok(())
        }
        Value::Tuple(items) => {
            if let Ok(arity) = u8::try_from(items.len()) {
                out.push(104);
                out.push(arity);
            } else {
                out.push(105);
                out.extend_from_slice(&(items.len() as u32).to_be_bytes());
            }
            for item in items {
                encode_term(item, out)?;
            }
            Ok(())
        }
        Value::List { items, tail } => {
            if items.is_empty() && tail.is_none() {
                out.push(106);
                return Ok(());
            }
            if tail.is_none()
                && items.len() <= u16::MAX as usize
                && items
                    .iter()
                    .all(|v| matches!(v, Value::Int(n) if (0..=255).contains(n)))
            {
                out.push(107);
                out.extend_from_slice(&(items.len() as u16).to_be_bytes());
                for v in items {
                    if let Value::Int(n) = v {
                        out.push(*n as u8);
                    }
                }
                return Ok(());
            }
            out.push(108);
            out.extend_from_slice(&(items.len() as u32).to_be_bytes());
            for item in items {
                encode_term(item, out)?;
            }
            match tail {
                None => out.push(106),
                Some(rest) => encode_term(rest, out)?,
            }
            Ok(())
        }
        Value::Map(entries) => {
            out.push(116);
            out.extend_from_slice(&(entries.len() as u32).to_be_bytes());
            for (k, v) in entries {
                encode_term(k, out)?;
                encode_term(v, out)?;
            }
            Ok(())
        }
        _ => unsupported(":erlang.term_to_binary/1 on a function or unsupported value"),
    }
}

fn encode_int(n: i64, out: &mut Vec<u8>) {
    if (0..=255).contains(&n) {
        out.push(97);
        out.push(n as u8);
    } else if let Ok(v) = i32::try_from(n) {
        out.push(98);
        out.extend_from_slice(&v.to_be_bytes());
    } else {
        let sign = u8::from(n < 0);
        let mut mag = n.unsigned_abs();
        let mut bytes = Vec::new();
        while mag > 0 {
            bytes.push((mag & 0xff) as u8);
            mag >>= 8;
        }
        out.push(110);
        out.push(bytes.len() as u8);
        out.push(sign);
        out.extend_from_slice(&bytes);
    }
}

fn md5_digest(input: &[u8]) -> [u8; 16] {
    const S: [u32; 64] = [
        7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 5, 9, 14, 20, 5, 9, 14, 20, 5,
        9, 14, 20, 5, 9, 14, 20, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 6, 10,
        15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
    ];
    const K: [u32; 64] = [
        0xd76aa478, 0xe8c7b756, 0x242070db, 0xc1bdceee, 0xf57c0faf, 0x4787c62a, 0xa8304613,
        0xfd469501, 0x698098d8, 0x8b44f7af, 0xffff5bb1, 0x895cd7be, 0x6b901122, 0xfd987193,
        0xa679438e, 0x49b40821, 0xf61e2562, 0xc040b340, 0x265e5a51, 0xe9b6c7aa, 0xd62f105d,
        0x02441453, 0xd8a1e681, 0xe7d3fbc8, 0x21e1cde6, 0xc33707d6, 0xf4d50d87, 0x455a14ed,
        0xa9e3e905, 0xfcefa3f8, 0x676f02d9, 0x8d2a4c8a, 0xfffa3942, 0x8771f681, 0x6d9d6122,
        0xfde5380c, 0xa4beea44, 0x4bdecfa9, 0xf6bb4b60, 0xbebfbc70, 0x289b7ec6, 0xeaa127fa,
        0xd4ef3085, 0x04881d05, 0xd9d4d039, 0xe6db99e5, 0x1fa27cf8, 0xc4ac5665, 0xf4292244,
        0x432aff97, 0xab9423a7, 0xfc93a039, 0x655b59c3, 0x8f0ccc92, 0xffeff47d, 0x85845dd1,
        0x6fa87e4f, 0xfe2ce6e0, 0xa3014314, 0x4e0811a1, 0xf7537e82, 0xbd3af235, 0x2ad7d2bb,
        0xeb86d391,
    ];

    let bit_len = (input.len() as u64).wrapping_mul(8);
    let mut padded = input.to_vec();
    padded.push(0x80);
    while padded.len() % 64 != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_le_bytes());

    let (mut a0, mut b0, mut c0, mut d0) =
        (0x67452301u32, 0xefcdab89u32, 0x98badcfeu32, 0x10325476u32);
    for chunk in padded.as_chunks::<64>().0 {
        let mut m = [0u32; 16];
        for (slot, word) in m.iter_mut().zip(chunk.as_chunks::<4>().0) {
            *slot = u32::from_le_bytes(*word);
        }
        let (mut a, mut b, mut c, mut d) = (a0, b0, c0, d0);
        for i in 0..64 {
            let (f, g): (u32, usize) = match i {
                0..=15 => ((b & c) | (!b & d), i),
                16..=31 => ((d & b) | (!d & c), (5 * i + 1) % 16),
                32..=47 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | !d), (7 * i) % 16),
            };
            let f = f.wrapping_add(a).wrapping_add(K[i]).wrapping_add(m[g]);
            a = d;
            d = c;
            c = b;
            b = b.wrapping_add(f.rotate_left(S[i]));
        }
        a0 = a0.wrapping_add(a);
        b0 = b0.wrapping_add(b);
        c0 = c0.wrapping_add(c);
        d0 = d0.wrapping_add(d);
    }
    let mut out = [0u8; 16];
    out[0..4].copy_from_slice(&a0.to_le_bytes());
    out[4..8].copy_from_slice(&b0.to_le_bytes());
    out[8..12].copy_from_slice(&c0.to_le_bytes());
    out[12..16].copy_from_slice(&d0.to_le_bytes());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    #[test]
    fn matches_otp_term_to_binary_and_md5() {
        let cases: [(Value, &[u8], &str); 5] = [
            (
                Value::atom("ok"),
                &[131, 100, 0, 2, 111, 107],
                "b67957af84a8dbb7e91998f80cc81d78",
            ),
            (
                Value::Int(42),
                &[131, 97, 42],
                "4be407b83f3a249c3aa6b30ad154f1c8",
            ),
            (
                Value::Binary(b"hello".to_vec()),
                &[131, 109, 0, 0, 0, 5, 104, 101, 108, 108, 111],
                "d16a071e6395e242a63b5d4f6059a9bc",
            ),
            (
                Value::list(vec![Value::Int(1), Value::Int(2), Value::Int(3)]),
                &[131, 107, 0, 3, 1, 2, 3],
                "2401959e97d871bb46325625439a2ad8",
            ),
            (
                Value::tuple(vec![
                    Value::atom("a"),
                    Value::Binary(b"b".to_vec()),
                    Value::list(vec![Value::nil(), Value::boolean(true)]),
                ]),
                &[
                    131, 104, 3, 100, 0, 1, 97, 109, 0, 0, 0, 1, 98, 108, 0, 0, 0, 2, 100, 0, 3,
                    110, 105, 108, 100, 0, 4, 116, 114, 117, 101, 106,
                ],
                "3b4b55259699f7e90a54645d9754b233",
            ),
        ];
        for (term, expected_bin, expected_md5) in cases {
            let Value::Binary(bin) = term_to_binary(&term).unwrap() else {
                panic!("binary");
            };
            assert_eq!(bin.as_slice(), expected_bin);
            let Value::Binary(digest) = md5(&Value::Binary(bin)).unwrap() else {
                panic!("md5");
            };
            assert_eq!(hex(&digest), expected_md5);
        }
    }
}
