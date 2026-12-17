use super::{Representation, Shape, Type, builtin_function_clause};
use crate::analysis::{HomeDirectory, SystemInfoCall, SystemInfoItem, WorkingDirectory};
use crate::shapes::Repr;
use std::fmt::Write;

pub(super) fn information(call: &SystemInfoCall, result: Type, rep: Representation<'_>) -> String {
    let value = |item, ty: Type| {
        let text = match item {
            SystemInfoItem::Endian => {
                r#"if cfg!(target_endian = "little") { "little" } else { "big" }"#.into()
            }
            SystemInfoItem::OtpRelease => {
                let release = env!("EXN_OTP_RELEASE");
                if ty.is_binary() {
                    let bytes = release.as_bytes();
                    if rep.owned_binary {
                        format!("Binary::Literal(&{bytes:?})")
                    } else {
                        format!("{{ let bytes: &'static [u8] = &{bytes:?}; bytes }}")
                    }
                } else {
                    let codepoints = release
                        .bytes()
                        .map(|byte| integer(&format!("{byte}i64"), rep))
                        .collect::<Vec<_>>();
                    format!("List::from_array([{}])", codepoints.join(", "))
                }
            }
            SystemInfoItem::Schedulers | SystemInfoItem::SchedulersOnline => {
                let expression = if rep.actor_context {
                    let online = item == SystemInfoItem::SchedulersOnline;
                    format!("_actor.scheduler_count({online}) as i64")
                } else {
                    "1i64".to_owned()
                };
                integer(&expression, rep)
            }
            SystemInfoItem::OperatingSystem => r#"crate::ExnShared::new(
                if cfg!(windows) { ("win32", "nt") }
                else if cfg!(target_os = "macos") { ("unix", "darwin") }
                else { ("unix", std::env::consts::OS) }
            )"#
            .into(),
            SystemInfoItem::ProcessId(_) if ty.is_binary() => {
                "Binary::from_buffer(std::process::id().to_string().into_bytes())".into()
            }
            SystemInfoItem::ProcessId(_) => {
                let character = integer("i64::from(byte)", rep);
                format!(
                    "List::from_values(std::process::id().to_string().into_bytes().into_iter().map(|byte| {character}))"
                )
            }
        };
        rep.shapes.convert(&text, ty, result)
    };
    let Some(item) = &call.item else {
        let (field, ty) = call.values[0];
        return value(field, ty);
    };
    let option = rep.project_operand("_system_info_item", item.ty, Type::ATOM);
    let mut arms = String::new();
    for &(field, ty) in &call.values {
        write!(arms, "Some({:?}) => {}, ", field.key(), value(field, ty)).unwrap();
    }
    format!(
        "match {option} {{ {arms}
            Some(_) => return Err(RuntimeError::UnsupportedRuntimeInformation),
            None => return Err(RuntimeError::BifArgument(\"  * 1st argument: invalid system info item\\n\")),
        }}"
    )
}

fn integer(value: &str, rep: Representation<'_>) -> String {
    if rep.bigint {
        format!("Integer::Small({value})")
    } else {
        value.to_owned()
    }
}

pub(super) fn home_directory(
    query: HomeDirectory,
    found: Type,
    result: Type,
    rep: Representation<'_>,
) -> String {
    let (present, absent) = match query {
        HomeDirectory::Startup => {
            let point = integer("i64::from(point)", rep);
            let characters = format!("List::from_values(os_environment_characters(bytes).into_iter().map(|point| {point}))");
            (
                format!("crate::ExnShared::new((\"ok\", List::from_array([List::from_array([{characters}])])))"),
                rep.shapes.convert("\"error\"", Type::ATOM, result),
            )
        }
        HomeDirectory::Optional => (
            "Binary::Literal(bytes)".into(),
            rep.shapes.convert("\"nil\"", Type::ATOM, result),
        ),
        HomeDirectory::Required => (
            "Binary::Literal(bytes)".into(),
            r#"return Err(RuntimeError::Raised(b"could not find the user home, please set the HOME environment variable".to_vec()))"#.into(),
        ),
    };
    let present = rep.shapes.convert(&present, found, result);
    format!("match startup_home_directory() {{ Some(bytes) => {present}, None => {absent} }}")
}

pub(super) fn charlist_points(value: &str, ty: Type, rep: Representation<'_>) -> String {
    if let (Repr::Shape(id), Some(Shape::Union(members))) = rep.shapes.layout(ty) {
        let mut arms = String::new();
        for (index, &member) in members.iter().enumerate() {
            let points = charlist_points("_member", member, rep);
            write!(arms, "Shape{id}::V{index}(_member) => {points}, ").unwrap();
        }
        return format!("match {value} {{ {arms} }}");
    }
    if rep.shapes.is_empty_list(ty) {
        return "Vec::<Option<u32>>::new()".to_owned();
    }
    let point = if rep.bigint {
        "match point { Integer::Small(point) => u32::try_from(*point).ok(), _ => None }"
    } else {
        "u32::try_from(*point).ok()"
    };
    format!("{value}.iter().map(|point| {point}).collect::<Vec<_>>()")
}

pub(super) fn working_directory(
    call: &WorkingDirectory,
    result: Type,
    rep: Representation<'_>,
) -> String {
    let (path, undecodable) = if let Some(warning) = call.warning {
        let point = integer("i64::from(u32::from(character))", rep);
        let path = format!(
            "List::from_values(path.chars().map(|character| {point}).collect::<Vec<_>>().into_iter())"
        );
        let undecodable = rep.shapes.convert(
            r#"crate::ExnShared::new(("ok", crate::ExnShared::new(("error", "warning"))))"#,
            warning,
            result,
        );
        (path, undecodable)
    } else {
        let error = builtin_function_clause("IO.chardata_to_string/1");
        (
            "Binary::from_buffer(path.into_bytes())".into(),
            format!("return Err({error})"),
        )
    };
    let success = rep.shapes.convert(
        &format!("crate::ExnShared::new((\"ok\", {path}))"),
        call.ok,
        result,
    );
    let failure = rep.shapes.convert(
        r#"crate::ExnShared::new(("error", reason))"#,
        call.error,
        result,
    );
    format!(
        "match working_directory() {{ Ok(Some(path)) => {success}, Ok(None) => {undecodable}, Err(reason) => {failure} }}"
    )
}
