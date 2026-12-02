use super::{Integer, RuntimeError, checked_float, integer_float, integer_from_whole_float};
use ibig::{IBig, UBig, ops::UnsignedAbs};

pub(super) fn uniform_big(limit: &Integer) -> Result<Integer, RuntimeError> {
    let signed = limit.as_big();
    if let Ok(limit) = u64::try_from(signed.as_ref()) {
        return Ok(Integer::normalize(IBig::from(uniform_bounded(limit))));
    }

    let mut first = match next_word() {
        Word::Legacy(value) => {
            let product = checked_float(fraction(value) * integer_float(limit)?)?;
            let result = integer_from_whole_float(product.trunc());
            return Ok(Integer::normalize(result.as_big().as_ref() + IBig::from(1)));
        }
        Word::Modern(value) => value,
    };

    let limit = signed.as_ref().unsigned_abs();
    let mask = &limit - UBig::from(1u8);
    let power_of_two = (&limit & &mask) == UBig::from(0u8);
    let bits = EXSSS_BITS as usize;
    let min_bits = if power_of_two {
        mask.bit_len()
    } else {
        limit.bit_len() + 1
    };
    let words = min_bits.div_ceil(bits);
    let last_bucket = (UBig::from(1u8) << (words * bits)) - &limit;

    loop {
        let mut value = UBig::from(first);
        for _ in 1..words {
            value = (value << bits) | UBig::from(modern_word());
        }
        let residue = &value % &limit;
        if value - &residue <= last_bucket {
            return Ok(Integer::normalize(IBig::from(residue + UBig::from(1u8))));
        }
        first = modern_word();
    }
}
