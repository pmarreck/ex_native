use crate::analysis::Capability;
#[derive(Clone, Copy)]
pub enum DeprecatedTimeUnit {
    Seconds,
    Milliseconds,
    Microseconds,
    Nanoseconds,
    MilliSeconds,
    MicroSeconds,
    NanoSeconds,
}

impl DeprecatedTimeUnit {
    pub(super) fn from_atom(atom: &str) -> Option<Self> {
        Some(match atom {
            "seconds" => Self::Seconds,
            "milliseconds" => Self::Milliseconds,
            "microseconds" => Self::Microseconds,
            "nanoseconds" => Self::Nanoseconds,
            "milli_seconds" => Self::MilliSeconds,
            "micro_seconds" => Self::MicroSeconds,
            "nano_seconds" => Self::NanoSeconds,
            _ => return None,
        })
    }

    pub fn atom_and_parts(self) -> (&'static str, i64) {
        match self {
            Self::Seconds => ("seconds", 1),
            Self::Milliseconds => ("milliseconds", 1_000),
            Self::Microseconds => ("microseconds", 1_000_000),
            Self::Nanoseconds => ("nanoseconds", 1_000_000_000),
            Self::MilliSeconds => ("milli_seconds", 1_000),
            Self::MicroSeconds => ("micro_seconds", 1_000_000),
            Self::NanoSeconds => ("nano_seconds", 1_000_000_000),
        }
    }
}
use super::{
    Adapter, Analyzer, Clock, ExprKind, FunctionId, NATIVE_TIME_PARTS, Type, TypedExpr, UnitSource,
    time_unit_parts,
};
use crate::diagnostic::{Diagnostic, Span};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum SystemTime {
    Convert,
    Monotonic,
    System,
    Os,
    Offset,
}

impl SystemTime {
    fn helper(self) -> &'static str {
        match self {
            Self::Convert => "convert_time_unit",
            Self::Monotonic => "monotonic_time",
            Self::System => "system_time",
            Self::Os => "os_time",
            Self::Offset => "time_offset",
        }
    }

    pub(super) fn adapter(self) -> &'static str {
        match self {
            Self::Convert => "System.convert_time_unit/3",
            Self::Monotonic => "System.monotonic_time/1",
            Self::System => "System.system_time/1",
            Self::Os => "System.os_time/1",
            Self::Offset => "System.time_offset/1",
        }
    }
}

impl Analyzer<'_> {
    pub(super) fn lower_system_time(
        &mut self,
        operation: SystemTime,
        mut arguments: Vec<TypedExpr>,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let caller = self.stack_origin();
        let key = format!("{}.{}/{}", caller.module, caller.name, caller.arity);
        arguments.push(TypedExpr {
            id: "<time-warning-caller>".into(),
            span: span.clone(),
            ty: self.shapes.atom(&key),
            kind: ExprKind::Atom(key),
        });
        let helper = FunctionId::new(
            "ExNative.Native.SystemTime",
            operation.helper(),
            arguments.len(),
        );
        self.lower_call(helper, None, arguments, span)
    }
    pub(super) fn clock_time(
        &mut self,
        adapter: Adapter,
        clock: Clock,
        unit: Option<TypedExpr>,
    ) -> (Type, ExprKind) {
        let mut operands = Vec::new();
        let unit = unit.map(|unit| unit_source(unit, &mut operands));
        // A unit finer than the nanosecond, or one known only at run
        // time, can exceed 64 bits.
        if unit.is_some_and(
            |unit| !matches!(unit, UnitSource::Parts(parts) if parts <= NATIVE_TIME_PARTS),
        ) {
            self.record_capability(Capability::BIGINT, adapter.name());
        }
        self.record_capability(Capability::TIME, adapter.name());
        if matches!(clock, Clock::System | Clock::Offset) {
            self.record_capability(Capability::VM_CLOCK, adapter.name());
        }
        (
            Type::Integer,
            ExprKind::ClockTime {
                clock,
                unit,
                operands,
                origin: self.source_origin(),
            },
        )
    }

    pub(super) fn deprecated_time_unit(
        &mut self,
        adapter: Adapter,
        args: Vec<TypedExpr>,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let mut args = args.into_iter();
        let unit = args.next().expect("resolved deprecated unit arity");
        let caller = args.next().expect("resolved time warning caller");
        let known = self
            .literal_module(&unit)
            .and_then(|atom| DeprecatedTimeUnit::from_atom(&atom));
        let Some(unit) = known else {
            return Err(self.reject(
                "EXN-UNSUPPORTED",
                "deprecated time-unit warning requires a known legacy unit",
                span,
            ));
        };
        if !caller.ty.is_atom() {
            return Err(self.reject(
                "EXN-TYPE",
                "the time-unit warning caller must be an atom",
                &caller.span,
            ));
        }
        self.record_capability(Capability::TIME_UNIT_WARNING, adapter.name());
        Ok((
            Type::Integer,
            ExprKind::DeprecatedTimeUnit {
                unit,
                caller: Box::new(caller),
            },
        ))
    }

    pub(super) fn convert_time_unit(
        &mut self,
        adapter: Adapter,
        args: Vec<TypedExpr>,
    ) -> (Type, ExprKind) {
        let mut args = args.into_iter();
        let time = args.next().expect("resolved convert_time_unit time");
        let from = args.next().expect("resolved convert_time_unit from");
        let to = args.next().expect("resolved convert_time_unit to");
        let integer_time = time.ty.is_integer();
        let mut operands = vec![time];
        let from = unit_source(from, &mut operands);
        let to = unit_source(to, &mut operands);
        // Converting to a finer unit can exceed 64 bits; a coarser
        // one cannot outgrow its input.
        if !integer_time
            || !matches!((from, to), (UnitSource::Parts(from), UnitSource::Parts(to)) if to <= from)
        {
            self.record_capability(Capability::BIGINT, adapter.name());
        }
        self.record_capability(Capability::TIME, adapter.name());
        (
            Type::Integer,
            ExprKind::ConvertTimeUnit {
                operands,
                from,
                to,
                origin: self.source_origin(),
            },
        )
    }
}

fn unit_source(unit: TypedExpr, operands: &mut Vec<TypedExpr>) -> UnitSource {
    if let Some(parts) = time_unit_parts(&unit.kind).flatten() {
        UnitSource::Parts(parts)
    } else {
        operands.push(unit);
        UnitSource::Operand(operands.len() - 1)
    }
}
