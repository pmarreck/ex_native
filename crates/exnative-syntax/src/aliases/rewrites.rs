//! The calls the compiler replaces with calls of another module at the same
//! site: Elixir's rewrites of Elixir calls into Erlang ones, read from
//! `elixir_rewrite.erl` as written, and the lowerings ExNative's own
//! frontend adds, which the caller names.

use std::collections::{HashMap, HashSet};

/// A rewrite: the Elixir module written, and the module, function and arity
/// of the call that replaces it.
pub type Rewrite = (String, String, String, usize);

#[derive(Debug, Default)]
pub struct Rewrites(HashSet<Rewrite>);

impl Rewrites {
    /// Reads the `ex_to_erl` direction of `elixir_rewrite.erl`: its
    /// `?inline(ExMod, ExFun, Arity, ErlMod, ErlFun)` entries, its
    /// `inner_inline(ex_to_erl, ExMod, ExFun, Arity) -> {ErlMod, ErlFun}`
    /// clauses, and its `?rewrite(ExMod, ExFun, ExArgs, ErlMod, ErlFun,
    /// ErlArgs)` entries, whose Erlang call takes as many arguments as
    /// ErlArgs lists. Module macros resolve through the file's `-define`s;
    /// one without a `-define` is an error.
    pub fn parse(source: &str) -> Result<Rewrites, String> {
        let mut defines = HashMap::new();
        for line in source.lines() {
            if let Some(body) = line.strip_prefix("-define(")
                && let Some((name, value)) =
                    body.strip_suffix(").").and_then(|b| b.split_once(", "))
            {
                defines.insert(format!("?{name}"), unquote(value));
            }
        }
        let module = |name: &str, line: &str| -> Result<String, String> {
            if name.starts_with('?') {
                defines
                    .get(name)
                    .cloned()
                    .ok_or_else(|| format!("no -define for {name}: {line}"))
            } else {
                Ok(unquote(name))
            }
        };
        let number = |text: &str, line: &str| -> Result<usize, String> {
            text.parse()
                .map_err(|_| format!("arity is not a number: {line}"))
        };
        let mut rewrites = HashSet::new();
        for line in source.lines() {
            if let Some(arguments) = line
                .strip_prefix("?inline(")
                .and_then(|r| r.strip_suffix(");"))
            {
                let parts = fields(arguments);
                let [ex, _, arity, erl, function] = &parts[..] else {
                    return Err(format!("unexpected ?inline entry: {line}"));
                };
                rewrites.insert((
                    module(ex, line)?,
                    module(erl, line)?,
                    unquote(function),
                    number(arity, line)?,
                ));
            } else if let Some(rest) = line.strip_prefix("inner_inline(ex_to_erl, ") {
                let Some((head, target)) = rest
                    .strip_suffix("};")
                    .and_then(|rest| rest.split_once(") -> {"))
                else {
                    return Err(format!("unexpected inner_inline clause: {line}"));
                };
                let (head, target) = (fields(head), fields(target));
                let ([ex, _, arity], [erl, function]) = (&head[..], &target[..]) else {
                    return Err(format!("unexpected inner_inline clause: {line}"));
                };
                rewrites.insert((
                    module(ex, line)?,
                    module(erl, line)?,
                    unquote(function),
                    number(arity, line)?,
                ));
            } else if let Some(arguments) = line
                .strip_prefix("?rewrite(")
                .and_then(|r| r.strip_suffix(");"))
            {
                let parts = fields(arguments);
                let [ex, _, _, erl, function, erl_arguments] = &parts[..] else {
                    return Err(format!("unexpected ?rewrite entry: {line}"));
                };
                let Some(list) = erl_arguments
                    .strip_prefix('[')
                    .and_then(|l| l.strip_suffix(']'))
                else {
                    return Err(format!("unexpected ?rewrite arguments: {line}"));
                };
                rewrites.insert((
                    module(ex, line)?,
                    module(erl, line)?,
                    unquote(function),
                    fields(list).len(),
                ));
            }
        }
        if rewrites.is_empty() {
            return Err("no rewrites".into());
        }
        Ok(Rewrites(rewrites))
    }

    /// Adds a rewrite of ExNative's own frontend.
    pub fn add(&mut self, rewrite: Rewrite) {
        self.0.insert(rewrite);
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The rewrite that replaced a call of `module` with this one, if any.
    pub fn find(&self, module: &str, erl: &str, function: &str, arity: usize) -> Option<&Rewrite> {
        self.0.get(&(
            module.to_owned(),
            erl.to_owned(),
            function.to_owned(),
            arity,
        ))
    }
}

/// The comma-separated fields of `text`, split outside brackets and quoted
/// atoms, trimmed; none for blank text.
fn fields(text: &str) -> Vec<String> {
    let (mut out, mut field, mut depth, mut quoted) = (Vec::new(), String::new(), 0usize, false);
    for c in text.chars() {
        match c {
            '\'' => quoted = !quoted,
            '[' | '{' | '(' if !quoted => depth += 1,
            ']' | '}' | ')' if !quoted => depth = depth.saturating_sub(1),
            ',' if !quoted && depth == 0 => {
                out.push(field.trim().to_owned());
                field.clear();
                continue;
            }
            _ => {}
        }
        field.push(c);
    }
    if !field.trim().is_empty() || !out.is_empty() {
        out.push(field.trim().to_owned());
    }
    out
}

fn unquote(atom: &str) -> String {
    atom.trim_matches('\'').to_owned()
}
