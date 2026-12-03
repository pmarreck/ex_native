use super::{Representation, Type, coerce, typed_operand};
use crate::analysis::{SystemInfoCall, SystemInfoItem};
use std::fmt::Write;

pub(super) fn information(call: &SystemInfoCall, result: Type, rep: Representation<'_>) -> String {
    let value = |item, ty| {
        let text = match item {
            SystemInfoItem::Endian => {
                r#"if cfg!(target_endian = "little") { "little" } else { "big" }"#.into()
            }
            SystemInfoItem::OtpRelease => {
                let release = env!("EXN_OTP_RELEASE");
                if ty == Type::Binary {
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
            SystemInfoItem::ProcessId(_) if ty == Type::Binary => {
                "Binary::from_buffer(std::process::id().to_string().into_bytes())".into()
            }
            SystemInfoItem::ProcessId(_) => {
                let character = integer("i64::from(byte)", rep);
                format!(
                    "List::from_values(std::process::id().to_string().into_bytes().into_iter().map(|byte| {character}))"
                )
            }
        };
        coerce(&text, ty, result, rep.shapes)
    };
    let Some(item) = &call.item else {
        let (field, ty) = call.values[0];
        return value(field, ty);
    };
    let option = typed_operand("_system_info_item", item.ty, Type::Atom, rep);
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
