use super::{FunctionId, Mapping, Representation, Shape, Type, TypedExpr};
use super::{expression, file_handle, inet, integer_option, references};
use crate::analysis::{SendFileCall, SendFileSource};
use std::collections::BTreeMap;
use std::fmt::Write as _;

pub(super) fn emit<'a>(
    expression_type: Type,
    call: &'a SendFileCall,
    indices: &BTreeMap<&FunctionId, usize>,
    rust: &mut String,
    line: usize,
    mappings: &mut Vec<Mapping<'a>>,
    representation: Representation<'_>,
) {
    rust.push_str("{ ");
    for (index, argument) in call.args.iter().enumerate() {
        write!(rust, "let _send_arg{index} = ").unwrap();
        expression(argument, indices, rust, line, mappings, representation);
        rust.push_str("; ");
    }
    let shapes = representation.shapes;
    let result = match call.source {
        SendFileSource::Path => {
            let part = "Some(tcp_runtime::FilePart::ALL)";
            let sent = send(&call.args[1], part, representation);
            format!(
                "match tcp_runtime::open_file(_send_arg0.as_bytes()) {{ \
                 Ok(_file) => {sent}, Err(_error) => Err(_error) }}"
            )
        }
        SendFileSource::Handle => {
            let offset = integer_option("_send_arg2", "i64", representation);
            let length = integer_option("_send_arg3", "i64", representation);
            let part = format!("tcp_runtime::FilePart::new({offset}, {length})");
            let sent = send(&call.args[1], &part, representation);
            let file = references::variants(
                "&_send_arg0",
                call.args[0].ty,
                "_handle",
                shapes,
                |handle, ty| match shapes.get(ty) {
                    Some(Shape::RawFile { .. }) => format!(
                        "match ({handle}).duplicate(&_actor.pid()) {{ \
                         Ok(_file) => Ok(_file), \
                         Err(file_handle::Error::File(_error)) => Err(_error), \
                         Err(file_handle::Error::NotOwner) => {} }}",
                        file_handle::NOT_OWNER
                    ),
                    _ => "Err(\"badarg\")".into(),
                },
            );
            format!("match {file} {{ Ok(_file) => {sent}, Err(_error) => Err(_error) }}")
        }
    };
    let count = inet::integer("_sent", representation);
    let success = shapes.convert(
        &format!("ExnShared::new((\"ok\", {count}))"),
        call.success,
        expression_type,
    );
    let error = shapes.convert(
        "ExnShared::new((\"error\", _error))",
        call.error,
        expression_type,
    );
    write!(
        rust,
        "let _result: Result<u64, &'static str> = {result}; \
         match _result {{ Ok(_sent) => {{ \
         let _sent = i64::try_from(_sent).map_err(|_| RuntimeError::SystemLimit)?; {success} }}, \
         Err(_error) => {error} }} }}"
    )
    .unwrap();
}

/// The result of sending a part of a file that is open. OTP looks at the owner of
/// the socket, then at the numbers, and then at the socket itself.
fn send(socket: &TypedExpr, part: &str, representation: Representation<'_>) -> String {
    let shapes = representation.shapes;
    references::variants("&_send_arg1", socket.ty, "_socket", shapes, |socket, ty| {
        // The sockets of both families share one Rust type.
        let (owner, send) = match shapes.get(shapes.alternatives(&ty)[0]) {
            Some(Shape::TcpSocket) => (
                "check_tcp_owner",
                format!(
                    "({socket}).send_file(&_file, _part).await.map_err(tcp_runtime::TcpError::atom)"
                ),
            ),
            // The driver of these has no such request.
            _ => ("check_udp_owner", "Err(\"exbadport\")".into()),
        };
        format!(
            "match _actor.{owner}({socket}).map(|()| {part}) {{ \
             Err(_error) => Err(_error), Ok(None) => Err(\"einval\"), Ok(Some(_part)) => {send} }}"
        )
    })
}

// WASI has neither sockets nor this way to read a file.
#[cfg(all(test, any(unix, windows)))]
mod tests {
    use crate::test_support::sandbox;
    use std::io::{self, Read, Seek, SeekFrom, Write};

    // Programs for Linux let the system move a file, so the networking fixture
    // does not reach the copy that others make.
    include!("../runtime/file_part.rs");

    /// Takes no more than so many bytes at once.
    struct Narrow(usize, Vec<u8>);

    impl Write for Narrow {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            let count = bytes.len().min(self.0);
            self.1.extend(&bytes[..count]);
            Ok(count)
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn copies_a_part_and_leaves_the_position() {
        let contents: Vec<u8> = (0..200_000_u32)
            .map(|number| number as u8 ^ (number >> 8) as u8)
            .collect();
        let directory = sandbox();
        let path = directory.path().join("file");
        std::fs::write(&path, &contents).unwrap();
        let mut file = File::open(&path).unwrap();
        file.seek(SeekFrom::Start(3)).unwrap();
        for (offset, length, width) in [
            (0, usize::MAX, usize::MAX),
            (0, 200_000, 1_000),
            (70_001, 100_000, 7_777),
            (199_999, 5, 1),
            (0, 0, 10),
        ] {
            let mut output = Narrow(width, Vec::new());
            loop {
                let sent = output.1.len();
                match copy_part(&mut output, &file, (offset + sent) as u64, length - sent).unwrap()
                {
                    0 => break,
                    count => assert_eq!(output.1.len(), sent + count),
                }
            }
            let end = contents.len().min(offset.saturating_add(length));
            assert!(
                output.1 == contents[offset..end],
                "{offset} {length} {width}"
            );
        }
        assert_eq!(copy_part(&mut Vec::new(), &file, 200_000, 1).unwrap(), 0);
        assert_eq!(copy_part(&mut Vec::new(), &file, 900_000, 1).unwrap(), 0);
        let mut next = [0];
        file.read_exact(&mut next).unwrap();
        assert_eq!(next[0], contents[3]);
    }

    #[test]
    fn reports_a_file_that_is_not_open_for_reading() {
        let directory = sandbox();
        let file = File::create(directory.path().join("file")).unwrap();
        assert!(copy_part(&mut Vec::new(), &file, 0, 1).is_err());
    }
}
