//! source-map.json: for the generated lines that begin a function or an
//! expression of the program, the span of the source each came from. And
//! how a program names the frontend's own files, there and in its stack
//! frames.
use super::Mapping;
use crate::diagnostic::Span;
use serde::Serialize;
use std::borrow::Cow;
use std::path::Path;

/// A mapping as the file records it.
#[derive(Serialize)]
struct Record<'a> {
    generated_line: usize,
    node: &'a str,
    source: Cow<'a, Span>,
}

/// The file's contents, in which a span names its file as
/// `frontend_relative` does.
pub(super) fn contents(
    mappings: &[Mapping<'_>],
    frontend: Option<&str>,
) -> serde_json::Result<Vec<u8>> {
    let records: Vec<Record<'_>> = mappings
        .iter()
        .map(|mapping| {
            let source = match frontend_relative(&mapping.source.file, frontend) {
                Cow::Borrowed(_) => Cow::Borrowed(mapping.source),
                Cow::Owned(file) => Cow::Owned(Span {
                    file,
                    ..mapping.source.clone()
                }),
            };
            Record {
                generated_line: mapping.generated_line,
                node: mapping.node,
                source,
            }
        })
        .collect();
    serde_json::to_vec_pretty(&records)
}

/// A file of the frontend's own, such as ExNative's standard library, named
/// relative to the frontend (`frontend/stdlib/enum.ex`), as the program's
/// stack frames name it, so that a program neither records nor changes with
/// where the frontend is installed. Every other file keeps its path.
pub(super) fn frontend_relative<'a>(file: &'a str, frontend: Option<&str>) -> Cow<'a, str> {
    let relative = frontend
        .map(Path::new)
        .filter(|frontend| frontend.is_absolute())
        .and_then(|frontend| Path::new(file).strip_prefix(frontend).ok());
    let Some(relative) = relative else {
        return Cow::Borrowed(file);
    };
    let mut named = String::from("frontend");
    for component in relative.components() {
        named.push('/');
        named.push_str(&component.as_os_str().to_string_lossy());
    }
    Cow::Owned(named)
}

#[cfg(test)]
mod tests {
    use super::{Mapping, contents, frontend_relative};
    use crate::diagnostic::Span;

    #[test]
    fn the_source_map_renames_only_the_frontends_files() {
        let span = |file: &str| Span {
            file: file.into(),
            line: 3,
            column: 5,
            end_line: None,
            end_column: Some(9),
        };
        let (library, user) = (
            span("/opt/exn/frontend/stdlib/enum.ex"),
            span("/home/user/app.ex"),
        );
        let renamed = span("frontend/stdlib/enum.ex");
        let mapping = |generated_line, source| Mapping {
            generated_line,
            node: "node",
            source,
        };
        let written = contents(
            &[mapping(4, &library), mapping(7, &user)],
            Some("/opt/exn/frontend"),
        );
        let expected = serde_json::to_vec_pretty(&[mapping(4, &renamed), mapping(7, &user)]);
        assert_eq!(written.unwrap(), expected.unwrap());
    }

    #[test]
    fn names_the_frontends_files_relative_to_it() {
        let file = "/opt/exn/frontend-1/stdlib/erlang/timer.ex";
        assert_eq!(
            frontend_relative(file, Some("/opt/exn/frontend-1")),
            "frontend/stdlib/erlang/timer.ex"
        );
    }

    #[test]
    fn keeps_every_other_path() {
        for (file, frontend) in [
            ("/home/user/app/lib/app.ex", Some("/opt/exn/frontend")),
            (
                "/opt/exn/frontend2/stdlib/enum.ex",
                Some("/opt/exn/frontend"),
            ),
            ("/opt/exn/frontend/stdlib/enum.ex", None),
            ("lib/app.ex", Some("")),
            ("lib/app.ex", Some("lib")),
        ] {
            assert_eq!(frontend_relative(file, frontend), file);
        }
    }
}
