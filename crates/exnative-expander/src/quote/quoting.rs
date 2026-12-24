// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2021 The Elixir Team
// SPDX-FileCopyrightText: 2012 Plataformatec
//
// Adapted into Rust by ExNative from the Erlang code of Elixir's
// lib/elixir/src/elixir_quote.erl (quote/2, do_quote/2 and its helpers,
// meta/2, annotate/2 and has_unquotes/1).

//! The code that builds a quoted form, as `elixir_quote:quote/2` writes
//! it for `quote`: each node becomes `{:{}, [], [name, meta, args]}`, its
//! metadata without the column and with the line the options ask for,
//! variables take the quote's context, calls the imports they saw and
//! aliases what they named, and `unquote` and `unquote_splicing` become
//! calls to `:elixir_quote` that check the code they put in.

use exnative_syntax::term::Term;

use super::hygiene::{alias_annotation, find_import, find_imports, trace_imports};
use super::{Line, brace};
use crate::meta::{self, atom, list, triple};
use crate::state::Env;
use crate::{Expanded, unsupported};

/// The `#elixir_quote{}` record of a quote, `op` `quote`, whose alias and
/// import hygiene is the environment the quote expands in.
#[derive(Clone, Debug)]
pub(crate) struct Quote {
    pub(crate) line: Line,
    pub(crate) file: Option<String>,
    pub(crate) context: String,
    pub(crate) unquote: bool,
    pub(crate) generated: bool,
}

/// The names `annotate/2` treats as definitions: `?defs(Kind)`.
const DEFS: &[&str] = &["def", "defp", "defmacro", "defmacrop", "@"];
/// `?lexical(Kind)`.
const LEXICAL: &[&str] = &["import", "alias", "require"];

impl Quote {
    /// `quote/2`.
    pub(crate) fn quote(&self, expr: &Term, e: &Env) -> Expanded<Term> {
        if self.unquote
            && let Some((Term::Atom(name), _, args)) = triple(expr)
            && name == "unquote_splicing"
            && list(args).is_some_and(|args| args.len() == 1)
        {
            return unsupported("unquote_splicing alone in quote, which raises");
        }
        self.term(expr, e)
    }

    /// `do_quote/2`.
    fn term(&self, expr: &Term, e: &Env) -> Expanded<Term> {
        if let Some((head, node_meta, rest)) = triple(expr)
            && list(node_meta).is_some()
        {
            return self.node(expr, head, node_meta, rest, e);
        }
        match expr {
            Term::Tuple(pair) if pair.len() == 2 => {
                let splices = |item: &Term| {
                    matches!(item, Term::Tuple(items)
                        if items.first().and_then(atom) == Some("unquote_splicing"))
                };
                if self.unquote && (splices(&pair[0]) || splices(&pair[1])) {
                    let built = Term::call(
                        Term::atom("{}"),
                        Term::list(vec![]),
                        Term::list(pair.clone()),
                    );
                    return self.term(&built, e);
                }
                Ok(Term::tuple(vec![
                    self.term(&pair[0], e)?,
                    self.term(&pair[1], e)?,
                ]))
            }
            Term::Tuple(items) if items.len() == 3 => {
                unsupported("a three-element tuple whose metadata is not a list in quote")
            }
            Term::List { items, tail } if items.is_empty() && tail.is_none() => Ok(expr.clone()),
            Term::List { items, tail: None } if !self.unquote => self.simple_list(items, None, e),
            Term::List {
                items,
                tail: Some(tail),
            } if !self.unquote => self.simple_list(items, Some(tail), e),
            Term::List { items, tail: None } => {
                let reversed: Vec<Term> = items.iter().rev().cloned().collect();
                self.tail(&reversed, e)
            }
            Term::List { .. } => unsupported("an improper list in quote"),
            other => Ok(other.clone()),
        }
    }

    /// The clauses of `do_quote/2` for a node, `{head, meta, rest}`.
    fn node(
        &self,
        expr: &Term,
        head: &Term,
        node_meta: &Term,
        rest: &Term,
        e: &Env,
    ) -> Expanded<Term> {
        let name = atom(head);
        let args = list(rest);
        match (name, args) {
            (Some("quote"), Some([arg])) => {
                let arg = self.without_unquote().term(arg, e)?;
                let node_meta = keystore(node_meta, "context", Term::atom(&self.context));
                return Ok(brace(vec![
                    Term::atom("quote"),
                    self.meta(&node_meta),
                    Term::list(vec![arg]),
                ]));
            }
            (Some("quote"), Some([opts, arg])) => {
                let opts = self.term(opts, e)?;
                let arg = self.without_unquote().term(arg, e)?;
                let node_meta = keystore(node_meta, "context", Term::atom(&self.context));
                return Ok(brace(vec![
                    Term::atom("quote"),
                    self.meta(&node_meta),
                    Term::list(vec![opts, arg]),
                ]));
            }
            (Some("unquote"), Some([unquoted])) if self.unquote => {
                return Ok(runtime(node_meta, "unquote", vec![unquoted.clone()]));
            }
            (Some("__aliases__"), Some(parts))
                if parts
                    .first()
                    .and_then(atom)
                    .is_some_and(|first| first != "Elixir") =>
            {
                let annotation = alias_annotation(node_meta, parts, e)?;
                let alias_meta = keystore(&meta::delete(node_meta, "counter"), "alias", annotation);
                return self.tuple(head, &alias_meta, rest, e);
            }
            (Some(var), None) if rest == &Term::atom("nil") => {
                let import_meta = self.import_meta(node_meta, var, 0, e)?;
                return Ok(brace(vec![
                    Term::atom(var),
                    self.meta(&import_meta),
                    Term::atom(&self.context),
                ]));
            }
            _ => {}
        }
        // `{{{'.', Meta, [Left, unquote]}, _, [Expr]}, _, Args}` and
        // `{{'.', Meta, [Left, unquote]}, _, [Expr]}`.
        if self.unquote {
            if let Some((inner, _, inner_args)) = triple(head)
                && let Some((dot_meta, left)) = unquote_dot(inner)
                && let Some([unquoted]) = list(inner_args)
            {
                return self.dot(left, dot_meta, unquoted, rest, e);
            }
            if let Some((dot_meta, left)) = unquote_dot(head)
                && let Some([unquoted]) = args
            {
                return self.dot(left, dot_meta, unquoted, &Term::atom("nil"), e);
            }
        }
        if let (Some("&"), Some([capture])) = (name, args) {
            {
                if let Some((Term::Atom(slash), _, slash_args)) = triple(capture)
                    && slash == "/"
                    && let Some([target, Term::Integer(arity)]) = list(slash_args)
                    && let Some((Term::Atom(function), _, Term::Atom(_))) = triple(target)
                    && let exnative_syntax::term::Integer::Small(arity) = arity
                {
                    let capture_meta = match find_import(node_meta, function, *arity as usize, e)? {
                        Some(receiver) => {
                            let imports = Term::list(vec![Term::tuple(vec![
                                Term::int(*arity),
                                Term::atom(&receiver),
                            ])]);
                            keystore(
                                &keystore(node_meta, "imports", imports),
                                "context",
                                Term::atom(&self.context),
                            )
                        }
                        None => node_meta.clone(),
                    };
                    return self.tuple(head, &capture_meta, rest, e);
                }
            }
        }
        if let Some(name) = name
            && (args.is_some() || matches!(rest, Term::Atom(_)))
        {
            let arity = args.map_or(0, <[Term]>::len);
            let import_meta = self.import_meta(node_meta, name, arity, e)?;
            let annotated = annotate(
                &Term::call(head.clone(), import_meta, rest.clone()),
                &self.context,
            );
            let Some((head, node_meta, rest)) = triple(&annotated) else {
                unreachable!("annotate keeps a node a node")
            };
            return self.tuple(head, node_meta, rest, e);
        }
        let annotated = annotate(expr, &self.context);
        let Some((head, node_meta, rest)) = triple(&annotated) else {
            unreachable!("annotate keeps a node a node")
        };
        self.tuple(head, node_meta, rest, e)
    }

    fn without_unquote(&self) -> Quote {
        Quote {
            unquote: false,
            ..self.clone()
        }
    }

    /// `do_quote_tuple/4`.
    fn tuple(&self, head: &Term, node_meta: &Term, rest: &Term, e: &Env) -> Expanded<Term> {
        Ok(brace(vec![
            self.term(head, e)?,
            self.meta(node_meta),
            self.term(rest, e)?,
        ]))
    }

    /// `do_quote_call/5`: `left.unquote(expr)(args)`, a call to
    /// `:elixir_quote.dot/5`.
    fn dot(
        &self,
        left: &Term,
        dot_meta: &Term,
        unquoted: &Term,
        args: &Term,
        e: &Env,
    ) -> Expanded<Term> {
        let unquote = Term::call(
            Term::atom("unquote"),
            dot_meta.clone(),
            Term::list(vec![unquoted.clone()]),
        );
        let mut all = vec![self.meta(dot_meta)];
        for item in [left, &unquote, args, &Term::atom(&self.context)] {
            all.push(self.term(item, e)?);
        }
        Ok(runtime(dot_meta, "dot", all))
    }

    /// `do_quote_simple_list/3`, from a list's first item.
    fn simple_list(&self, items: &[Term], tail: Option<&Term>, e: &Env) -> Expanded<Term> {
        let mut quoted = items
            .iter()
            .map(|item| self.term(item, e))
            .collect::<Expanded<Vec<_>>>()?;
        if let Some(tail) = tail {
            let last = quoted.pop().unwrap_or_else(|| Term::list(vec![]));
            quoted.push(Term::call(
                Term::atom("|"),
                Term::list(vec![]),
                Term::list(vec![last, self.term(tail, e)?]),
            ));
        }
        Ok(Term::list(quoted))
    }

    /// `do_quote_tail/2`, over a list's items reversed.
    fn tail(&self, reversed: &[Term], e: &Env) -> Expanded<Term> {
        if let Some((first, rest)) = reversed.split_first()
            && let Some((Term::Atom(bar), bar_meta, bar_args)) = triple(first)
            && bar == "|"
            && let Some([left, right]) = list(bar_args)
            && let Some((Term::Atom(splice), _, splice_args)) = triple(left)
            && splice == "unquote_splicing"
            && let Some([spliced]) = list(splice_args)
        {
            let tail = self.splice(rest, e)?;
            let right = self.term(right, e)?;
            return Ok(runtime(
                bar_meta,
                "tail_list",
                vec![spliced.clone(), right, tail],
            ));
        }
        self.splice(reversed, e)
    }

    /// `do_quote_splice/4`, over a list's items reversed: the items between
    /// splices quoted, each splice a call to `:elixir_quote.list/2` that
    /// puts its list before what follows it.
    fn splice(&self, reversed: &[Term], e: &Env) -> Expanded<Term> {
        let mut buffer: Vec<Term> = Vec::new();
        let mut acc = Term::list(vec![]);
        for item in reversed {
            if let Some((Term::Atom(splice), splice_meta, splice_args)) = triple(item)
                && splice == "unquote_splicing"
                && let Some([spliced]) = list(splice_args)
            {
                let rest = concat_lists(std::mem::take(&mut buffer), acc);
                acc = runtime(splice_meta, "list", vec![spliced.clone(), rest]);
                continue;
            }
            buffer.insert(0, self.term(item, e)?);
        }
        Ok(concat_lists(buffer, acc))
    }

    /// `import_meta/5`: a call's or a variable's metadata with the imports
    /// of its name, or with `ambiguous_op`, which the call checks as it
    /// expands.
    fn import_meta(&self, node_meta: &Term, name: &str, arity: usize, e: &Env) -> Expanded<Term> {
        if meta::get(node_meta, "imports").is_none() {
            let imports = find_imports(name, e)?;
            if !imports.is_empty() {
                trace_imports(&imports, name, e);
                let imports = Term::list(
                    imports
                        .iter()
                        .map(|(arity, module)| {
                            Term::tuple(vec![Term::int(*arity as i64), Term::atom(module)])
                        })
                        .collect(),
                );
                let with_context = keystore(node_meta, "context", Term::atom(&self.context));
                return Ok(keystore(&with_context, "imports", imports));
            }
        }
        if arity == 1 && meta::get(node_meta, "ambiguous_op").and_then(atom) == Some("nil") {
            return Ok(keystore(
                node_meta,
                "ambiguous_op",
                Term::atom(&self.context),
            ));
        }
        Ok(node_meta.clone())
    }

    /// `meta/2` for a quote: the column dropped, the line kept, dropped or
    /// set, or kept with the file as `keep`, and `generated` added.
    fn meta(&self, node_meta: &Term) -> Term {
        let node_meta = meta::delete(node_meta, "column");
        let kept = match (&self.file, &self.line) {
            (None, Line::Keep) => node_meta,
            (None, Line::Drop) => meta::delete(&node_meta, "line"),
            (None, Line::At(line)) => keystore(&node_meta, "line", Term::int(*line)),
            (None, Line::Expr(expr)) => keystore(&node_meta, "line", expr.clone()),
            (Some(file), line) => {
                let at = match line {
                    Line::Keep => meta::get(&node_meta, "line")
                        .cloned()
                        .unwrap_or(Term::int(0)),
                    Line::Drop => Term::int(0),
                    Line::At(line) => Term::int(*line),
                    Line::Expr(expr) => expr.clone(),
                };
                let keep = Term::tuple(vec![Term::binary(file), at]);
                meta::prepend(&meta::delete(&node_meta, "line"), "keep", keep)
            }
        };
        if self.generated {
            meta::prepend(&kept, "generated", Term::atom("true"))
        } else {
            kept
        }
    }
}

/// `{{'.', Meta, [?MODULE, Fun]}, Meta, Args}`: a call to `:elixir_quote`.
fn runtime(call_meta: &Term, function: &str, args: Vec<Term>) -> Term {
    let dot = Term::call(
        Term::atom("."),
        call_meta.clone(),
        Term::list(vec![Term::atom("elixir_quote"), Term::atom(function)]),
    );
    Term::call(dot, call_meta.clone(), Term::list(args))
}

/// `do_list_concat/2`: the quoted items before what follows them.
fn concat_lists(buffer: Vec<Term>, acc: Term) -> Term {
    let acc_empty = matches!(&acc, Term::List { items, tail: None } if items.is_empty());
    if acc_empty {
        return Term::list(buffer);
    }
    if buffer.is_empty() {
        return acc;
    }
    let dot = Term::call(
        Term::atom("."),
        Term::list(vec![]),
        Term::list(vec![Term::atom("erlang"), Term::atom("++")]),
    );
    Term::call(
        dot,
        Term::list(vec![]),
        Term::list(vec![Term::list(buffer), acc]),
    )
}

/// `{'.', Meta, [Left, unquote]}`: the metadata and the left side.
fn unquote_dot(term: &Term) -> Option<(&Term, &Term)> {
    match triple(term) {
        Some((Term::Atom(dot), dot_meta, args)) if dot == "." && list(dot_meta).is_some() => {
            match list(args) {
                Some([left, Term::Atom(right)]) if right == "unquote" => Some((dot_meta, left)),
                _ => None,
            }
        }
        _ => None,
    }
}

/// `lists:keystore/4` as `keystore/3` uses it: the pair for `key`
/// replaced where it is, or added at the end.
fn keystore(node_meta: &Term, key: &str, value: Term) -> Term {
    let mut items = list(node_meta).unwrap_or_default().to_vec();
    let pair = Term::tuple(vec![Term::atom(key), value]);
    match items.iter().position(
        |item| matches!(item, Term::Tuple(pair) if !pair.is_empty() && atom(&pair[0]) == Some(key)),
    ) {
        Some(at) => items[at] = pair,
        None => items.push(pair),
    }
    Term::list(items)
}

/// `annotate/2`: a definition's head, and a directive, take the quote's
/// context.
fn annotate(tree: &Term, context: &str) -> Term {
    let Some((head, node_meta, rest)) = triple(tree) else {
        return tree.clone();
    };
    let defines = match atom(head) {
        Some(name) => DEFS.contains(&name),
        None => match triple(head) {
            Some((Term::Atom(dot), _, args)) if dot == "." => {
                matches!(list(args), Some([_, Term::Atom(def)]) if DEFS.contains(&def.as_str()))
            }
            _ => false,
        },
    };
    match list(rest) {
        Some([first, others @ ..]) if defines => {
            let mut args = vec![annotate_def(first, context)];
            args.extend(others.iter().cloned());
            Term::call(head.clone(), node_meta.clone(), Term::list(args))
        }
        Some([_, ..]) if atom(head).is_some_and(|name| LEXICAL.contains(&name)) => {
            let node_meta = keystore(
                &meta::delete(node_meta, "counter"),
                "context",
                Term::atom(context),
            );
            Term::call(head.clone(), node_meta, rest.clone())
        }
        _ => tree.clone(),
    }
}

/// `annotate_def/2`.
fn annotate_def(def: &Term, context: &str) -> Term {
    match triple(def) {
        Some((Term::Atom(when), when_meta, args)) if when == "when" => match list(args) {
            Some([left, right]) => Term::call(
                Term::atom("when"),
                when_meta.clone(),
                Term::list(vec![annotate_def(left, context), right.clone()]),
            ),
            _ => def.clone(),
        },
        Some((head, def_meta, args)) => Term::call(
            head.clone(),
            keystore(def_meta, "context", Term::atom(context)),
            args.clone(),
        ),
        None => def.clone(),
    }
}

/// `has_unquotes/1`.
pub(crate) fn has_unquotes(ast: &Term) -> bool {
    unquotes(ast, 0)
}

fn unquotes(ast: &Term, level: usize) -> bool {
    if let Some((head, _, rest)) = triple(ast) {
        let args = list(rest);
        match (atom(head), args) {
            (Some("quote"), Some([child])) => return unquotes(child, level + 1),
            (Some("quote"), Some([opts, child])) => {
                return !disables_unquote(opts) && unquotes(child, level + 1);
            }
            (Some("unquote" | "unquote_splicing"), Some([child])) => {
                return level == 0 || unquotes(child, level - 1);
            }
            _ => {}
        }
        if unquote_dot(head).is_some() && matches!(args, Some([_])) {
            return true;
        }
        if atom(head).is_some() && matches!(rest, Term::Atom(_)) {
            return false;
        }
        if let Some(args) = args {
            return unquotes(head, level) || args.iter().any(|arg| unquotes(arg, level));
        }
    }
    match ast {
        Term::Tuple(pair) if pair.len() == 2 => {
            unquotes(&pair[0], level) || unquotes(&pair[1], level)
        }
        Term::List { items, .. } => items.iter().any(|item| unquotes(item, level)),
        _ => false,
    }
}

/// `disables_unquote/1`.
fn disables_unquote(opts: &Term) -> bool {
    list(opts).is_some_and(|items| {
        items.iter().any(|item| match item {
            Term::Tuple(pair) if pair.len() == 2 => match atom(&pair[0]) {
                Some("unquote") => atom(&pair[1]) == Some("false"),
                Some("bind_quoted") => true,
                _ => false,
            },
            _ => false,
        })
    })
}
