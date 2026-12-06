use super::{Representation, Shape, Type, references};
use crate::analysis::PosixCalendar;

const BADARG: &str = r#"RuntimeError::BifArgument("")"#;

fn integer(value: &str, ty: Type, rep: Representation<'_>) -> String {
    references::variants(value, ty, "_number", rep.shapes, |value, ty| {
        if ty != Type::Integer {
            "None".into()
        } else if rep.bigint {
            format!(
                "match {value} {{ Integer::Small(value) => Some(*value), Integer::Big(value) => i64::try_from(value.as_ref()).ok() }}"
            )
        } else {
            format!("Some(*{value})")
        }
    })
}

fn parts(value: &str, ty: Type, rep: Representation<'_>) -> String {
    references::variants(value, ty, "_parts", rep.shapes, |value, ty| {
        let Some(Shape::Tuple(fields)) = rep.shapes.get(ty) else {
            return "None".into();
        };
        let [first, second, third] = fields.as_slice() else {
            return "None".into();
        };
        let first = integer(&format!("&({value}).0"), *first, rep);
        let second = integer(&format!("&({value}).1"), *second, rep);
        let third = integer(&format!("&({value}).2"), *third, rep);
        format!("Some([({first})?, ({second})?, ({third})?])")
    })
}

fn utc_input(ty: Type, rep: Representation<'_>) -> String {
    references::variants("&_calendar", ty, "_pair", rep.shapes, |value, ty| {
        let Some(Shape::Tuple(fields)) = rep.shapes.get(ty) else {
            return "None".into();
        };
        let [date, time] = fields.as_slice() else {
            return "None".into();
        };
        let date = parts(&format!("&({value}).0"), *date, rep);
        let time = parts(&format!("&({value}).1"), *time, rep);
        format!("(|| Some((({date})?, ({time})?)))()")
    })
}

pub(super) fn outcome(operation: PosixCalendar, ty: Type, rep: Representation<'_>) -> String {
    let convert = |value: &str| {
        if rep.bigint {
            format!("Integer::Small({value})")
        } else {
            value.into()
        }
    };
    let utc_parts = |call: &str| {
        let [y, m, d, h, minute, s] = ["y", "m", "d", "h", "minute", "s"].map(convert);
        format!(
            "let ([y, m, d], [h, minute, s]) = {call};
             crate::ExnShared::new((crate::ExnShared::new(({y}, {m}, {d})), crate::ExnShared::new(({h}, {minute}, {s}))))"
        )
    };
    match operation {
        PosixCalendar::ToUtc => {
            let seconds = integer("&_calendar", ty, rep);
            let result = utc_parts(&format!("posix_to_utc(_seconds.ok_or({BADARG})?)"));
            format!(
                "let _seconds: Option<i64> = {seconds};
                 {result}"
            )
        }
        operation @ (PosixCalendar::FromUtc | PosixCalendar::ToLocal) => {
            let input = utc_input(ty, rep);
            let result = if operation == PosixCalendar::FromUtc {
                convert(&format!("utc_to_posix(date, time).ok_or({BADARG})?"))
            } else {
                utc_parts(&format!("utc_to_local(date, time).ok_or({BADARG})?"))
            };
            format!(
                "let _parts: Option<([i64; 3], [i64; 3])> = {input};
                 let (date, time) = _parts.ok_or({BADARG})?;
                 {result}"
            )
        }
    }
}
