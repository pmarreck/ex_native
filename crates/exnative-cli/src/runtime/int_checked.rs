#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Unary {
    Plus,
    Negate,
    Abs,
    BitNot,
}

impl Unary {
    pub(super) fn checked(self, value: i64) -> Option<i64> {
        match self {
            Self::Plus => Some(value),
            Self::Negate => value.checked_neg(),
            Self::Abs => value.checked_abs(),
            Self::BitNot => Some(!value),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[allow(dead_code, reason = "each program uses only some operators")]
pub(super) enum BinaryOp {
    Add,
    Subtract,
    Multiply,
    Divide,
    Remainder,
    FloorDivide,
    CeilDivide,
    Modulo,
    BitAnd,
    BitOr,
    BitXor,
    ShiftLeft,
    ShiftRight,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CheckedError {
    Overflow,
    ZeroDivisor,
}

impl BinaryOp {
    pub(super) fn needs_nonzero_rhs(self) -> bool {
        matches!(
            self,
            Self::Divide | Self::Remainder | Self::FloorDivide | Self::CeilDivide | Self::Modulo
        )
    }

    #[inline(always)]
    pub(super) fn checked(self, left: i64, right: i64) -> Result<i64, CheckedError> {
        if self.needs_nonzero_rhs() && right == 0 {
            return Err(CheckedError::ZeroDivisor);
        }
        match self {
            Self::Add => left.checked_add(right),
            Self::Subtract => left.checked_sub(right),
            Self::Multiply => left.checked_mul(right),
            Self::BitAnd => Some(left & right),
            Self::BitOr => Some(left | right),
            Self::BitXor => Some(left ^ right),
            Self::ShiftLeft | Self::ShiftRight => {
                let count = right.unsigned_abs();
                if self.shifts_left(right < 0) {
                    if left == 0 {
                        Some(0)
                    } else if count < u64::from(i64::BITS) {
                        i64::try_from(i128::from(left) << count).ok()
                    } else {
                        None
                    }
                } else {
                    Some(left >> count.min(u64::from(i64::BITS - 1)))
                }
            }
            Self::Divide => left.checked_div(right),
            Self::Remainder | Self::Modulo => {
                // The remainder is representable even for MIN / -1.
                let remainder = if right == -1 { 0 } else { left % right };
                if matches!(self, Self::Modulo) && remainder != 0 && (remainder < 0) != (right < 0)
                {
                    Some(remainder + right)
                } else {
                    Some(remainder)
                }
            }
            Self::FloorDivide | Self::CeilDivide => left.checked_div(right).map(|quotient| {
                let remainder = left % right;
                quotient + self.quotient_adjustment(remainder != 0, (remainder < 0) == (right < 0))
            }),
        }
        .ok_or(CheckedError::Overflow)
    }

    pub(super) fn quotient_adjustment(self, inexact: bool, same_sign: bool) -> i64 {
        match (self, inexact, same_sign) {
            (Self::FloorDivide, true, false) => -1,
            (Self::CeilDivide, true, true) => 1,
            _ => 0,
        }
    }

    pub(super) fn shifts_left(self, negative: bool) -> bool {
        matches!(self, Self::ShiftLeft) != negative
    }
}
