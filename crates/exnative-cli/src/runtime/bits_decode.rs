impl BitView<'_> {
    fn float(&self, offset: usize, width: usize, little: bool) -> Option<u64> {
        if !matches!(width, 16 | 32 | 64) {
            return None;
        }
        debug_assert!(self.checked_end(offset, width).is_some());
        let raw = self.integer(offset, width, little, false) as u64;
        let value = match width {
            16 => half_to_double(raw as u16),
            32 => f64::from(f32::from_bits(raw as u32)),
            64 => f64::from_bits(raw),
            _ => unreachable!(),
        };
        value.is_finite().then(|| value.to_bits())
    }

    fn utf8(&self, start: usize) -> Option<(i64, usize)> {
        let first = self.code_unit(start, 8, false)? as u8;
        let count = match first {
            0..=0x7f => return Some((i64::from(first), start + 8)),
            0xc2..=0xdf => 2,
            0xe0..=0xef => 3,
            0xf0..=0xf4 => 4,
            _ => return None,
        };
        let end = self.checked_end(start, count * 8)?;
        let mut bytes = [first, 0, 0, 0];
        for (index, byte) in bytes.iter_mut().enumerate().take(count).skip(1) {
            *byte = self.chunk(start + index * 8, 8) as u8;
        }
        let character = std::str::from_utf8(&bytes[..count]).ok()?.chars().next()?;
        Some((i64::from(character as u32), end))
    }

    fn utf16(&self, start: usize, little: bool) -> Option<(i64, usize)> {
        let first = self.code_unit(start, 16, little)?;
        let (point, end) = if (0xd800..=0xdbff).contains(&first) {
            let second = self.code_unit(start + 16, 16, little)?;
            if !(0xdc00..=0xdfff).contains(&second) {
                return None;
            }
            (0x10000 + ((first - 0xd800) << 10) + (second - 0xdc00), start + 32)
        } else {
            (first, start + 16)
        };
        let character = char::from_u32(point)?;
        Some((i64::from(character as u32), end))
    }

    fn utf32(&self, start: usize, little: bool) -> Option<(i64, usize)> {
        let character = char::from_u32(self.code_unit(start, 32, little)?)?;
        Some((i64::from(character as u32), start + 32))
    }

    fn code_unit(&self, start: usize, width: usize, little: bool) -> Option<u32> {
        self.checked_end(start, width)?;
        Some(self.integer(start, width, little, false) as u32)
    }
}

fn half_to_double(raw: u16) -> f64 {
    let exponent = (raw >> 10) & 31;
    let fraction = raw & 1023;
    let magnitude = match exponent {
        0 => f64::from(fraction) / 16_777_216.0,
        31 => f64::INFINITY,
        _ => f64::from_bits((u64::from(exponent + 1008) << 52) | (u64::from(fraction) << 42)),
    };
    if raw & 0x8000 != 0 { -magnitude } else { magnitude }
}
