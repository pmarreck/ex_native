//! The call site remains on the stored definition. Its arguments,
//! guards and body use the original line on each kept quoted node.
use super::{Term, get, list, meta};

pub(super) fn restore(term: &mut Term) {
    match term {
        Term::Tuple(items) => {
            if let [left, at, right] = items.as_mut_slice()
                && list(at).is_some()
            {
                if let Some((_, line)) = kept(at) {
                    *at = meta::prepend(
                        &meta::delete(&meta::delete(at, "keep"), "line"),
                        "line",
                        line.clone(),
                    );
                }
                restore(left);
                restore(right);
            } else {
                items.iter_mut().for_each(restore);
            }
        }
        Term::List { items, tail } => {
            items.iter_mut().for_each(restore);
            if let Some(tail) = tail {
                restore(tail);
            }
        }
        _ => {}
    }
}

pub(super) fn kept(at: &Term) -> Option<(&Term, &Term)> {
    let keep @ Term::Tuple(pair) = get(at, "keep")? else {
        return None;
    };
    let [Term::Binary(file), line @ Term::Integer(_)] = pair.as_slice() else {
        return None;
    };
    std::str::from_utf8(file).ok()?;
    Some((keep, line))
}

/// Both @file and a kept quote can supply a {path, line} pair. The frame
/// names files under the compilation directory relative to it, while
/// __ENV__.file resolves against that directory.
pub(super) fn definition_file(
    value: Term,
    cwd: Option<&std::path::Path>,
    settings: Option<&crate::settings::Settings>,
) -> crate::Expanded<(Term, String)> {
    let (bytes, line) = match &value {
        Term::Binary(bytes) => (bytes, Term::int(0)),
        Term::Tuple(pair) => match pair.as_slice() {
            [Term::Binary(bytes), line @ Term::Integer(_)] => (bytes, line.clone()),
            _ => return crate::unsupported("invalid @file pair"),
        },
        _ => return crate::unsupported("invalid @file value"),
    };
    let Ok(path) = std::str::from_utf8(bytes) else {
        return crate::unsupported("non-UTF-8 @file path");
    };
    let project = || settings.and_then(|s| s.project_relative(path));
    let relative = cwd
        .and_then(|root| std::path::Path::new(path).strip_prefix(root).ok())
        .and_then(|p| p.to_str())
        .map(str::to_owned)
        .or_else(project)
        .unwrap_or_else(|| path.to_owned());
    Ok((
        Term::tuple(vec![Term::binary(&relative), line]),
        source_file(path, cwd),
    ))
}

fn source_file(file: &str, cwd: Option<&std::path::Path>) -> String {
    match cwd {
        Some(root) if std::path::Path::new(file).is_relative() => {
            root.join(file).to_string_lossy().into_owned()
        }
        _ => file.to_owned(),
    }
}

#[test]
fn only_file_line_pairs_are_kept() {
    use std::path::Path;
    assert!(kept(&Term::keywords(vec![("keep", Term::atom("invalid"))])).is_none());
    let root = Path::new("project");
    assert_eq!(
        source_file("provider.ex", Some(root)),
        root.join("provider.ex").to_string_lossy()
    );
}
