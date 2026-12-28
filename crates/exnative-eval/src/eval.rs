//! Expressions: what each form of expanded code computes.

mod builtins;
mod structs;
mod tail;
pub use builtins::join_under;
pub(crate) use tail::Step;

use std::rc::Rc;

use exnative_syntax::term::Term;

use crate::ast::{arrow, atom, head, keyword, list, triple, version};
use crate::program::Program;
use crate::value::{Bindings, Fun, Value, cons, get, put};
use crate::{Evaluated, Stop, error, error_with, unsupported};
use crate::{erlang, kernel, keyword, quote};

/// The special forms the evaluator does not run yet.
const NOT_YET: &[&str] = &[
    "receive",
    "quote",
    "unquote",
    "unquote_splicing",
    "__CALLER__",
    "__ENV__",
    "__STACKTRACE__",
    "^",
    "->",
    "when",
    "::",
];

/// The code of one function call running: the module whose code it is,
/// and the variables bound so far.
pub(crate) struct Frame<'p> {
    pub(crate) program: &'p Program,
    pub(crate) module: String,
    pub(crate) bindings: Bindings,
}

impl<'p> Frame<'p> {
    pub(crate) fn new(program: &'p Program, module: &str, bindings: Bindings) -> Self {
        Frame {
            program,
            module: module.to_owned(),
            bindings,
        }
    }

    pub(crate) fn expr(&mut self, term: &Term) -> Evaluated<Value> {
        match term {
            Term::List { items, tail } => self.list(items, tail.as_deref()),
            Term::Tuple(items) if items.len() == 2 => Ok(Value::tuple(vec![
                self.expr(&items[0])?,
                self.expr(&items[1])?,
            ])),
            Term::Tuple(_) => self.form(term),
            _ => literal(term),
        }
    }

    fn all(&mut self, terms: &[Term]) -> Evaluated<Vec<Value>> {
        terms.iter().map(|term| self.expr(term)).collect()
    }

    /// A list, its last item `head | tail` for one that does not end in
    /// `[]`.
    fn list(&mut self, items: &[Term], tail: Option<&Term>) -> Evaluated<Value> {
        let (heads, rest) = match (items.split_last(), tail) {
            (_, Some(tail)) => (items, Some(tail)),
            (Some((last, before)), None) => match triple(last) {
                Some((name, _, args)) if atom(name) == Some("|") => match list(args) {
                    Some([left, right]) => {
                        let mut heads = self.all(before)?;
                        heads.push(self.expr(left)?);
                        let tail = self.expr(right)?;
                        return Ok(cons(heads, tail));
                    }
                    _ => return unsupported("a | of other than two operands"),
                },
                _ => (items, None),
            },
            (None, None) => (items, None),
        };
        let heads = self.all(heads)?;
        match rest {
            Some(tail) => {
                let tail = self.expr(tail)?;
                Ok(cons(heads, tail))
            }
            None => Ok(Value::list(heads)),
        }
    }

    fn form(&mut self, term: &Term) -> Evaluated<Value> {
        let Some((head, meta, args)) = triple(term) else {
            return literal(term);
        };
        if let Term::Atom(name) = head {
            let Some(args) = list(args) else {
                return self.variable(name, meta);
            };
            return match (name.as_str(), args) {
                ("__block__", forms) => {
                    let mut last = Value::nil();
                    for form in forms {
                        last = self.expr(form)?;
                    }
                    Ok(last)
                }
                ("=", [pattern, right]) => {
                    let value = self.expr(right)?;
                    if self.match_pattern(pattern, &value)? {
                        Ok(value)
                    } else {
                        error_with("badmatch", value)
                    }
                }
                ("{}", items) => Ok(Value::tuple(self.all(items)?)),
                ("%{}", pairs) => self.map(pairs),
                ("%", [Term::Atom(module), map]) => {
                    let Some((kind, _, args)) = triple(map) else {
                        return unsupported("a struct without a map");
                    };
                    let Some(pairs) = list(args).filter(|_| atom(kind) == Some("%{}")) else {
                        return unsupported("a struct without fields");
                    };
                    // Expansion fills the defaults. An update has ordinary
                    // map semantics and preserves the receiver's tag.
                    if let [pair] = pairs
                        && let Some((op, _, _)) = triple(pair)
                        && atom(op) == Some("|")
                    {
                        return self.map(pairs);
                    }
                    let mut entries = self.pairs(pairs)?;
                    entries.push((Value::atom("__struct__"), Value::atom(module)));
                    Ok(Value::map(entries))
                }
                ("case", [subject, options]) => {
                    let value = self.expr(subject)?;
                    let body = self.case_body(&value, options)?;
                    self.expr(body)
                }
                ("cond", [options]) => {
                    let body = self.cond_body(options)?;
                    self.expr(body)
                }
                ("try", [options]) => self.try_form(options),
                ("with", args) => self.with_form(args),
                ("for", args) => self.comprehension(args),
                ("<<>>", segments) => self.bitstring(segments),
                ("fn", clauses) => self.closure(clauses),
                ("super", args) => {
                    let Some(Term::Tuple(target)) = keyword(meta, "super") else {
                        return unsupported("a super call without a target");
                    };
                    let [Term::Atom(kind), Term::Atom(name)] = target.as_slice() else {
                        return unsupported("a malformed super target");
                    };
                    if keyword(meta, "default").is_some() {
                        return unsupported("a default outside a forwarding clause");
                    }
                    let args = self.all(args)?;
                    self.program.call_previous(&self.module, kind, name, args)
                }
                ("&", [capture]) => self.capture(capture),
                (name, _) if NOT_YET.contains(&name) => {
                    unsupported(format!("{name}, a form the evaluator does not run yet"))
                }
                (name, args) => {
                    let args = self.all(args)?;
                    let module = self.module.clone();
                    self.call(&module, name, args, true)
                }
            };
        }
        let Some(args) = list(args) else {
            return unsupported("a call whose arguments are not a list");
        };
        let Some((dot, _, dot_args)) = triple(head) else {
            return unsupported("a call of a callee that is not a dot");
        };
        if atom(dot) != Some(".") {
            return unsupported("a call of a callee that is not a dot");
        }
        match list(dot_args) {
            Some([function]) => {
                let function = self.expr(function)?;
                let args = self.all(args)?;
                self.apply(function, args)
            }
            Some([receiver, Term::Atom(function)]) => {
                let receiver = self.expr(receiver)?;
                let no_parens =
                    matches!(keyword(meta, "no_parens"), Some(Term::Atom(flag)) if flag == "true");
                match receiver {
                    Value::Atom(module)
                        if module == "erlang"
                            && (function == "andalso" || function == "orelse") =>
                    {
                        self.short_circuit(function == "andalso", args)
                    }
                    Value::Atom(module) => {
                        let args = self.all(args)?;
                        self.call(&module, function, args, false)
                    }
                    Value::Map(entries) if no_parens && args.is_empty() => {
                        let key = Value::atom(function);
                        match get(&entries, &key) {
                            Some(value) => Ok(value.clone()),
                            None => error(Value::tuple(vec![
                                Value::atom("badkey"),
                                key,
                                Value::Map(entries),
                            ])),
                        }
                    }
                    other if no_parens && args.is_empty() => error_with("badmap", other),
                    _ => unsupported("a remote call whose receiver is not a module"),
                }
            }
            _ => unsupported("a dot of another shape"),
        }
    }

    /// `:erlang.andalso` and `:erlang.orelse`, Kernel's `and` and `or` in
    /// guards: the right side runs only when the left does not decide, and
    /// is the result as it is; a left side that is not a boolean raises
    /// `{badarg, left}`. (Outside guards, Kernel's `and` and `or` expand to
    /// a `case` that raises `{badbool, and, left}` itself.)
    fn short_circuit(&mut self, and: bool, args: &[Term]) -> Evaluated<Value> {
        let [left, right] = args else {
            return unsupported("a short-circuit operator of other than two operands");
        };
        let left = self.expr(left)?;
        match left.as_boolean() {
            Some(decided) if decided != and => Ok(left),
            Some(_) => self.expr(right),
            None => error_with("badarg", left),
        }
    }

    fn variable(&self, name: &str, meta: &Term) -> Evaluated<Value> {
        // `__CALLER__`, which expansion leaves in a macro's body.
        if name == "__CALLER__" {
            return self.program.caller();
        }
        let Some(version) = version(meta) else {
            return unsupported(format!(
                "the variable {name}, which expansion did not number"
            ));
        };
        match self.bindings.get(&(name.to_owned(), version)) {
            Some(value) => Ok(value.clone()),
            None => unsupported(format!("the variable {name}, read before it is bound")),
        }
    }

    /// `%{k => v}`, or `%{map | k => v}`, which only updates keys the map
    /// has.
    fn map(&mut self, pairs: &[Term]) -> Evaluated<Value> {
        if let [update] = pairs
            && let Some((bar, _, operands)) = triple(update)
            && atom(bar) == Some("|")
        {
            let Some([map, updates]) = list(operands) else {
                return unsupported("a map update of another shape");
            };
            let map = self.expr(map)?;
            let updates = self.pairs(list(updates).unwrap_or_default())?;
            let Value::Map(mut entries) = map else {
                return error_with("badmap", map);
            };
            for (key, value) in updates {
                if get(&entries, &key).is_none() {
                    return error_with("badkey", key);
                }
                put(&mut entries, key, value);
            }
            return Ok(Value::Map(entries));
        }
        Ok(Value::map(self.pairs(pairs)?))
    }

    fn pairs(&mut self, pairs: &[Term]) -> Evaluated<Vec<(Value, Value)>> {
        pairs
            .iter()
            .map(|pair| match pair {
                Term::Tuple(items) if items.len() == 2 => {
                    Ok((self.expr(&items[0])?, self.expr(&items[1])?))
                }
                _ => unsupported("a map pair of another shape"),
            })
            .collect()
    }

    /// `case`: the first clause whose pattern matches and whose guard
    /// holds; none raises `{case_clause, value}`.
    fn case_body<'t>(&mut self, value: &Value, options: &'t Term) -> Evaluated<&'t Term> {
        for clause in clauses(options)? {
            let Some((left, body)) = arrow(clause) else {
                return unsupported("a case clause of another shape");
            };
            let (patterns, guard) = head(left);
            let [pattern] = patterns else {
                return unsupported("a case clause of other than one pattern");
            };
            // A clause whose guard fails leaves what its pattern bound:
            // expansion gives each clause's variables versions of their
            // own, which no other code reads.
            if self.match_pattern(pattern, value)? && self.guard(guard)? {
                return Ok(body);
            }
        }
        error_with("case_clause", value.clone())
    }

    /// `cond`: the body of the first condition neither `nil` nor `false`;
    /// none raises `cond_clause`.
    fn cond_body<'t>(&mut self, options: &'t Term) -> Evaluated<&'t Term> {
        for clause in clauses(options)? {
            let Some(([condition], body)) = arrow(clause) else {
                return unsupported("a cond clause of another shape");
            };
            if self.expr(condition)?.is_truthy() {
                return Ok(body);
            }
        }
        error(Value::atom("cond_clause"))
    }

    fn closure(&mut self, clauses: &[Term]) -> Evaluated<Value> {
        let Some((left, _)) = clauses.first().and_then(arrow) else {
            return unsupported("a fn without clauses");
        };
        let arity = head(left).0.len();
        Ok(Value::Fun(Rc::new(Fun::Closure {
            clauses: clauses.to_vec(),
            arity,
            bindings: self.bindings.clone(),
            module: self.module.clone(),
        })))
    }

    /// `&Module.function/arity` and `&function/arity`.
    fn capture(&mut self, capture: &Term) -> Evaluated<Value> {
        let Some((slash, _, operands)) = triple(capture) else {
            return unsupported("a capture of another shape");
        };
        let (
            Some("/"),
            Some(
                [
                    callee,
                    Term::Integer(exnative_syntax::term::Integer::Small(arity)),
                ],
            ),
        ) = (atom(slash), list(operands))
        else {
            return unsupported("a capture of another shape");
        };
        let arity =
            usize::try_from(*arity).map_err(|_| Stop::Unsupported("a negative arity".into()))?;
        let (module, function, local) = match triple(callee) {
            Some((Term::Atom(function), _, _)) => (self.module.clone(), function.clone(), true),
            Some((dot, _, _)) => {
                match triple(dot).map(|(name, _, args)| (atom(name), list(args))) {
                    Some((Some("."), Some([receiver, Term::Atom(function)]))) => {
                        match self.expr(receiver)? {
                            Value::Atom(module) => (module, function.clone(), false),
                            _ => {
                                return unsupported(
                                    "a capture of a function of a value that is not a module",
                                );
                            }
                        }
                    }
                    _ => return unsupported("a capture of another shape"),
                }
            }
            None => return unsupported("a capture of another shape"),
        };
        Ok(Value::Fun(Rc::new(Fun::Named {
            module,
            function,
            arity,
            local,
        })))
    }

    /// Whether a guard holds: one raising is false, and only `true` holds.
    /// `when` joins alternatives, any of which holding is enough.
    pub(crate) fn guard(&mut self, guard: Option<&Term>) -> Evaluated<bool> {
        let Some(guard) = guard else {
            return Ok(true);
        };
        if let Some((name, _, args)) = triple(guard)
            && atom(name) == Some("when")
            && let Some([left, right]) = list(args)
        {
            return Ok(self.guard(Some(left))? || self.guard(Some(right))?);
        }
        match self.expr(guard) {
            Ok(value) => Ok(value.as_boolean() == Some(true)),
            Err(Stop::Raised { .. }) => Ok(false),
            Err(stop) => Err(stop),
        }
    }

    /// Whether any of a definition's guards holds.
    pub(crate) fn any_guard(&mut self, guards: &[Term]) -> Evaluated<bool> {
        for guard in guards {
            if self.guard(Some(guard))? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// `module.function(args)`: `:erlang`'s functions natively, a loaded
    /// module's by its definitions.
    /// A call from this module's code (`local`) or a remote one.
    fn call(
        &self,
        module: &str,
        function: &str,
        args: Vec<Value>,
        local: bool,
    ) -> Evaluated<Value> {
        if module == "erlang" && function == "apply" {
            // apply/3 always performs a remote call, including when
            // __MODULE__ names this module. Private helpers stay private.
            return match args.as_slice() {
                [
                    Value::Atom(target),
                    Value::Atom(name),
                    Value::List { items, tail: None },
                ] => self.call(target, name, items.clone(), false),
                [fun, Value::List { items, tail: None }] => self.apply(fun.clone(), items.clone()),
                [_, _] | [_, _, _] => error(Value::atom("badarg")),
                _ => unsupported("apply outside arities 2 and 3"),
            };
        }
        if module == "binary" {
            match (function, args.as_slice()) {
                ("copy", _) => return erlang::copy(args),
                ("compile_pattern", [pattern]) => return crate::binary_pattern::compile(pattern),
                ("match", [Value::Binary(bytes), Value::Binary(needle)]) if needle.len() == 1 => {
                    return Ok(match bytes.iter().position(|byte| *byte == needle[0]) {
                        Some(at) => Value::tuple(vec![Value::Int(at as i64), Value::Int(1)]),
                        None => Value::atom("nomatch"),
                    });
                }
                ("matches", [subject, pattern]) => {
                    return crate::binary_pattern::matches(subject, pattern);
                }
                _ => {}
            }
        }
        if module == "erlang" {
            if let Some(result) = self.program.host_call(module, function, &args) {
                return result;
            }
            if let Some(result) = self.builtin(module, function, &args) {
                return result;
            }
            return erlang::call(function, args);
        }
        // Kernel's functions the evaluator runs natively, but for those
        // of ExNative's own Kernel, loaded as the module, which its
        // macros call.
        if module == "Elixir.Kernel" && !self.program.defines(module, function, args.len()) {
            if let Some(result) = self.program.host_call(module, function, &args) {
                return result;
            }
            if matches!(function, "struct!" | "struct") && matches!(args.len(), 1 | 2) {
                return self.build_struct(function == "struct!", args);
            }
            return kernel::call(function, args);
        }
        // A loaded protocol payload may lack the generated dispatcher.
        if !local
            && module == "Elixir.Enumerable"
            && function == "impl_for"
            && let [value] = args.as_slice()
            && !self.program.defines(module, function, 1)
        {
            return crate::comprehensions::enumerable_impl(value);
        }
        if !self.program.has(module)
            && let Some(result) = self.builtin(module, function, &args)
        {
            return result;
        }
        if module == "Elixir.Enum"
            && function == "to_list"
            && args.len() == 1
            && !self.program.has(module)
        {
            let mut args = args;
            return Ok(Value::list(
                crate::comprehensions::elements(args.remove(0))?.collect(),
            ));
        }
        if module == "lists" {
            return self.lists(function, args);
        }
        if module == "maps" {
            return self.maps(function, args);
        }
        if module == "elixir_quote" {
            return quote::call(function, args);
        }
        // Keyword's functions macros call, natively, unless the program
        // loaded a Keyword of its own.
        if module == "Elixir.Keyword" && !self.program.has(module) {
            return keyword::call(function, &args);
        }
        if let Some(answer) = self.program.host_call(module, function, &args) {
            return answer;
        }
        if self.program.has(module) {
            return self.program.call(module, function, args, local);
        }
        unsupported(format!(
            "a call to {module}.{function}/{}, a module not loaded",
            args.len()
        ))
    }

    /// A function value applied to `args`.
    pub(crate) fn apply(&self, function: Value, args: Vec<Value>) -> Evaluated<Value> {
        let Value::Fun(fun) = &function else {
            return error_with("badfun", function);
        };
        if fun.arity() != args.len() {
            return error_with(
                "badarity",
                Value::tuple(vec![function.clone(), Value::list(args)]),
            );
        }
        match fun.as_ref() {
            Fun::Named {
                module,
                function,
                local,
                ..
            } => self.call(module, function, args, *local),
            Fun::Closure {
                clauses,
                bindings,
                module,
                ..
            } => {
                for clause in clauses {
                    let Some((left, body)) = arrow(clause) else {
                        return unsupported("a fn clause of another shape");
                    };
                    let (patterns, guard) = head(left);
                    let mut frame = Frame::new(self.program, module, bindings.clone());
                    if frame.match_all(patterns, &args)? && frame.guard(guard)? {
                        return frame.expr(body);
                    }
                }
                error(Value::atom("function_clause"))
            }
        }
    }
}

/// The clauses of `[do: clauses]`.
fn clauses(options: &Term) -> Evaluated<&[Term]> {
    keyword(options, "do")
        .and_then(list)
        .ok_or_else(|| Stop::Unsupported("clauses of another shape".into()))
}

/// A literal: what the evaluator represents of it.
fn literal(term: &Term) -> Evaluated<Value> {
    Value::from_term(term)
        .ok_or_else(|| Stop::Unsupported("an integer beyond 64 bits or a bitstring".into()))
}

#[cfg(test)]
mod tests;
