//! The call site remains on the stored definition. Its arguments,
//! guards and body use the original line on each kept quoted node.
use super::{Term, get, list, meta};

pub(super) fn restore(term: &mut Term) {
    match term {
        Term::Tuple(items) => {
            if let [left, at, right] = items.as_mut_slice()
                && list(at).is_some()
            {
                if let Some((_, _, line)) = kept(at) {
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

pub(super) fn kept(at: &Term) -> Option<(&Term, &str, &Term)> {
    let keep @ Term::Tuple(pair) = get(at, "keep")? else {
        return None;
    };
    let [Term::Binary(file), line @ Term::Integer(_)] = pair.as_slice() else {
        return None;
    };
    Some((keep, std::str::from_utf8(file).ok()?, line))
}

pub(super) fn source_file(file: &str, cwd: Option<&std::path::Path>) -> String {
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
