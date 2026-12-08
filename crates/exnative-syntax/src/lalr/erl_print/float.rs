//! Floats as Erlang writes them in a term (`io_lib:write/1`, which `~tp`
//! uses): `float_to_list(F, [short])`, which OTP answers with Ryu's
//! `d2s_buffered_n` (erts/emulator/beam/bif.c). `d2s.rs` and `to_chars.rs`
//! are that code, adapted into Rust, so the digits it picks on a tie (where
//! a float lies exactly between two candidates of the shortest length) and
//! the notation it writes (decimal or scientific, the choice and the layout)
//! are OTP's own, with no rule of ours standing in for them. `table.rs` holds
//! its lookup tables, which `tools/gen-ryu-tables.lua` writes.

mod d2s;
mod table;
mod to_chars;

/// `float_to_list(f, [short])`.
pub(super) fn short(f: f64) -> String {
    // OTP passes a buffer of 256 bytes, where at most 26 are written.
    let mut buffer = [0u8; 64];
    let length = d2s::d2s_buffered_n(f, &mut buffer);
    String::from_utf8(buffer[..length].to_vec()).expect("Ryu writes ASCII")
}

#[cfg(test)]
mod tests {
    use super::short;

    // Some literals are a float's exact value, written out on purpose.
    #[allow(clippy::excessive_precision)]
    #[test]
    fn writes_floats_as_otp_does() {
        // Each text is pinned OTP's float_to_list(F, [short]).
        let cases = [
            (0.1, "0.1"),
            (1.0, "1.0"),
            (100.0, "100.0"),
            (1000.0, "1.0e3"),
            (123456.0, "123456.0"),
            (1.5e10, "1.5e10"),
            (0.001, "0.001"),
            (0.0001, "0.0001"),
            (0.00012, "1.2e-4"),
            (1.0e-5, "1.0e-5"),
            (9007199254740991.0, "9007199254740991.0"),
            (9007199254740992.0, "9.007199254740992e15"),
            (123.456, "123.456"),
            (-0.0, "-0.0"),
            (0.0, "0.0"),
            (-1.5, "-1.5"),
            (5.0e-324, "5.0e-324"),
            (1.7976931348623157e308, "1.7976931348623157e308"),
            (12345678.0, "12345678.0"),
            (1.0e7, "1.0e7"),
            // Exactly between two shortest candidates: OTP's Ryu takes the
            // even digit in some and the higher in others.
            (888495902872488.25, "888495902872488.2"),
            (1606131163074233.25, "1606131163074233.2"),
            (1352533888055823.25, "1352533888055823.2"),
            (-279134516255216.625, "-279134516255216.62"),
            (5.9604644775390625e-8, "5.960464477539063e-8"),
            (2.98023223876953125e-8, "2.9802322387695312e-8"),
        ];
        for (f, text) in cases {
            assert_eq!(short(f), text, "{f:?}");
        }
    }
}
