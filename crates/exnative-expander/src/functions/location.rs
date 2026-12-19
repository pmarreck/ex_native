//! The call site remains on the stored definition. Its arguments,
//! guards and body use the original line on each kept quoted node.
use super::{Term, get, list, meta};

pub(super) fn restore(term: &mut Term) {
    match term {
        Term::Tuple(items) => {
            if let [left, at, right] = items.as_mut_slice()
                && list(at).is_some()
            {
                if let Some(Term::Tuple(pair)) = get(at, "keep")
                    && let [Term::Binary(_), line @ Term::Integer(_)] = pair.as_slice()
                {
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
