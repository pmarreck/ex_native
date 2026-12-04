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

pub(super) fn outcome(operation: PosixCalendar, ty: Type, rep: Representation<'_>) -> String {
    let convert = |value: &str| {
        if rep.bigint {
            format!("Integer::Small({value})")
        } else {
            value.into()
        }
    };
    match operation {
        PosixCalendar::ToUtc => {
            let seconds = integer("&_calendar", ty, rep);
            let [y, m, d, h, minute, s] = ["y", "m", "d", "h", "minute", "s"].map(convert);
            format!(
                "let _seconds: Option<i64> = {seconds};
                 let ([y, m, d], [h, minute, s]) = posix_to_utc(_seconds.ok_or({BADARG})?);
                 crate::ExnShared::new((crate::ExnShared::new(({y}, {m}, {d})), crate::ExnShared::new(({h}, {minute}, {s}))))"
            )
        }
        PosixCalendar::FromUtc => {
            let seconds =
                references::variants("&_calendar", ty, "_pair", rep.shapes, |value, ty| {
                    let Some(Shape::Tuple(fields)) = rep.shapes.get(ty) else {
                        return "None".into();
                    };
                    let [date, time] = fields.as_slice() else {
                        return "None".into();
                    };
                    let date = parts(&format!("&({value}).0"), *date, rep);
                    let time = parts(&format!("&({value}).1"), *time, rep);
                    format!("(move || utc_to_posix(({date})?, ({time})?))()")
                });
            let result = convert(&format!("_seconds.ok_or({BADARG})?"));
            format!("let _seconds: Option<i64> = {seconds}; {result}")
        }
    }
}
