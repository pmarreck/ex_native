use super::{Representation, Type, coerce, references};
use crate::analysis::FileInfoCall;

pub(super) fn outcome(call: &FileInfoCall, ty: Type, rep: Representation<'_>) -> String {
    let mode = references::variants(
        "_mode",
        call.operands[1].ty,
        "_member",
        rep.shapes,
        |value, ty| {
            if ty == Type::Atom {
                value.to_owned()
            } else {
                "\"\"".to_owned()
            }
        },
    );
    let posix = coerce(
        "Integer::Small(seconds)",
        Type::Integer,
        call.timestamp,
        rep.shapes,
    );
    let datetime = coerce(
        "crate::ExnShared::new((crate::ExnShared::new((Integer::Small(y), Integer::Small(m), Integer::Small(d))), crate::ExnShared::new((Integer::Small(h), Integer::Small(n), Integer::Small(s)))))",
        call.datetime,
        call.timestamp,
        rep.shapes,
    );
    let ok = coerce(
        r#"crate::ExnShared::new(("ok", crate::ExnShared::new((
            "file_info", Integer::normalize(IBig::from(info.size)), info.kind, info.access,
            atime, mtime, ctime, Integer::Small(i64::from(info.mode)),
            Integer::Small(i64::from(info.links)), Integer::Small(i64::from(info.major_device)),
            Integer::Small(i64::from(info.minor_device)), Integer::Small(i64::from(info.inode)),
            Integer::Small(i64::from(info.uid)), Integer::Small(i64::from(info.gid)),
        ))))"#,
        call.ok,
        ty,
        rep.shapes,
    );
    let error = coerce(
        r#"crate::ExnShared::new(("error", reason))"#,
        call.error,
        ty,
        rep.shapes,
    );
    format!(
        r#"match read_file_info(_path.as_bytes(), {mode}, _follow == "true") {{
            Ok((info, times)) => {{
                let [atime, mtime, ctime] = times.map(|time| match time {{
                    FileTimestamp::Posix(seconds) => {posix},
                    FileTimestamp::DateTime([y, m, d], [h, n, s]) => {datetime},
                }});
                {ok}
            }},
            Err(reason) => {error},
        }}"#
    )
}
