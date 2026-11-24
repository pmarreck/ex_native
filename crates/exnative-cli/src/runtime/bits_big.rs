impl BitView<'_> {
    fn wide_integer(&self, offset: usize, width: usize, little: bool, signed: bool) -> Integer {
        if width < 64 || (width == 64 && signed) {
            return Integer::Small(self.integer(offset, width, little, signed));
        }

        debug_assert!(offset + width <= self.bits);
        let position = self.start + offset;
        let magnitude = if position.is_multiple_of(8) && width.is_multiple_of(8) {
            let bytes = &self.bytes[position / 8..(position + width) / 8];
            if little {
                ibig::UBig::from_le_bytes(bytes)
            } else {
                ibig::UBig::from_be_bytes(bytes)
            }
        } else {
            let bytes: Vec<_> = (0..width)
                .step_by(8)
                .map(|consumed| {
                    let size = (width - consumed).min(8);
                    let position = if little {
                        offset + consumed
                    } else {
                        offset + width - consumed - size
                    };
                    self.chunk(position, size) as u8
                })
                .collect();
            ibig::UBig::from_le_bytes(&bytes)
        };

        let sign_position = if little {
            offset + (width - 1) / 8 * 8
        } else {
            offset
        };
        let value = ibig::IBig::from(magnitude);
        if signed && self.chunk(sign_position, 1) != 0 {
            Integer::normalize(value - (ibig::IBig::from(1) << width))
        } else {
            Integer::normalize(value)
        }
    }
}
