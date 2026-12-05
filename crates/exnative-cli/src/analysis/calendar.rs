use super::pattern::{CaseClause, MatchCheck, MatchFailure};
use super::{Analyzer, Comparison, ExprKind, Type, TypedExpr};
use crate::diagnostic::{Diagnostic, Span};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Callback {
    WallPeriod,
    UtcPeriod,
    DayRollover,
    ToIsoDays,
    FromIsoDays,
    FormatDateTime,
    FormatNaiveDateTime,
    ClockToFraction,
    ClockFromFraction,
    BeginningOfDay,
    EndOfDay,
    ValidDate,
    ValidTime,
    ShiftDate,
    ShiftTime,
    ShiftNaiveDateTime,
    FormatDate,
    FormatTime,
    DayOfWeek,
    DayOfYear,
    QuarterOfYear,
    YearOfEra,
    DayOfEra,
    DaysInMonth,
    MonthsInYear,
    LeapYear,
}

impl Callback {
    pub(super) fn adapter_name(self) -> &'static str {
        match self {
            Self::WallPeriod => "exnative_bif.calendar_wall_period/3",
            Self::UtcPeriod => "exnative_bif.calendar_utc_period/3",
            Self::DayRollover => "exnative_bif.calendar_day_rollover/1",
            Self::ToIsoDays => "exnative_bif.calendar_to_iso_days/8",
            Self::FromIsoDays => "exnative_bif.calendar_from_iso_days/2",
            Self::FormatDateTime => "exnative_bif.calendar_datetime_to_string/12",
            Self::FormatNaiveDateTime => "exnative_bif.calendar_naive_datetime_to_string/8",
            Self::ClockToFraction => "exnative_bif.calendar_time_to_day_fraction/5",
            Self::ClockFromFraction => "exnative_bif.calendar_time_from_day_fraction/2",
            Self::BeginningOfDay => "exnative_bif.calendar_iso_days_to_beginning_of_day/2",
            Self::EndOfDay => "exnative_bif.calendar_iso_days_to_end_of_day/2",
            Self::ValidDate => "exnative_bif.calendar_valid_date/4",
            Self::ValidTime => "exnative_bif.calendar_valid_time/5",
            Self::ShiftDate => "exnative_bif.calendar_shift_date/5",
            Self::ShiftTime => "exnative_bif.calendar_shift_time/6",
            Self::ShiftNaiveDateTime => "exnative_bif.calendar_shift_naive_datetime/9",
            Self::FormatDate => "exnative_bif.calendar_date_to_string/4",
            Self::FormatTime => "exnative_bif.calendar_time_to_string/5",
            Self::DayOfWeek => "exnative_bif.calendar_day_of_week/5",
            Self::DayOfYear => "exnative_bif.calendar_day_of_year/4",
            Self::QuarterOfYear => "exnative_bif.calendar_quarter_of_year/4",
            Self::YearOfEra => "exnative_bif.calendar_year_of_era/4",
            Self::DayOfEra => "exnative_bif.calendar_day_of_era/4",
            Self::DaysInMonth => "exnative_bif.calendar_days_in_month/3",
            Self::MonthsInYear => "exnative_bif.calendar_months_in_year/2",
            Self::LeapYear => "exnative_bif.calendar_leap_year/2",
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::WallPeriod => "time_zone_periods_from_wall_datetime",
            Self::UtcPeriod => "time_zone_period_from_utc_iso_days",
            Self::DayRollover => "day_rollover_relative_to_midnight_utc",
            Self::ToIsoDays => "naive_datetime_to_iso_days",
            Self::FromIsoDays => "naive_datetime_from_iso_days",
            Self::FormatDateTime => "datetime_to_string",
            Self::FormatNaiveDateTime => "naive_datetime_to_string",
            Self::ClockToFraction => "time_to_day_fraction",
            Self::ClockFromFraction => "time_from_day_fraction",
            Self::BeginningOfDay => "iso_days_to_beginning_of_day",
            Self::EndOfDay => "iso_days_to_end_of_day",
            Self::ValidDate => "valid_date?",
            Self::ValidTime => "valid_time?",
            Self::ShiftDate => "shift_date",
            Self::ShiftTime => "shift_time",
            Self::ShiftNaiveDateTime => "shift_naive_datetime",
            Self::FormatDate => "date_to_string",
            Self::FormatTime => "time_to_string",
            Self::DayOfWeek => "day_of_week",
            Self::DayOfYear => "day_of_year",
            Self::QuarterOfYear => "quarter_of_year",
            Self::YearOfEra => "year_of_era",
            Self::DayOfEra => "day_of_era",
            Self::DaysInMonth => "days_in_month",
            Self::MonthsInYear => "months_in_year",
            Self::LeapYear => "leap_year?",
        }
    }
}

impl Analyzer<'_> {
    pub(super) fn lower_calendar_callback(
        &mut self,
        callback: Callback,
        operands: Vec<TypedExpr>,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let name = callback.name();
        let arity = operands.len() - 1;
        let receiver = &operands[0];
        if receiver.ty != Type::Atom {
            return Err(self.reject(
                "EXN-TYPE",
                "the calendar callback receiver must be a module atom",
                &receiver.span,
            ));
        }

        // All branches refer to the same evaluated arguments. Only the
        // selected, compiled callback runs.
        let input = |subject: usize| TypedExpr {
            id: format!("{}.calendar.operand.{subject}", receiver.id),
            span: operands[subject].span.clone(),
            ty: operands[subject].ty,
            kind: ExprKind::CaseValue {
                subject,
                steps: Vec::new(),
            },
        };
        let id = |suffix: &str| format!("{}.calendar.{suffix}", receiver.id);
        let literal = self.literal_module(receiver);
        let candidates: Vec<_> = self
            .definitions
            .iter()
            .filter_map(|(target, definition)| {
                let atom = definition.module_atom.as_ref()?;
                (definition.public
                    && target.name == name
                    && target.arity == arity
                    && literal.as_ref().is_none_or(|literal| literal == atom))
                .then(|| (atom.clone(), target.clone()))
            })
            .collect();

        let mut clauses = Vec::with_capacity(candidates.len() + 1);
        for (atom, target) in candidates {
            let arguments = (1..operands.len()).map(input).collect();
            let (ty, kind) = self.lower_call(target, None, arguments, span)?;
            let check = TypedExpr {
                id: id("matches"),
                span: span.clone(),
                ty: Type::Atom,
                kind: ExprKind::Compare(
                    Comparison::ExactEqual,
                    Box::new(input(0)),
                    Box::new(TypedExpr {
                        id: id("provider"),
                        span: span.clone(),
                        ty: Type::Atom,
                        kind: ExprKind::Atom(atom),
                    }),
                ),
            };
            clauses.push(CaseClause {
                checks: vec![MatchCheck::Predicate(check)],
                bindings: Vec::new(),
                guards: Vec::new(),
                body: TypedExpr {
                    id: id("callback"),
                    span: span.clone(),
                    ty,
                    kind,
                },
            });
        }

        clauses.push(CaseClause {
            checks: Vec::new(),
            bindings: Vec::new(),
            guards: Vec::new(),
            body: TypedExpr {
                id: id("undefined"),
                span: span.clone(),
                ty: Type::Atom,
                kind: ExprKind::UndefinedCalendarCallback {
                    module: Box::new(input(0)),
                    function: name,
                    arity,
                },
            },
        });
        match callback {
            Callback::WallPeriod | Callback::UtcPeriod => {
                self.record_capability(
                    "time-zone-database",
                    "select a compiled time zone database",
                );
            }
            Callback::DayRollover => {
                self.record_capability(
                    "calendar-callback",
                    "read a compiled calendar's day rollover",
                );
            }
            Callback::ToIsoDays
            | Callback::FromIsoDays
            | Callback::ClockToFraction
            | Callback::ClockFromFraction => {
                self.record_capability("calendar-callback", "convert through a compiled calendar");
            }
            Callback::FormatDateTime
            | Callback::FormatNaiveDateTime
            | Callback::FormatDate
            | Callback::FormatTime => {
                self.record_capability("calendar-callback", "format through a compiled calendar");
            }
            Callback::ValidDate => {
                self.record_capability(
                    "calendar-callback",
                    "validate a date in a compiled calendar",
                );
            }
            Callback::ValidTime => {
                self.record_capability(
                    "calendar-callback",
                    "validate a time in a compiled calendar",
                );
            }
            Callback::ShiftDate | Callback::ShiftTime | Callback::ShiftNaiveDateTime => {
                self.record_capability("calendar-callback", "shift through a compiled calendar");
            }
            Callback::DayOfWeek
            | Callback::DayOfYear
            | Callback::QuarterOfYear
            | Callback::YearOfEra
            | Callback::DayOfEra
            | Callback::DaysInMonth
            | Callback::MonthsInYear
            | Callback::LeapYear => {
                self.record_capability("calendar-callback", "query a compiled calendar date");
            }
            Callback::BeginningOfDay | Callback::EndOfDay => {
                self.record_capability(
                    "calendar-callback",
                    "find a compiled calendar's day boundary",
                );
            }
        }
        self.record_capability("function-apply", "undefined calendar callback");
        Ok(self.case_expression(operands, clauses, true, MatchFailure::Unreachable))
    }
}
