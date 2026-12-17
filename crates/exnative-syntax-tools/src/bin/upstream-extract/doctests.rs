//! Read literal documentation from Elixir source. Group consecutive
//! prompts as one test, preserving bindings across prompts in the group.
use super::{Result, Suite, Term, atom, block, call, field, parse, read, string};
use std::path::Path;

fn exception(expected: &str, input: &str) -> Result<String> {
    let Some((name, message)) = expected
        .strip_prefix("** (")
        .and_then(|s| s.split_once(") "))
    else {
        return Err(format!("malformed exception expectation {expected:?}"));
    };
    if !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '.') {
        return Err(format!("unsupported exception name {name:?}"));
    }
    let escaped = message
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace("#{", "\\#{")
        .replace('\n', "\\n");
    Ok(format!(
        "    assert_doctest_raise({name}, \"{escaped}\", fn ->\n{input}\n    end)\n"
    ))
}

fn example(lines: &[&str]) -> Result<String> {
    let padding = lines[0].len() - lines[0].trim_start().len();
    let margin = " ".repeat(padding);
    let mut body = String::new();
    let mut remaining = lines
        .iter()
        .map(|line| line.strip_prefix(&margin).unwrap_or(line))
        .peekable();
    while let Some(prompt) = remaining.next() {
        let Some(first) = prompt.strip_prefix("iex> ") else {
            return Err(format!("expected a prompt at {prompt:?}"));
        };
        let mut expr = first.to_owned();
        while let Some(continuation) = remaining.next_if(|line| line.starts_with("...>")) {
            expr.push('\n');
            expr.push_str(
                continuation[4..]
                    .strip_prefix(' ')
                    .unwrap_or(&continuation[4..]),
            );
        }
        let mut output = Vec::new();
        while let Some(line) = remaining.next_if(|line| !line.starts_with("iex> ")) {
            output.push(line);
        }
        let expected = output.join("\n");
        if expected.starts_with("** ") {
            body.push_str(&exception(&expected, &expr)?);
        } else if expected.is_empty() {
            let tree = parse(&expr, "doctest")?;
            if matches!(call(&tree), Some(("=", _, _))) {
                body.push_str(&format!("    assert({expr})\n"));
            } else {
                body.push_str(&format!("    ({expr})\n"));
            }
        } else {
            body.push_str(&format!("    assert(({expr}) === ({expected}))\n"));
        }
    }
    Ok(body)
}

fn examples(suite: &mut Suite, title: &str, doc: &str) -> Result<()> {
    let lines = doc.lines().collect::<Vec<_>>();
    for paragraph in lines.split(|s| s.trim().is_empty()) {
        let Some(start) = paragraph
            .iter()
            .position(|s| s.trim_start().starts_with("iex> "))
        else {
            continue;
        };
        let name = format!("{title} ({})", suite.docs.len() + 1);
        let body = example(&paragraph[start..]).map_err(|e| format!("{name}: {e}"))?;
        suite.docs.push(name.clone());
        if suite.cases.insert((None, name.clone()), body).is_some() {
            return Err(format!("duplicate example {name}"));
        }
    }
    Ok(())
}

pub(super) fn collect(suite: &mut Suite, root: &Path, file: &str) -> Result<()> {
    let path = root.join("../../lib").join(format!("{file}.ex"));
    let tree = parse(&read(&path)?, file)?;
    let Some(("defmodule", _, [name, opts])) = call(&tree) else {
        return Err(format!("expected one module for {file}"));
    };
    let Some(("__aliases__", _, [name])) = call(name) else {
        return Err("expected simple module name".into());
    };
    let module = atom(name).ok_or("expected module name")?;
    let mut pending = None;
    for form in block(field(opts, "do")?) {
        if let Some(("@", _, [attribute])) = call(form)
            && let Some((key, _, [value])) = call(attribute)
        {
            match (key, value) {
                ("moduledoc", Term::Binary(_)) => {
                    examples(suite, &format!("module {module}"), string(value)?)?
                }
                ("doc", Term::Binary(_)) => pending = Some(string(value)?),
                ("doc", Term::Atom(_)) => pending = None,
                _ => {}
            }
        }
        if let Some(("def" | "defmacro" | "defguard" | "defdelegate", _, [head, ..])) = call(form)
            && let Some(doc) = pending.take()
        {
            let head = match call(head) {
                Some(("when", _, [head, ..])) => head,
                _ => head,
            };
            let (function, arity) = if let Some((function, _, args)) = call(head) {
                (function, args.len())
            } else if let Term::Tuple(parts) = head
                && let [Term::Atom(name), _, context] = parts.as_slice()
                && atom(context) == Some("nil")
            {
                (name.as_str(), 0)
            } else {
                return Err(format!("unsupported documented definition in {module}"));
            };
            examples(suite, &format!("{module}.{function}/{arity}"), doc)?;
        }
    }
    if suite.docs.is_empty() {
        return Err(format!("no examples found for {file}"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserve_assignments_continuations_and_exception_messages() {
        let program = example(&[
            "    iex> x = 1",
            "    iex> x +",
            "    ...>   2",
            "    3",
            "    iex> fail()",
            "    ** (KeyError) missing:",
            "    ...",
        ])
        .unwrap();
        assert!(program.contains("assert(x = 1)"));
        assert!(program.contains("x +\n  2"));
        assert!(program.contains("=== (3)"));
        assert!(program.contains("\"missing:\\n...\""));
        parse(&program, "example").unwrap();
    }
}
