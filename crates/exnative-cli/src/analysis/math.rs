use crate::analysis::Capability;
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum MathFunction {
    Constant {
        adapter: &'static str,
        bits: u64,
    },
    Computed {
        adapter: &'static str,
        call: MathCall,
    },
}

/// A `:math` function a generated program computes, and the library that
/// computes it.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct MathCall {
    pub library: MathLibrary,
    pub function: &'static str,
}

/// The libraries behind the `:math` functions
/// (docs/decisions/0014-correctly-rounded-math.md).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum MathLibrary {
    /// The libm crate, for `ceil`, `floor`, `fmod` and `sqrt`, whose results
    /// are exact.
    Libm,
    /// core_math_rs, the Rust translation of CORE-MATH, for the twenty
    /// transcendental functions, whose results it rounds correctly.
    CoreMath,
}

impl MathLibrary {
    pub const ALL: [Self; 2] = [Self::Libm, Self::CoreMath];

    /// The reachability capability of a program that calls the library.
    pub fn capability(self) -> Capability {
        match self {
            Self::Libm => Capability::PORTABLE_MATH,
            Self::CoreMath => Capability::CORRECTLY_ROUNDED_MATH,
        }
    }

    /// The crates a program that calls the library links: core_math_rs
    /// computes fused multiply-adds with libm's `fma` where the target has no
    /// instruction for them.
    pub fn linked_crates(self) -> &'static [&'static str] {
        match self {
            Self::Libm => &["libm"],
            Self::CoreMath => &["core_math_rs", "libm"],
        }
    }
}

macro_rules! computed {
    ($($library:ident: $($function:ident / $width:literal),+;)+) => {
        /// Every function the libraries compute, with its adapter label.
        pub const COMPUTED: &[(&str, usize, MathCall)] = &[
            $($((
                concat!("math.", stringify!($function), "/", stringify!($width)),
                $width,
                MathCall {
                    library: MathLibrary::$library,
                    function: stringify!($function),
                },
            ),)+)+
        ];
    };
}

computed!(
    Libm: ceil / 1, floor / 1, fmod / 2, sqrt / 1;
    CoreMath:
        acos / 1,
        acosh / 1,
        asin / 1,
        asinh / 1,
        atan / 1,
        atan2 / 2,
        atanh / 1,
        cos / 1,
        cosh / 1,
        erf / 1,
        erfc / 1,
        exp / 1,
        log / 1,
        log10 / 1,
        log2 / 1,
        pow / 2,
        sin / 1,
        sinh / 1,
        tan / 1,
        tanh / 1;
);

impl MathFunction {
    pub(super) fn resolve(name: &str, arity: usize) -> Option<Self> {
        match (name, arity) {
            ("pi", 0) => Some(Self::Constant {
                adapter: "math.pi/0",
                bits: std::f64::consts::PI.to_bits(),
            }),
            ("tau", 0) => Some(Self::Constant {
                adapter: "math.tau/0",
                bits: std::f64::consts::TAU.to_bits(),
            }),
            _ => COMPUTED
                .iter()
                .find(|(_, width, call)| call.function == name && *width == arity)
                .map(|&(adapter, _, call)| Self::Computed { adapter, call }),
        }
    }

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Constant { adapter, .. } | Self::Computed { adapter, .. } => adapter,
        }
    }
}
