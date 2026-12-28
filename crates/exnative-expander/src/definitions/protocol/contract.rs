//! User-defined protocols. Register the public interface at its declaration,
//! then dispatch over the actual implementations in the source compilation.
use super::super::{ExpandedModule, compile, do_block, module_name};
use super::dispatch_body;
use crate::meta::{self, atom, list, triple};
use crate::state::Env;
use crate::{Expanded, Stop, lexical, unsupported};
use exnative_syntax::term::Term;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

#[derive(Debug)]
pub(crate) struct Contract {
    pub(in crate::definitions) name: String,
    pub(super) fallback: bool,
    pub(super) callbacks: BTreeSet<(String, usize)>,
    pub(super) meta: Term,
}

impl Contract {
    pub(in crate::definitions) fn read(meta: &Term, args: &[Term], e: &Env) -> Expanded<Self> {
        let [alias, options] = args else {
            return unsupported("a protocol without a body");
        };
        let name = module_name(alias, e)?;
        Self::parse(name, meta, options, e)
    }

    pub(in crate::definitions) fn read_nested(
        enclosing: &str,
        meta: &Term,
        args: &[Term],
        e: &Env,
    ) -> Expanded<(Self, Option<String>)> {
        let [alias, options] = args else {
            return unsupported("a nested protocol without a body");
        };
        let (name, short) = match triple(alias) {
            Some((head, _, parts))
                if atom(head) == Some("__aliases__")
                    && let Some([Term::Atom(part)]) = list(parts)
                    && part != "Elixir" =>
            {
                (format!("{enclosing}.{part}"), Some(part.clone()))
            }
            _ => (module_name(alias, e)?, None),
        };
        Ok((Self::parse(name, meta, options, e)?, short))
    }

    fn parse(name: String, meta: &Term, options: &Term, _e: &Env) -> Expanded<Self> {
        lexical::kernel_macro("defprotocol", 2, _e);
        let body =
            do_block(options).ok_or_else(|| Stop::Unsupported("a protocol without do".into()))?;
        let forms = match triple(body) {
            Some((Term::Atom(block), _, items)) if block == "__block__" => {
                list(items).unwrap_or_default()
            }
            _ => std::slice::from_ref(body),
        };
        let mut fallback = false;
        let mut callbacks = BTreeSet::new();
        for form in forms {
            let Some((Term::Atom(kind), _, args)) = triple(form) else {
                return unsupported("a computed protocol declaration");
            };
            let Some([item]) = list(args) else {
                return unsupported("a protocol declaration with a body");
            };
            let Some((Term::Atom(function), _, parameters)) = triple(item) else {
                return unsupported("a computed protocol head");
            };
            if kind == "@" && function == "fallback_to_any" {
                fallback = match list(parameters) {
                    Some([Term::Atom(value)]) if value == "true" || value == "false" => {
                        value == "true"
                    }
                    _ => return unsupported("a computed @fallback_to_any"),
                };
                continue;
            }
            if kind == "@"
                && matches!(
                    function.as_str(),
                    "moduledoc"
                        | "doc"
                        | "typedoc"
                        | "type"
                        | "typep"
                        | "opaque"
                        | "spec"
                        | "since"
                        | "deprecated"
                        | "dialyzer"
                )
            {
                continue;
            }
            let Some(params) = list(parameters) else {
                return unsupported("a protocol function without arguments");
            };
            if kind != "def"
                || params.is_empty()
                || params
                    .iter()
                    .any(|arg| !matches!(triple(arg), Some((Term::Atom(_), _, Term::Atom(_)))))
            {
                return unsupported("a protocol head without plain argument variables");
            }
            if params.len() == 1
                && matches!(function.as_str(), "impl_for" | "impl_for!" | "__protocol__")
                || !callbacks.insert((function.clone(), params.len()))
            {
                return unsupported(format!(
                    "duplicate protocol callback {function}/{}",
                    params.len()
                ));
            }
        }
        if callbacks.is_empty() {
            return unsupported("a protocol without callbacks");
        }
        Ok(Self {
            name,
            fallback,
            callbacks,
            meta: meta.clone(),
        })
    }

    pub(crate) fn build(
        self: &Rc<Self>,
        mut e: Env,
        compiled: &BTreeMap<String, Rc<Term>>,
    ) -> Expanded<ExpandedModule> {
        let mut targets = BTreeMap::new();
        for (module, payload) in compiled {
            let Some(info) = attribute(payload, "__impl__") else {
                continue;
            };
            if meta::get(info, "protocol").and_then(atom) != Some(&self.name) {
                continue;
            }
            let target = meta::get(info, "for").and_then(atom).ok_or_else(|| {
                Stop::Unsupported("a protocol implementation without a target".into())
            })?;
            // Dispatch uses the suffix of the implementation module.
            // Keep the original target atom in __impl__(:for).
            let target = target
                .strip_prefix("Elixir.")
                .or_else(|| target.strip_prefix('.'))
                .unwrap_or(target);
            if targets.insert(target, module.as_str()).is_some() {
                return unsupported(format!(
                    "duplicate implementation of {} for {target}",
                    self.name
                ));
            }
        }
        let body = dispatch_body::generate(self, &targets);
        e.errors = Rc::default();
        e.imported = Rc::default();
        e.line = meta::line(&self.meta);
        let mut module = compile(&self.meta, &self.name, body, None, e, &mut Vec::new())?;
        if let Ok(Term::Tuple(parts)) = &mut module.payload
            && let Term::Map(info) = &mut parts[1]
            && let Some((_, Term::List { items, .. })) = info
                .iter_mut()
                .find(|(key, _)| atom(key) == Some("attributes"))
        {
            items.push(Term::tuple(vec![
                Term::atom("behaviour"),
                Term::atom("Elixir.Protocol"),
            ]));
            items.push(Term::tuple(vec![
                Term::atom("__protocol__"),
                Term::keywords(vec![(
                    "fallback_to_any",
                    Term::atom(if self.fallback { "true" } else { "false" }),
                )]),
            ]));
        }
        module.protocol = Some(self.clone());
        Ok(module)
    }
}

pub(super) fn attribute<'a>(payload: &'a Term, name: &str) -> Option<&'a Term> {
    let (_, Term::Map(info), _) = triple(payload)? else {
        return None;
    };
    let (_, attrs) = info
        .iter()
        .find(|(key, _)| atom(key) == Some("attributes"))?;
    meta::get(attrs, name)
}
