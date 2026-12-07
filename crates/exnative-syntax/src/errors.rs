//! Where a parse error points, for comparing ExNative's syntax errors with
//! pinned Elixir's: Elixir reports `{meta, message, token}`, its metadata
//! holding `line` and `column`; this parser's syntax errors end in
//! ` at LINE:COLUMN`.

use crate::term::{Integer, Term};

/// The line and column of an error `Code.string_to_quoted/2` returned, from
/// the `line` and `column` of its metadata. `None` for another shape.
pub fn elixir_position(reason: &Term) -> Option<(usize, usize)> {
    let Term::Tuple(parts) = reason else {
        return None;
    };
    let [Term::List { items, tail: None }, _, _] = parts.as_slice() else {
        return None;
    };
    let field = |name: &str| {
        items.iter().find_map(|item| match item {
            Term::Tuple(pair) if pair.len() == 2 && pair[0] == Term::atom(name) => match &pair[1] {
                Term::Integer(Integer::Small(value)) => usize::try_from(*value).ok(),
                _ => None,
            },
            _ => None,
        })
    };
    Some((field("line")?, field("column")?))
}

/// The line and column a syntax error of this parser names: the
/// `LINE:COLUMN` after its last ` at `. `None` when it names none.
pub fn our_position(message: &str) -> Option<(usize, usize)> {
    let (_, place) = message.rsplit_once(" at ")?;
    let (line, column) = place.split_once(':')?;
    Some((line.parse().ok()?, column.parse().ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reason(meta: Vec<(&str, Term)>) -> Term {
        Term::tuple(vec![
            Term::keywords(meta),
            Term::binary("syntax error before: "),
            Term::binary("'}'"),
        ])
    }

    #[test]
    fn reads_the_line_and_column_of_elixirs_metadata() {
        let error = reason(vec![("line", Term::int(1)), ("column", Term::int(6))]);
        assert_eq!(elixir_position(&error), Some((1, 6)));
        // Delimiter errors carry more metadata around the position.
        let error = reason(vec![
            ("opening_delimiter", Term::atom("\"")),
            ("line", Term::int(2)),
            ("column", Term::int(1)),
            ("end_line", Term::int(3)),
        ]);
        assert_eq!(elixir_position(&error), Some((2, 1)));
        assert_eq!(elixir_position(&reason(vec![("line", Term::int(1))])), None);
        assert_eq!(elixir_position(&Term::atom("error")), None);
    }

    #[test]
    fn reads_the_position_a_syntax_error_names() {
        assert_eq!(our_position("a second `;` at 3:14"), Some((3, 14)));
        assert_eq!(
            our_position("`%[` or `%(` at the start at 1:2"),
            Some((1, 2))
        );
        assert_eq!(our_position("no position"), None);
        assert_eq!(our_position("at 1:x"), None);
    }
}
