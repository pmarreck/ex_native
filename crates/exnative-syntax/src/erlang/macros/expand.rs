use super::{Definitions, Lines, Result, Token, name};

// Split only on the outer commas. In particular a clause body, a binary
// segment list and the arguments of an inner macro can all contain commas.
fn arguments<'a, 's>(tokens: &'s [Token<'a>]) -> Result<(Vec<&'s [Token<'a>]>, usize)> {
    let mut args = Vec::new();
    let mut stack = Vec::new();
    let mut start = 1;
    for (i, t) in tokens.iter().enumerate().skip(1) {
        match t.text {
            ")" | "," if stack.is_empty() => {
                if start < i {
                    args.push(&tokens[start..i]);
                } else if i != 1 || t.text != ")" {
                    return Err(t.error("missing macro argument"));
                }
                if t.text == ")" {
                    return Ok((args, i + 1));
                }
                start = i + 1;
            }
            "(" => stack.push(")"),
            "[" => stack.push("]"),
            "{" => stack.push("}"),
            "<<" => stack.push(">>"),
            "case" | "try" | "receive" | "if" | "begin" | "maybe" => stack.push("end"),
            "fun"
                if tokens.get(i + 1).is_some_and(|t| t.text == "(")
                    || tokens.get(i + 1).is_some_and(|t| t.variable())
                        && tokens.get(i + 2).is_some_and(|t| t.text == "(") =>
            {
                stack.push("end")
            }
            ")" | "]" | "}" | ">>" | "end" if stack.pop() != Some(t.text) => {
                return Err(t.error("mismatched macro argument delimiter"));
            }
            _ => (),
        }
    }
    Err(tokens[0].error("missing closing macro delimiter"))
}

fn charge(budget: &mut usize, amount: usize, at: Token<'_>) -> Result<()> {
    *budget = budget
        .checked_sub(amount)
        .ok_or_else(|| at.error("Erlang macro expansion exceeds token limit"))?;
    Ok(())
}

impl<'a> Definitions<'a> {
    pub(super) fn expand(
        &self,
        mut tokens: &[Token<'a>],
        lines: &'a Lines,
        budget: &mut usize,
        depth: usize,
        output: &mut Vec<Token<'a>>,
    ) -> Result<()> {
        while let Some((&at, rest)) = tokens.split_first() {
            tokens = rest;
            if at.text != "?" {
                output.push(at);
                continue;
            }
            if depth >= 64 {
                return Err(at.error("recursive or deeply nested Erlang macro"));
            }
            let Some((&id, rest)) = tokens.split_first() else {
                return Err(at.error("missing Erlang macro name"));
            };
            tokens = rest;
            let key = name(id)?;
            let builtin = match key {
                "MODULE" => self.module,
                "FILE" => Some(
                    self.file
                        .ok_or_else(|| at.error("Erlang FILE macro requires a source filename"))?,
                ),
                "FUNCTION_NAME" => Some("?FUNCTION_NAME"),
                "FUNCTION_ARITY" => Some("?FUNCTION_ARITY"),
                "OTP_RELEASE" => self.otp_release,
                "LINE" => lines.get(&at.line).map(String::as_str),
                _ => None,
            };
            if let Some(text) = builtin {
                output.push(at.substitute(text));
                continue;
            }
            let signatures = self
                .entries
                .get(key)
                .ok_or_else(|| at.error(format!("undefined Erlang macro {key}")))?;
            let mut args = Vec::new();
            let mut arity = None;
            // A plain replacement may itself be the name of a function.
            if tokens.first().is_some_and(|t| t.text == "(")
                && signatures.keys().any(Option::is_some)
            {
                let (actual, used) = arguments(tokens)?;
                tokens = &tokens[used..];
                arity = Some(actual.len());
                args = actual;
            }
            let definition = signatures
                .get(&arity)
                .ok_or_else(|| at.error(format!("wrong arity for Erlang macro {key}")))?;
            charge(budget, definition.body.len(), at)?;
            let mut replacement = Vec::with_capacity(definition.body.len());
            for &term in &definition.body {
                if let Some(&slot) = definition.parameters.get(term.text) {
                    // Substitute unexpanded tokens. An unused argument must
                    // not run a nested macro, and no parentheses are implied.
                    charge(budget, args[slot].len(), at)?;
                    replacement.extend_from_slice(args[slot]);
                } else {
                    replacement.push(at.substitute(term.text));
                }
            }
            self.expand(&replacement, lines, budget, depth + 1, output)?;
        }
        Ok(())
    }
}

// A question mark and an identifier never form one lexical token.
// Defer these two substitutions until ordinary macros in the head
// have expanded. A macro may supply several parameters or the name.
pub(super) fn resolve_caller(form: &mut [Token<'_>]) -> Result<()> {
    let caller = |t: &Token<'_>| matches!(t.text, "?FUNCTION_NAME" | "?FUNCTION_ARITY");
    let Some(&site) = form.iter().find(|t| caller(t)) else {
        return Ok(());
    };
    let [name, open, ..] = form else {
        return Err(site.error("missing enclosing Erlang function"));
    };
    if name.atom().is_none() || open.text != "(" {
        return Err(site.error("caller macro outside Erlang function"));
    }
    let name = name.text;
    let arity = arguments(&form[1..])?.0.len();
    // Substitution tokens borrow their text until parsing completes.
    // Share decimal spellings only for the finite range of valid arities.
    static ARITIES: [std::sync::OnceLock<String>; 256] =
        [const { std::sync::OnceLock::new() }; 256];
    let digits = ARITIES
        .get(arity)
        .ok_or_else(|| site.error("invalid function arity"))?
        .get_or_init(|| arity.to_string());
    for token in form {
        token.text = match token.text {
            "?FUNCTION_NAME" => name,
            "?FUNCTION_ARITY" => digits,
            _ => continue,
        };
    }
    Ok(())
}
