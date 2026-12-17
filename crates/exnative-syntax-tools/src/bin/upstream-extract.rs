//! Assemble native fixtures directly from the pinned upstream source.
//! Read declarations, tests and their locations from the Rust parser. Copy
//! source spans verbatim so escapes, heredocs and operator precedence survive.
//! The independent build never executes the reference extractor or ExUnit.
use exnative_syntax::parse::{Options, string_to_quoted};
use exnative_syntax::term::{Integer, Term};
#[path = "upstream-extract/doctests.rs"]
mod doctests;
use std::{collections::BTreeMap, env, fs, path::Path};

type Result<T> = std::result::Result<T, String>;

fn parse(text: &str, file: &str) -> Result<Term> {
    string_to_quoted(
        text,
        file,
        Options {
            columns: true,
            token_metadata: true,
        },
    )
    .map_err(|err| format!("{file}: {err:?}"))
}

fn list(t: &Term) -> Result<&[Term]> {
    match t {
        Term::List { items, tail: None } => Ok(items),
        _ => Err("expected a proper list".into()),
    }
}

fn atom(t: &Term) -> Option<&str> {
    if let Term::Atom(name) = t {
        Some(name)
    } else {
        None
    }
}

fn string(t: &Term) -> Result<&str> {
    let Term::Binary(bytes) = t else {
        return Err("expected a string literal".into());
    };
    std::str::from_utf8(bytes).map_err(|e| e.to_string())
}

fn call(t: &Term) -> Option<(&str, &Term, &[Term])> {
    let Term::Tuple(parts) = t else { return None };
    let [name, meta, args] = parts.as_slice() else {
        return None;
    };
    Some((atom(name)?, meta, list(args).ok()?))
}

fn field<'a>(t: &'a Term, key: &str) -> Result<&'a Term> {
    for item in list(t)? {
        if let Term::Tuple(pair) = item
            && let [k, value] = pair.as_slice()
            && atom(k) == Some(key)
        {
            return Ok(value);
        }
    }
    Err(format!("missing {key}"))
}

fn block(t: &Term) -> &[Term] {
    match call(t) {
        Some(("__block__", _, forms)) => forms,
        _ => std::slice::from_ref(t),
    }
}

fn line(meta: &Term) -> Result<usize> {
    let Term::Integer(Integer::Small(n)) = field(meta, "line")? else {
        return Err("invalid line number".into());
    };
    usize::try_from(*n)
        .ok()
        .filter(|n| *n > 0)
        .ok_or_else(|| "line outside input".into())
}

fn slice(lines: &[&str], first: usize, after: usize) -> Result<String> {
    lines
        .get(first - 1..after - 1)
        .map(|s| s.concat())
        .ok_or_else(|| "invalid source range".into())
}

#[derive(Default)]
struct Suite {
    helpers: String,
    docs: Vec<String>,
    cases: BTreeMap<(Option<String>, String), String>,
    order: Vec<String>,
}

impl Suite {
    fn collect(
        &mut self,
        file: &str,
        forms: &[Term],
        lines: &[&str],
        group: Option<&str>,
    ) -> Result<()> {
        for form in forms {
            match call(form) {
                Some(("describe", _, [Term::Binary(name), body])) if group.is_none() => {
                    let name = std::str::from_utf8(name).map_err(|e| e.to_string())?;
                    self.collect(file, block(field(body, "do")?), lines, Some(name))?;
                }
                Some(("test", meta, [name, body])) if field(body, "do").is_ok() => {
                    let name = string(name)?.to_owned();
                    // KernelTest qualifies test names with their describe group.
                    // Other suites select grouped tests by the explicit pair.
                    let (group, name) = match (file, group) {
                        ("kernel", Some(prefix)) => (None, format!("{prefix} {name}")),
                        _ => (group, name),
                    };
                    let first = line(field(meta, "do")?)? + 1;
                    let last = line(field(meta, "end")?)?;
                    let code = slice(lines, first, last)?;
                    if code.trim().is_empty()
                        || self
                            .cases
                            .insert((group.map(str::to_owned), name.clone()), code)
                            .is_some()
                    {
                        return Err(format!("empty or duplicate test {name}"));
                    }
                    if group.is_none() {
                        self.order.push(name);
                    }
                }
                Some((kind @ ("import" | "require" | "def" | "defp"), meta, args))
                    if group.is_none() =>
                {
                    // Match the reference selection. KernelTest also defines helpers
                    // for unrelated tests that compile files and run external commands.
                    if file == "kernel"
                        && !(kind == "def"
                            && matches!(args.first().and_then(call), Some(("id", _, _))))
                    {
                        continue;
                    }
                    if kind == "import" && file == "kernel/comprehension" {
                        continue;
                    }
                    let start = line(meta)?;
                    let last = if let Ok(end) = field(meta, "end") {
                        line(end)?
                    } else if let Ok(end) = field(meta, "end_of_expression") {
                        line(end)?
                    } else {
                        start
                    };
                    self.helpers.push_str(&slice(lines, start, last + 1)?);
                    self.helpers.push('\n');
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn render(&self, module: &str, selection: &Term, support: &str) -> Result<String> {
        let mut selected = Vec::new();
        if atom(selection) == Some("all") {
            selected.extend(self.order.iter().map(|n| (None, n.clone())));
        } else {
            for key in list(selection)? {
                if atom(key) == Some("doctests") {
                    if self.docs.is_empty() {
                        return Err("missing doctests".into());
                    }
                    selected.extend(self.docs.iter().map(|name| (None, name.clone())));
                    continue;
                }
                if let Term::Tuple(pair) = key
                    && let [Term::Atom(suite), name] = pair.as_slice()
                {
                    selected.push((Some(suite.clone()), string(name)?.to_owned()));
                    continue;
                }
                selected.push(match call(key) {
                    Some(("{}", _, [tag, group, name])) if atom(tag) == Some("describe") => {
                        (Some(string(group)?.to_owned()), string(name)?.to_owned())
                    }
                    _ => (None, string(key)?.to_owned()),
                });
            }
        }
        if selected.is_empty() {
            return Err("empty selection".into());
        }
        let mut program = format!(
            "{support}\ndefmodule {module} do\n  import NativeUpstreamAssertions\n{}",
            self.helpers
        );
        let mut main = String::new();
        for (i, key) in selected.iter().enumerate() {
            let body = self
                .cases
                .get(key)
                .ok_or_else(|| format!("missing test {key:?}"))?;
            let label = match key {
                (_, name) if module == "NativeUpstreamInspect" => name.clone(),
                (Some(group), name) => format!("{group} {name}"),
                (None, name) => name.clone(),
            };
            let bytes = label
                .bytes()
                .map(|b| b.to_string())
                .collect::<Vec<_>>()
                .join(",");
            program.push_str(&format!("  defp upstream_case_{i}() do\n{body}\n  end\n"));
            main.push_str(&format!(
                "    IO.puts(<<{bytes}>>)\n    upstream_case_{i}()\n"
            ));
        }
        program.push_str(&format!("  def main do\n{main}  end\nend\n"));
        Ok(program)
    }
}

// Several Inspect modules use identical case names. A name by itself
// selects its first declaration. A qualified name selects just that module.
fn inspection(forms: &[Term], lines: &[&str]) -> Result<(Suite, String)> {
    let mut suite = Suite::default();
    let mut records = Vec::new();
    for form in forms {
        let Some(("defmodule", _, [alias, body])) = call(form) else {
            continue;
        };
        let Some(("__aliases__", _, [namespace, name])) = call(alias) else {
            continue;
        };
        if atom(namespace) != Some("Inspect") {
            continue;
        }
        let name = atom(name).ok_or("invalid suite")?;
        if !matches!(
            name,
            "AtomTest"
                | "NumberTest"
                | "BitStringTest"
                | "TupleTest"
                | "ListTest"
                | "MapTest"
                | "OthersTest"
        ) {
            continue;
        }
        let members = block(field(body, "do")?);
        let mut module = Suite::default();
        module.collect("inspect", members, lines, None)?;
        suite.helpers.push_str(&module.helpers);
        for ((group, label), code) in module.cases {
            if group.is_some() {
                continue;
            }
            suite
                .cases
                .entry((None, label.clone()))
                .or_insert_with(|| code.clone());
            suite.cases.insert((Some(name.to_owned()), label), code);
        }
        if name == "MapTest" {
            for member in members {
                if let Some(("defmodule", meta, [record, _])) = call(member)
                    && let Some(("__aliases__", _, [part])) = call(record)
                    && atom(part) == Some("Public")
                {
                    let body = slice(
                        lines,
                        line(field(meta, "do")?)? + 1,
                        line(field(meta, "end")?)?,
                    )?;
                    records.push(format!("defmodule Inspect.MapTest.Public do\n{body}end\n"));
                }
            }
        }
    }
    let [record] = records.as_slice() else {
        return Err("expected one public Inspect struct".into());
    };
    suite
        .helpers
        .insert_str(0, "  alias Inspect.MapTest.Public\n");
    Ok((suite, record.clone()))
}

fn map_support(suite: &mut Suite, forms: &[Term], lines: &[&str]) -> Result<String> {
    let mut record = None;
    let mut sample = None;
    for form in forms {
        if let Some(("defmodule", meta, [module, _])) = call(form)
            && let Some(("__aliases__", _, [alias])) = call(module)
            && atom(alias) == Some("ExternalUser")
        {
            record = Some(slice(
                lines,
                line(field(meta, "do")?)? + 1,
                line(field(meta, "end")?)?,
            )?);
        }
        if let Some(("@", meta, [attribute])) = call(form)
            && let Some(("sample", _, [_])) = call(attribute)
        {
            let start = line(meta)?;
            sample = Some(slice(lines, start, start + 1)?);
        }
    }
    suite.helpers.insert_str(
        0,
        &format!(
            "  alias MapTest.ExternalUser\n{}\n",
            sample.ok_or("missing sample attribute")?
        ),
    );
    Ok(format!(
        "defmodule MapTest.ExternalUser do\n{}end\n",
        record.ok_or("missing map test struct")?
    ))
}

fn read(path: &Path) -> Result<String> {
    fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))
}

fn run() -> Result<()> {
    let args = env::args().skip(1).collect::<Vec<_>>();
    let [root, tools, out, files @ ..] = args.as_slice() else {
        return Err("expected source, tools, output and suites".into());
    };
    let support = read(&Path::new(tools).join("assertions.ex"))?;
    let selection = parse(
        &read(&Path::new(tools).join("selection.exs"))?,
        "selection.exs",
    )?;
    fs::create_dir_all(out).map_err(|e| e.to_string())?;
    for file in files {
        let mut entries = list(&selection)?.iter().filter_map(|item| {
            let ("{}", _, [key, module, cases]) = call(item)? else {
                return None;
            };
            (string(key).ok()? == file).then_some((module, cases))
        });
        let Some((module, cases)) = entries.next() else {
            return Err(format!("unknown suite {file}"));
        };
        if entries.next().is_some() {
            return Err(format!("duplicate suite {file}"));
        }
        let Some(("__aliases__", _, [module])) = call(module) else {
            return Err("expected a module".into());
        };
        let source = read(&Path::new(root).join(format!("{file}_test.exs")))?;
        let tree = parse(&source, file)?;
        let lines = source.split_inclusive('\n').collect::<Vec<_>>();
        let (tests, extra) = if file == "inspect" {
            inspection(block(&tree), &lines)?
        } else {
            let [_, suite] = block(&tree) else {
                return Err(format!("expected a single suite in {file}"));
            };
            let Some(("defmodule", _, [_, body])) = call(suite) else {
                return Err(format!("missing suite in {file}"));
            };
            let mut tests = Suite::default();
            tests
                .collect(file, block(field(body, "do")?), &lines, None)
                .map_err(|e| format!("{file}: {e}"))?;
            if matches!(file.as_str(), "integer" | "map" | "keyword") {
                doctests::collect(&mut tests, Path::new(root), file)?;
            }
            let support = if file == "map" {
                map_support(&mut tests, block(field(body, "do")?), &lines)?
            } else {
                String::new()
            };
            (tests, support)
        };
        let program = tests.render(atom(module).ok_or("invalid module")?, cases, &support)?;
        let header = source.split_once("\n\n").ok_or("missing notice")?.0;
        let program = format!("{header}\n\n{extra}{program}");
        parse(&program, file)?;
        let stem = file.rsplit('/').next().ok_or("invalid file")?;
        fs::write(Path::new(out).join(format!("{stem}.ex")), program).map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn main() -> Result<()> {
    run()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read_tests(source: &str, file: &str) -> Result<Suite> {
        let mut tests = Suite::default();
        tests.collect(
            file,
            block(&parse(source, file)?),
            &source.split_inclusive('\n').collect::<Vec<_>>(),
            None,
        )?;
        Ok(tests)
    }

    #[test]
    fn kernel_includes_only_the_selected_helpers() {
        let source = "def id(a), do: a\ndef id(a, b), do: {a, b}\ndefp unused(x), do: x\n";
        let helpers = read_tests(source, "kernel").unwrap().helpers;
        assert_eq!(helpers.matches("def id(").count(), 2);
        assert!(!helpers.contains("unused"));
    }

    #[test]
    fn preserve_group_identity_and_emit_only_selected_source() {
        let input = r#"test "same" do
  :ignored
end
describe "group" do
  test "same" do
    assert ~S(\t) == "\\t"
  end
end
"#;
        let cases = parse(r#"[{:describe, "group", "same"}]"#, "selection").unwrap();
        let ordinary = read_tests(input, "string")
            .unwrap()
            .render("Example", &cases, "")
            .unwrap();
        let flattened = parse(r#"["group same"]"#, "selection").unwrap();
        let kernel = read_tests(input, "kernel")
            .unwrap()
            .render("Example", &flattened, "")
            .unwrap();
        assert_eq!(ordinary, kernel);
        assert!(ordinary.contains(r#"assert ~S(\t) == "\\t""#));
        assert!(!ordinary.contains(":ignored"));
        assert!(
            read_tests(input, "string")
                .unwrap()
                .render("Example", &flattened, "")
                .is_err()
        );
        assert!(read_tests(&input.repeat(2), "string").is_err());
    }
}
