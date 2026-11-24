impl BitWriter {
    fn float(&mut self, value: f64, width: usize, little: bool) -> Result<(), RuntimeError> {
        let raw = match width {
            16 => u64::from(double_to_half(value)),
            32 => u64::from((value as f32).to_bits()),
            64 => value.to_bits(),
            _ => unreachable!("float width was checked before encoding"),
        };
        self.small_integer(raw as i64, width, little)
    }

    fn utf8(&mut self, value: char) -> Result<(), RuntimeError> {
        let mut encoded = [0; 4];
        let bytes = value.encode_utf8(&mut encoded).as_bytes();
        let start = self.reserve_bits(bytes.len() * 8)?;
        if start.is_multiple_of(8) {
            self.bytes[start / 8..start / 8 + bytes.len()].copy_from_slice(bytes);
        } else {
            for (index, byte) in bytes.iter().enumerate() {
                self.put_chunk(start + index * 8, 8, *byte);
            }
        }
        Ok(())
    }

    fn utf16(&mut self, value: char, little: bool) -> Result<(), RuntimeError> {
        let mut encoded = [0; 2];
        for word in value.encode_utf16(&mut encoded) {
            self.small_integer(i64::from(*word), 16, little)?;
        }
        Ok(())
    }

    fn utf32(&mut self, value: char, little: bool) -> Result<(), RuntimeError> {
        self.small_integer(i64::from(value as u32), 32, little)
    }
}

fn double_to_half(value: f64) -> u16 {
    let raw = value.to_bits();
    let sign = ((raw >> 48) & 0x8000) as u16;
    let exponent = ((raw >> 52) & 0x7ff) as i32 - 1023;
    let significand = (raw & ((1u64 << 52) - 1)) | (1u64 << 52);
    let magnitude = match exponent {
        ..=-26 => 0,
        -25..=-15 => round_shift(significand, (28 - exponent) as u32),
        -14..=15 => ((exponent + 14) as u16) * 1024 + round_shift(significand, 42),
        16.. => 0x7c00,
    };
    sign | magnitude
}

fn round_shift(value: u64, shift: u32) -> u16 {
    let keeping = value >> shift;
    let leftovers = value & ((1u64 << shift) - 1);
    let halfway = 1u64 << (shift - 1);
    (keeping + u64::from(leftovers > halfway || (leftovers == halfway && keeping % 2 != 0))) as u16
}
