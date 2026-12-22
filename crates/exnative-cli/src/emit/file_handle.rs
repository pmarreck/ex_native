use super::{FunctionId, Mapping, Representation, Type, expression, integer_option};
use crate::analysis::{FileHandleCall, FileHandleOp, SeekOrigin};
use std::collections::BTreeMap;
use std::fmt::Write as _;

/// What a process gets that uses the raw file of another one.
pub(super) const NOT_OWNER: &str = r#"return Err(RuntimeError::ErlangAtom {
        reason: "not_on_controlling_process",
        function: &FunctionClauseInfo {
            module: "prim_file", name: "get_fd_data", arity: 1, formatted: "prim_file.get_fd_data/1",
        },
    })"#;

pub(super) fn emit<'a>(
    result_type: Type,
    call: &'a FileHandleCall,
    indices: &BTreeMap<&FunctionId, usize>,
    rust: &mut String,
    line: usize,
    mappings: &mut Vec<Mapping<'a>>,
    representation: Representation<'_>,
) {
    use FileHandleOp::*;
    rust.push_str("{ ");
    for (index, argument) in call.arguments.iter().enumerate() {
        write!(rust, "let _file_arg{index} = ").unwrap();
        expression(argument, indices, rust, line, mappings, representation);
        rust.push_str("; ");
    }
    let owner = if representation.actor_context {
        "_actor.pid()"
    } else {
        "()"
    };
    let not_owner = NOT_OWNER;
    let length = |arg| integer_option(arg, "usize", representation);
    let operation = match call.operation {
        Open => format!(
            "file_handle::RawFile::open(_file_arg0.as_bytes(), {:?}, None, false, {owner})",
            call.modes
        ),
        CookedDescriptor | BinaryDescriptor | ListDescriptor => {
            let options = representation.shapes.convert(
                "_file_arg1",
                call.arguments[1].ty,
                call.mode_list.expect("cooked descriptor option list"),
            );
            let read_ahead = integer_option("_file_arg2", "usize", representation);
            let cooked = call.operation == CookedDescriptor;
            format!(
                "({read_ahead}).ok_or(file_handle::Error::File(\"einval\")).and_then(|read_ahead| file_handle::RawFile::open(_file_arg0.as_bytes(), ({options}).iter().copied(), Some(read_ahead), {cooked}, {owner}))"
            )
        }
        Close => format!("_file_arg0.close(&{owner})"),
        Sync { data_only } => format!("_file_arg0.sync(&{owner}, {data_only})"),
        Read => format!(
            "({}).ok_or(file_handle::Error::File(\"badarg\")).and_then(|length| _file_arg0.read(&{owner}, length))",
            length("_file_arg1")
        ),
        ReadLine => format!("_file_arg0.read_line(&{owner})"),
        ReadUtf8 => format!(
            "({}).ok_or(file_handle::Error::File(\"badarg\")).and_then(|length| _file_arg0.read_utf8(&{owner}, length))",
            length("_file_arg1")
        ),
        Write => format!("_file_arg0.write(&{owner}, _file_arg1.as_bytes())"),
        CheckOwner => {
            write!(
                rust,
                "if _file_arg0.check_owner(&{owner}).is_ok() {{ \"ok\" }} else {{ {not_owner} }} }}"
            )
            .unwrap();
            return;
        }
        Pread => {
            let offset = integer_option("_file_arg1", "u64", representation);
            let length = length("_file_arg2");
            format!(
                "({offset}).zip({length}).ok_or(file_handle::Error::File(\"badarg\")).and_then(|(offset, length)| _file_arg0.pread(&{owner}, offset, length))"
            )
        }
        Position => {
            let origin = call.seek.as_ref().expect("file position has an origin");
            match origin {
                SeekOrigin::RuntimeAtom => {
                    format!("_file_arg0.position_from(&{owner}, _file_arg1, 0)")
                }
                SeekOrigin::RuntimeTuple => {
                    let offset = integer_option("_file_arg1.1", "i64", representation);
                    format!(
                        "({offset}).ok_or(file_handle::Error::File(\"badarg\")).and_then(|offset| _file_arg0.position_from(&{owner}, _file_arg1.0, offset))"
                    )
                }
                SeekOrigin::Start | SeekOrigin::Current | SeekOrigin::End => {
                    let (base, primitive) = match origin {
                        SeekOrigin::Start => ("Start", "u64"),
                        SeekOrigin::Current => ("Current", "i64"),
                        SeekOrigin::End => ("End", "i64"),
                        _ => unreachable!(),
                    };
                    let offset = if call.arguments.len() == 2 {
                        integer_option("_file_arg1", primitive, representation)
                    } else {
                        "Some(0)".into()
                    };
                    format!(
                        "({offset}).ok_or(file_handle::Error::File(\"einval\")).and_then(|offset| _file_arg0.position(&{owner}, std::io::SeekFrom::{base}(offset)))"
                    )
                }
            }
        }
    };
    let data = if call.binary {
        "Binary::from_buffer(_value)"
    } else if representation.bigint {
        "List::from_values(_value.into_iter().map(|byte| Integer::Small(i64::from(byte))))"
    } else {
        "List::from_values(_value.into_iter().map(i64::from))"
    };
    let success = match call.operation {
        Open | CookedDescriptor | BinaryDescriptor | ListDescriptor => {
            r#"ExnShared::new(("ok", _value))"#.into()
        }
        Close | Sync { .. } | Write => r#""ok""#.into(),
        Read | ReadLine | ReadUtf8 | Pread => format!(r#"ExnShared::new(("ok", {data}))"#),
        Position if representation.bigint => {
            r#"ExnShared::new(("ok", Integer::Small(i64::try_from(_value).map_err(|_| RuntimeError::SystemLimit)?)))"#.into()
        }
        Position => {
            r#"ExnShared::new(("ok", i64::try_from(_value).map_err(|_| RuntimeError::SystemLimit)?))"#.into()
        }
        CheckOwner => unreachable!("owner checking does not return a filesystem error"),
    };
    let success = representation
        .shapes
        .convert(&success, call.success, result_type);
    let error = representation.shapes.convert(
        r#"ExnShared::new(("error", reason))"#,
        call.error,
        result_type,
    );
    write!(rust, "match {operation} {{ ").unwrap();
    if matches!(call.operation, Read | ReadLine | ReadUtf8 | Pread) {
        let eof = representation
            .shapes
            .convert(r#""eof""#, Type::ATOM, result_type);
        write!(rust, "Ok(None) => {eof}, Ok(Some(_value)) => {success}, ").unwrap();
    } else {
        let retain = if representation.actor_context
            && matches!(
                call.operation,
                Open | CookedDescriptor | BinaryDescriptor | ListDescriptor
            ) {
            "_actor.retain_raw_file(&_value); "
        } else {
            ""
        };
        write!(rust, "Ok(_value) => {{ {retain}{success} }}, ").unwrap();
    }
    write!(
        rust, "Err(file_handle::Error::File(reason)) => {error}, Err(file_handle::Error::NotOwner) => {not_owner}, }} }}"
    ).unwrap();
}
