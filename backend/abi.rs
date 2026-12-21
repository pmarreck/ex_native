// One ABI shared by the Wasm code generator and linked runtime.
macro_rules! operations {
    ($($op:ident),+ $(,)?) => {
        #[repr(i32)]
        #[derive(Clone, Copy)]
        pub enum Op { $($op),+ }
        impl TryFrom<i32> for Op {
            type Error = ();
            fn try_from(v: i32) -> Result<Self, ()> {
                $(if v == Self::$op as i32 { return Ok(Self::$op) })+
                Err(())
            }
        }
    }
}
operations!(
    Int,
    Float,
    Binary,
    Atom,
    Args,
    Tuple,
    List,
    Append,
    Item,
    Rest,
    ExactLength,
    MinLength,
    Truth,
    Print,
    Inspect,
    Stringify,
    Join,
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Ratio,
    Neg,
    Abs,
    Parse,
    Format,
    Sqrt,
    Eq,
    Ne,
    StrictEq,
    StrictNe,
    Lt,
    Le,
    Gt,
    Ge,
    Not,
    Match,
    Fail,
    Tick,
    StartTake,
    TakeBatch,
    FinishTake,
    JoinList,
    Sin,
    Cos,
    KeepState,
    Enter,
    Leave,
);
