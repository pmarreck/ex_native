#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum MathFunction {
    Constant {
        adapter: &'static str,
        bits: u64,
    },
    Libm {
        adapter: &'static str,
        function: &'static str,
    },
}

impl MathFunction {
    pub(super) fn resolve(name: &str, arity: usize) -> Option<Self> {
        macro_rules! libm {
            ($($function:ident / $width:literal),+ $(,)?) => {
                match (name, arity) {
                    ("pi", 0) => Some(Self::Constant {
                        adapter: "math.pi/0",
                        bits: std::f64::consts::PI.to_bits(),
                    }),
                    ("tau", 0) => Some(Self::Constant {
                        adapter: "math.tau/0",
                        bits: std::f64::consts::TAU.to_bits(),
                    }),
                    $((stringify!($function), $width) => Some(Self::Libm {
                        adapter: concat!("math.", stringify!($function), "/", stringify!($width)),
                        function: stringify!($function),
                    }),)+
                    _ => None,
                }
            }
        }
        libm!(
            acos / 1,
            acosh / 1,
            asin / 1,
            asinh / 1,
            atan / 1,
            atan2 / 2,
            atanh / 1,
            ceil / 1,
            cos / 1,
            cosh / 1,
            erf / 1,
            erfc / 1,
            exp / 1,
            floor / 1,
            fmod / 2,
            log / 1,
            log10 / 1,
            log2 / 1,
            pow / 2,
            sin / 1,
            sinh / 1,
            sqrt / 1,
            tan / 1,
            tanh / 1,
        )
    }

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Constant { adapter, .. } | Self::Libm { adapter, .. } => adapter,
        }
    }
}
