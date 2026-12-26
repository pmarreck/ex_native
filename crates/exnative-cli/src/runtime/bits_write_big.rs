fn integer_low_byte(value: Integer) -> u8 {
    match value {
        Integer::Small(value) => value as u8,
        Integer::Big(value) => {
            let low = integer_magnitude(value.as_ref()).to_le_bytes()[0];
            if value.as_ref() < &IBig::from(0) {
                low.wrapping_neg()
            } else {
                low
            }
        }
    }
}

#[inline(always)]
fn append_aligned_integer(
    binary: Binary,
    value: Integer,
    width: usize,
    little: bool,
) -> Result<Binary, RuntimeError> {
    match value {
        Integer::Small(value) => append_aligned_small_integer(binary, value, width, little),
        Integer::Big(value) => {
            let mut writer = BitWriter::from_binary(binary)?;
            writer.big_integer(value, width, little)?;
            Ok(writer.into_binary())
        }
    }
}

impl BitWriter {
    #[inline(always)]
    fn any_integer(&mut self, value: Integer, width: usize, little: bool) -> Result<(), RuntimeError> {
        match value {
            Integer::Small(value) => self.small_integer(value, width, little),
            Integer::Big(value) => self.big_integer(value, width, little),
        }
    }

    #[inline(never)]
    fn big_integer(
        &mut self,
        value: crate::ExnShared<IBig>,
        width: usize,
        little: bool,
    ) -> Result<(), RuntimeError> {
        let negative = value.as_ref() < &IBig::from(0);
        let mut bytes = integer_magnitude(value.as_ref()).to_le_bytes();
        let fill = if negative {
            let mut carry = true;
            for byte in &mut bytes {
                let (value, overflow) = (!*byte).overflowing_add(u8::from(carry));
                *byte = value;
                carry = overflow;
            }
            255
        } else {
            0
        };
        self.write_integer(width, little, |bit, width| {
            let (index, shift) = (bit / 8, bit % 8);
            let low = u16::from(bytes.get(index).copied().unwrap_or(fill));
            let high = u16::from(bytes.get(index + 1).copied().unwrap_or(fill));
            (((high << 8 | low) >> shift) & ((1u16 << width) - 1)) as u8
        })
    }
}
