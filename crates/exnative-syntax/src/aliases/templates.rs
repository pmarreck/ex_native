//! Aliases in `~H`, `~L` and `~E` templates, resolved in the scope where the
//! sigil is written: the Elixir code of EEx tags (`<%= ... %>`, `<% ... %>`),
//! and in `~H` also of interpolations (`{...}`, in text and attribute values)
//! and the module of each component tag (`<Alias.function ...>`), which the
//! compiler traces at the tag's `<`. The template is masked down to its code,
//! kept at its own lines and columns with a `;` where each piece ends, parsed
//! with this parser, and walked; positions then move into the file through
//! the sigil's position and a heredoc's indentation, which, as when Elixir
//! parses each piece from its own position, applies on a piece's first line
//! and not on the lines it continues onto. A template whose code does not
//! parse is skipped.

use super::{Reference, Role, Scope, keyword, position, reference, walk};
use crate::parse::{Options, string_to_quoted};
use crate::term::{Integer, Term};

/// The sigils whose contents are EEx templates; `~H` is HEEx.
pub(super) const TEMPLATES: &[&str] = &["sigil_H", "sigil_L", "sigil_E"];

/// Reads the template of a `name` sigil with `meta` and `args`.
pub(super) fn template(
    name: &str,
    meta: &Term,
    args: &[Term],
    scope: &mut Scope,
    out: &mut Vec<Reference>,
) {
    let Some(Term::Tuple(parts)) = args.first() else {
        return;
    };
    let ([_, contents_meta, Term::List { items, .. }], Some((line, column))) =
        (parts.as_slice(), position(meta))
    else {
        return;
    };
    let [Term::Binary(bytes)] = items.as_slice() else {
        return;
    };
    let Ok(text) = std::str::from_utf8(bytes) else {
        return;
    };
    // A heredoc's contents start on the next line, after its indentation;
    // other contents right after `~H` and the delimiter.
    let place = match keyword(contents_meta, "indentation") {
        Some(Term::Integer(Integer::Small(indentation))) => Place {
            first_line: line + 1,
            first_offset: usize::try_from(*indentation).unwrap_or(0),
            offset: usize::try_from(*indentation).unwrap_or(0),
        },
        _ => Place {
            first_line: line,
            first_offset: column + 2,
            offset: 0,
        },
    };
    let masked = mask(text, name == "sigil_H");
    let options = Options {
        columns: true,
        token_metadata: false,
    };
    let Ok(tree) = string_to_quoted(&masked.code, "template", options) else {
        return;
    };
    let mut found = Vec::new();
    let mut scope = Scope {
        template: true,
        ..scope.clone()
    };
    let scope = &mut scope;
    for (tag_line, tag_column, segments) in &masked.components {
        let (line, column) = place.file(*tag_line, *tag_column, &[]);
        let meta = Term::keywords(vec![
            ("line", Term::int(line as i64)),
            ("column", Term::int(column as i64)),
        ]);
        let segments: Vec<Term> = segments.iter().map(|segment| Term::atom(segment)).collect();
        reference(
            &meta,
            &segments,
            Role::Call,
            Some((line, column)),
            scope,
            out,
        );
    }
    walk(&tree, &mut scope.clone(), &mut found);
    for mut found in found {
        (found.line, found.column) = place.file(found.line, found.column, &masked.continued);
        found.site = found
            .site
            .map(|(line, column)| place.file(line, column, &masked.continued));
        out.push(found);
    }
}

/// Where a template's contents sit in the file.
struct Place {
    first_line: usize,
    /// Columns to add on the first line, and on the others.
    first_offset: usize,
    offset: usize,
}

impl Place {
    /// The file position of `line` and `column` in the template, where
    /// `continued` holds the lines code continues onto from an earlier line,
    /// with its last column on each.
    fn file(&self, line: usize, column: usize, continued: &[(usize, usize)]) -> (usize, usize) {
        let continuation = continued
            .iter()
            .any(|&(continued, last)| continued == line && column <= last);
        let offset = if continuation {
            0
        } else if line == 1 {
            self.first_offset
        } else {
            self.offset
        };
        (self.first_line + line - 1, column + offset)
    }
}

struct Masked {
    /// The template with everything but its code turned to spaces.
    code: String,
    /// Component tags naming a module: position of `<`, the module segments.
    components: Vec<(usize, usize, Vec<String>)>,
    /// Lines a piece of code continues onto, with its last column on each.
    continued: Vec<(usize, usize)>,
}

/// Records the lines the code from `start` to `end`, whose first character
/// is at `line` and `column`, continues onto.
fn continuation(
    chars: &[char],
    (start, end): (usize, usize),
    (line, column): (usize, usize),
    continued: &mut Vec<(usize, usize)>,
) {
    let (mut at_line, mut at_column) = (line, column);
    for &c in &chars[start..end] {
        if c == '\n' {
            at_line += 1;
            at_column = 1;
            continue;
        }
        if at_line > line {
            match continued.last_mut() {
                Some((last_line, last)) if *last_line == at_line => *last = at_column,
                _ => continued.push((at_line, at_column)),
            }
        }
        at_column += 1;
    }
}

/// Masks `text` down to its code; `heex` also reads interpolations and tags.
fn mask(text: &str, heex: bool) -> Masked {
    let chars: Vec<char> = text.chars().collect();
    let mut code: Vec<char> = chars
        .iter()
        .map(|&c| if c == '\n' { '\n' } else { ' ' })
        .collect();
    let mut components = Vec::new();
    let mut continued = Vec::new();
    let (mut index, mut line, mut column) = (0, 1, 1);
    let mut in_tag = false;
    let mut raw = false;
    let at = |index: usize, text: &str| {
        text.chars()
            .enumerate()
            .all(|(offset, c)| chars.get(index + offset) == Some(&c))
    };
    // Advances over `count` characters, keeping the position.
    let step = |index: &mut usize, line: &mut usize, column: &mut usize, count: usize| {
        for _ in 0..count {
            if chars.get(*index) == Some(&'\n') {
                *line += 1;
                *column = 1;
            } else {
                *column += 1;
            }
            *index += 1;
        }
    };
    while index < chars.len() {
        if at(index, "<%#") || at(index, "<%%") {
            // An EEx comment, or `<%%` standing for a literal `<%`.
            let end = find(&chars, index, "%>").unwrap_or(chars.len());
            let skip = if at(index, "<%%") { 3 } else { end + 2 - index };
            let skip = skip.min(chars.len() - index);
            step(&mut index, &mut line, &mut column, skip);
            continue;
        }
        if at(index, "<%") {
            let mut start = index + 2;
            if matches!(chars.get(start), Some('=' | '/' | '|')) {
                start += 1;
            }
            let end = find(&chars, start, "%>").unwrap_or(chars.len());
            code[start..end].copy_from_slice(&chars[start..end]);
            let first = (line, column + start - index);
            continuation(&chars, (start, end), first, &mut continued);
            if end < chars.len() {
                code[end] = ';';
            }
            let skip = (end + 2).min(chars.len()) - index;
            step(&mut index, &mut line, &mut column, skip);
            continue;
        }
        if !heex {
            step(&mut index, &mut line, &mut column, 1);
            continue;
        }
        let c = chars[index];
        if raw {
            if at(index, "</script") || at(index, "</style") {
                raw = false;
            } else {
                step(&mut index, &mut line, &mut column, 1);
                continue;
            }
        }
        if c == '{' && !raw {
            let end = closing_brace(&chars, index);
            code[index + 1..end].copy_from_slice(&chars[index + 1..end]);
            continuation(&chars, (index + 1, end), (line, column + 1), &mut continued);
            if end < chars.len() {
                code[end] = ';';
            }
            let skip = (end + 1).min(chars.len()) - index;
            step(&mut index, &mut line, &mut column, skip);
            continue;
        }
        if in_tag {
            match c {
                '>' => in_tag = false,
                '"' | '\'' => {
                    let end = chars[index + 1..]
                        .iter()
                        .position(|&other| other == c)
                        .map_or(chars.len(), |offset| index + 1 + offset);
                    let skip = (end + 1).min(chars.len()) - index;
                    step(&mut index, &mut line, &mut column, skip);
                    continue;
                }
                _ => {}
            }
            step(&mut index, &mut line, &mut column, 1);
            continue;
        }
        if at(index, "<!--") {
            let end = find(&chars, index, "-->").map_or(chars.len(), |end| end + 3);
            let skip = end - index;
            step(&mut index, &mut line, &mut column, skip);
            continue;
        }
        if c == '<'
            && chars
                .get(index + 1)
                .is_some_and(|&next| next.is_alphabetic() || next == '.' || next == '/')
        {
            let name: String = chars[index + 1..]
                .iter()
                .take_while(|&&c| c.is_alphanumeric() || matches!(c, '_' | '.' | '!' | '?'))
                .collect();
            let segments: Vec<&str> = name.split('.').collect();
            // `<Alias.function ...>`: every segment but the function's.
            if name.starts_with(|c: char| c.is_ascii_uppercase()) && segments.len() > 1 {
                let module = segments[..segments.len() - 1]
                    .iter()
                    .map(|s| s.to_string())
                    .collect();
                components.push((line, column, module));
            }
            raw = name == "script" || name == "style";
            in_tag = true;
        }
        step(&mut index, &mut line, &mut column, 1);
    }
    Masked {
        code: code.into_iter().collect(),
        components,
        continued,
    }
}

/// The index of `needle` at or after `from`.
fn find(chars: &[char], from: usize, needle: &str) -> Option<usize> {
    let needle: Vec<char> = needle.chars().collect();
    (from..chars.len().saturating_sub(needle.len() - 1))
        .find(|&index| chars[index..].starts_with(&needle))
}

/// The index of the `}` closing the `{` at `open`, past nested braces and
/// strings (the end of the text when there is none).
fn closing_brace(chars: &[char], open: usize) -> usize {
    let (mut depth, mut index) = (0usize, open);
    while index < chars.len() {
        match chars[index] {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return index;
                }
            }
            '"' => {
                index += 1;
                while index < chars.len() && chars[index] != '"' {
                    index += if chars[index] == '\\' { 2 } else { 1 };
                }
            }
            _ => {}
        }
        index += 1;
    }
    chars.len()
}

#[cfg(test)]
mod tests {
    use super::mask;

    #[test]
    fn masks_a_template_to_its_code() {
        let text = "<Layouts.app flash={@flash}>\n  <%= if Enum.empty?(x) do %>a<% end %>\n";
        let masked = mask(text, true);
        // Code keeps its place; everything else is a space or a `;`.
        assert_eq!(masked.code.chars().count(), text.chars().count());
        for (kept, original) in masked.code.chars().zip(text.chars()) {
            assert!(kept == original || kept == ' ' || kept == ';');
        }
        let second = |text: &str| text.lines().nth(1).unwrap().find("Enum");
        assert_eq!(second(&masked.code), second(text));
        assert!(masked.code.contains("@flash;") && !masked.code.contains("Layouts"));
        assert!(crate::parse::string_to_quoted(&masked.code, "t", Default::default()).is_ok());
        assert_eq!(masked.components, vec![(1, 1, vec!["Layouts".to_owned()])]);
    }

    #[test]
    fn masks_nested_eex_blocks_to_code_that_parses() {
        // From Phoenix.Component's `inputs_for`.
        let text = "<%= for finner <- @forms do %>\n  <%= if !@skip_hidden do %>\n    <%= for {name, value_or_values} <- finner.hidden,\n            value <- List.wrap(value_or_values) do %>\n      <input type=\"hidden\" name={name} value={value} />\n    <% end %>\n  <% end %>\n  {render_slot(@inner_block, finner)}\n<% end %>\n";
        let masked = mask(text, true);
        let parsed = crate::parse::string_to_quoted(&masked.code, "t", Default::default());
        assert!(parsed.is_ok(), "{parsed:?} for\n{}", masked.code);
    }
}
