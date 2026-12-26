use ibig::IBig;
use std::borrow::Cow;

#[derive(Clone)]
enum Integer {
    Small(i64),
    Big(crate::ExnShared<IBig>),
}

impl Integer {
    #[inline]
    fn from_usize(value: usize) -> Self {
        match i64::try_from(value) {
            Ok(value) => Self::Small(value),
            Err(_) => Self::Big(crate::ExnShared::new(IBig::from(value))),
        }
    }

    fn from_decimal(value: &str) -> Result<Self, RuntimeError> {
        value
            .parse()
            .map(Self::normalize)
            .map_err(|_| RuntimeError::IntegerInvariant)
    }

    fn normalize(value: IBig) -> Self {
        match i64::try_from(&value) {
            Ok(value) => Self::Small(value),
            Err(_) => Self::Big(crate::ExnShared::new(value)),
        }
    }

    fn as_big(&self) -> Cow<'_, IBig> {
        match self {
            Self::Small(value) => Cow::Owned(IBig::from(*value)),
            Self::Big(value) => Cow::Borrowed(value),
        }
    }

    fn is_zero(&self) -> bool {
        match self {
            Self::Small(value) => *value == 0,
            Self::Big(value) => **value == IBig::from(0),
        }
    }
}

impl std::fmt::Display for Integer {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Small(value) => value.fmt(formatter),
            Self::Big(value) => value.fmt(formatter),
        }
    }
}

fn integer_unary(operation: Unary, value: Integer) -> Result<Integer, RuntimeError> {
    if let Integer::Small(small) = &value
        && let Some(result) = operation.checked(*small)
    {
        return Ok(Integer::Small(result));
    }
    let big = value.as_big();
    let result = match operation {
        Unary::Plus => return Ok(value),
        Unary::Negate => -big.as_ref(),
        Unary::Abs if big.as_ref() < &IBig::from(0) => -big.as_ref(),
        Unary::Abs => return Ok(value),
        Unary::BitNot => !big.as_ref(),
    };
    Ok(Integer::normalize(result))
}

#[inline(always)]
fn integer_binary(
    operation: BinaryOp,
    left: Integer,
    right: Integer,
    /*exn:integer site*/
) -> Result<Integer, RuntimeError> {
    if let (Integer::Small(small_left), Integer::Small(small_right)) = (&left, &right) {
        match operation.checked(*small_left, *small_right) {
            Ok(result) => return Ok(Integer::Small(result)),
            Err(CheckedError::ZeroDivisor) => return Err(/*exn:integer zero*/),
            Err(CheckedError::Overflow) => {}
        }
    }
    integer_binary_promoted(operation, left, right /*exn:integer forward*/)
}

#[cold]
#[inline(never)]
fn integer_binary_promoted(
    operation: BinaryOp,
    left: Integer,
    right: Integer,
    /*exn:integer site*/
) -> Result<Integer, RuntimeError> {
    if operation.needs_nonzero_rhs() && right.is_zero() {
        return Err(/*exn:integer zero*/);
    }
    if matches!(operation, BinaryOp::ShiftLeft | BinaryOp::ShiftRight) && right.is_zero() {
        return Ok(left);
    }
    let left = left.as_big();
    let right = right.as_big();
    let (left, right) = (left.as_ref(), right.as_ref());
    let result = match operation {
        BinaryOp::Add => left + right,
        BinaryOp::Subtract => left - right,
        BinaryOp::Multiply => left * right,
        BinaryOp::BitAnd => left & right,
        BinaryOp::BitOr => left | right,
        BinaryOp::BitXor => left ^ right,
        BinaryOp::ShiftLeft | BinaryOp::ShiftRight => return integer_shift(operation, left, right),
        BinaryOp::Divide => left / right,
        BinaryOp::Remainder => left % right,
        BinaryOp::FloorDivide | BinaryOp::CeilDivide | BinaryOp::Modulo => {
            let remainder = left % right;
            let zero = IBig::from(0);
            let inexact = remainder != zero;
            let same_sign = (remainder < zero) == (right < &zero);
            if operation == BinaryOp::Modulo {
                if inexact && !same_sign {
                    remainder + right
                } else {
                    remainder
                }
            } else {
                let quotient = left / right;
                let adjustment = operation.quotient_adjustment(inexact, same_sign);
                if adjustment == 0 {
                    quotient
                } else {
                    quotient + IBig::from(adjustment)
                }
            }
        }
    };
    Ok(Integer::normalize(result))
}

// The import is in here so that both go when nothing calls this.
fn integer_magnitude(value: &IBig) -> ibig::UBig {
    use ibig::ops::UnsignedAbs;
    value.unsigned_abs()
}

fn integer_shift(operation: BinaryOp, value: &IBig, shift: &IBig) -> Result<Integer, RuntimeError> {
    // OTP 28 on the qualified 64-bit target admits at most 65,535 64-bit
    // words in a shifted result. Check before allocating a promoted value.
    const SHIFT_RESULT_BITS: usize = 65_535 * 64;
    let zero = IBig::from(0);
    if value == &zero {
        return Ok(Integer::Small(0));
    }
    let count = i128::try_from(shift)
        .ok()
        .and_then(|signed| usize::try_from(signed.unsigned_abs()).ok())
        .unwrap_or(usize::MAX);
    let result = if operation.shifts_left(shift < &zero) {
        let magnitude = integer_magnitude(value);
        if magnitude.bit_len().saturating_add(count) > SHIFT_RESULT_BITS {
            return Err(RuntimeError::SystemLimit);
        }
        let shifted = IBig::from(magnitude << count);
        if value < &zero { -shifted } else { shifted }
    } else {
        value >> count
    };
    Ok(Integer::normalize(result))
}
