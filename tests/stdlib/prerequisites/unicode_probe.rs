mod normalize;

use normalize::{Form, NormalizeError, normalize};
use std::fmt::Write;
use std::io::{self, BufRead};

fn main() -> io::Result<()> {
    let mut comparisons = 0;
    let mut differences = 0;
    for line in io::stdin().lock().lines() {
        let line = line?;
        let fields: Vec<_> = line.split('\t').collect();
        let [source, nfc, nfd, nfkc, nfkd] = fields.as_slice() else {
            panic!("invalid normalization test row: {line}");
        };
        let bytes = from_hex(source);
        for (form, expected) in [
            (Form::Nfc, nfc),
            (Form::Nfd, nfd),
            (Form::Nfkc, nfkc),
            (Form::Nfkd, nfkd),
        ] {
            let actual = match normalize(&bytes, form) {
                Ok(normalized) => hex(normalized.as_bytes()),
                Err(NormalizeError::Invalid { prefix, offset }) => {
                    format!("{}:{}", hex(prefix.as_bytes()), hex(&bytes[offset..]))
                }
                Err(NormalizeError::BadArgument) => "badarg".to_owned(),
            };
            if actual.as_str() != *expected {
                differences += 1;
                if differences <= 20 {
                    eprintln!("{form:?} input {source}: Rust {actual}, BEAM {expected}");
                }
            }
            comparisons += 1;
        }
    }
    assert!(comparisons >= 260_000);
    println!("{comparisons} native normalization comparisons with pinned OTP");
    assert_eq!(differences, 0, "normalization differences");
    Ok(())
}

fn from_hex(hex: &str) -> Vec<u8> {
    assert_eq!(hex.len() % 2, 0);
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect()
}

fn hex(bytes: &[u8]) -> String {
    let mut output = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        write!(&mut output, "{byte:02x}").unwrap();
    }
    output
}
