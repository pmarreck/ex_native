//! defimpl/2 and defimpl/3, from the public protocol contract and debug
//! information recorded for implementations of the standard protocols.

mod contract;
mod dispatch_body;
pub(crate) use contract::Contract;

use exnative_syntax::term::Term;

use super::{Declaration, do_block, module_name};
use crate::attributes::{Attributes, linify};
use crate::functions::{Definition, Definitions};
use crate::meta::{self, atom, list};
use crate::state::Env;
use crate::{Expanded, Stop, dispatch, lexical, unsupported};

pub(super) struct Implementation {
    protocol: Term,
    target: Term,
}

/// One implementation per target, defaulting to the enclosing module. Each module takes
/// the line of the macro call, without the column of either alias.
pub(super) fn declarations(meta: &Term, args: &[Term], e: &Env) -> Expanded<Vec<Declaration>> {
    let enclosing;
    let (protocol, target, body) = match args {
        [protocol, block] if do_block(block).is_some() => {
            let Some(module) = &e.module else {
                return unsupported("a top-level defimpl without a target");
            };
            enclosing = Term::atom(module);
            (protocol, &enclosing, do_block(block))
        }
        [_, options]
            if list(options).is_some_and(|opts| opts.len() == 1)
                && meta::get(options, "for").is_some() =>
        {
            return unsupported("defimpl without a do block");
        }
        [protocol, options] if list(options).is_some_and(|opts| opts.len() == 2) => {
            let Some(target) = meta::get(options, "for") else {
                return unsupported("defimpl without for");
            };
            (protocol, target, meta::get(options, "do"))
        }
        [protocol, options, block] if list(options).is_some_and(|opts| opts.len() == 1) => {
            let Some(target) = meta::get(options, "for") else {
                return unsupported("defimpl without for");
            };
            (protocol, target, do_block(block))
        }
        _ => return unsupported("defimpl with options other than for"),
    };
    let body = body.ok_or_else(|| Stop::Unsupported("defimpl without a do block".into()))?;
    let name = module_name(protocol, e)?;
    lexical::kernel_macro("defimpl", args.len(), e);
    let targets = list(target).unwrap_or_else(|| std::slice::from_ref(target));
    let body = linify(body, meta::line(meta));
    targets
        .iter()
        .map(|target| {
            let target = if matches!(meta::triple(target), Some((name, _, Term::Atom(_))) if atom(name) == Some("__MODULE__")) {
                Term::atom(e.module.as_deref().ok_or_else(|| Stop::Unsupported("a top-level defimpl for __MODULE__".into()))?)
            } else {
                Term::atom(&module_name(target, e)?)
            };
            let protocol = Term::atom(&name);
            let module = dispatch::concat(&[protocol.clone(), target.clone()])?;
            Ok(Declaration {
                meta: Term::keywords(vec![("line", Term::int(meta::line(meta)))]),
                module,
                body: body.clone(),
                implementation: Some(Implementation { protocol, target }),
            })
        })
        .collect()
}

impl Implementation {
    pub(super) fn validate(&self, e: &Env) -> Expanded<()> {
        let Some(name) = atom(&self.protocol) else {
            return unsupported("a computed protocol");
        };
        if matches!(
            name,
            "Elixir.String.Chars"
                | "Elixir.List.Chars"
                | "Elixir.Inspect"
                | "Elixir.Collectable"
                | "Elixir.Enumerable"
                | "Elixir.JSON.Encoder"
        ) || e.protocols.contains_key(name)
            || e.compiled
                .get(name)
                .is_some_and(|module| contract::attribute(module, "__protocol__").is_some())
        {
            return Ok(());
        }
        unsupported(format!("defimpl for unavailable protocol {name}"))
    }

    /// The two literal signatures of __impl__/1. Protocol supplies the
    /// line for the function types. Atom literals have no position.
    pub(super) fn signatures(&self, meta: &Term) -> Vec<Term> {
        let line = Term::int(meta::line(meta));
        let literal = |value| Term::tuple(vec![Term::atom("atom"), Term::int(0), value]);
        let ty = |name, args| {
            Term::tuple(vec![
                Term::atom("type"),
                line.clone(),
                Term::atom(name),
                Term::list(args),
            ])
        };
        let signature = |key, result| {
            let input = ty("product", vec![literal(Term::atom(key))]);
            ty("fun", vec![input, literal(result)])
        };
        vec![
            signature("for", self.target.clone()),
            signature("protocol", self.protocol.clone()),
        ]
    }

    /// The attributes available to functions in the implementation.
    pub(super) fn init(&self, attributes: &mut Attributes) {
        attributes.implicit("protocol", self.protocol.clone());
        attributes.implicit("for", self.target.clone());
    }

    /// The two entries Elixir persists in the module's debug information.
    pub(super) fn attributes(&self, mut persisted: Vec<Term>) -> Term {
        let info = Term::keywords(vec![
            ("protocol", self.protocol.clone()),
            ("for", self.target.clone()),
        ]);
        persisted.insert(
            0,
            Term::tuple(vec![Term::atom("behaviour"), self.protocol.clone()]),
        );
        persisted.push(Term::tuple(vec![Term::atom("__impl__"), info]));
        Term::list(persisted)
    }

    /// Protocol reflection exposes both the protocol and its target.
    /// Clauses are stored here in the order of the debug information.
    pub(super) fn define(&self, meta: &Term, definitions: &mut Definitions) -> Expanded<()> {
        let key = ("__impl__".to_owned(), 1);
        if definitions.stored.borrow().contains_key(&key) {
            return unsupported("an implementation defining its own __impl__/1");
        }
        let meta = Term::keywords(vec![
            ("line", Term::int(meta::line(meta))),
            ("context", Term::atom("Elixir.Protocol")),
        ]);
        let clause = |key, value: &Term| {
            Term::tuple(vec![
                meta.clone(),
                Term::list(vec![Term::atom(key)]),
                Term::list(vec![]),
                value.clone(),
            ])
        };
        let clauses = vec![
            clause("for", &self.target),
            clause("protocol", &self.protocol),
        ];
        definitions
            .stored
            .borrow_mut()
            .insert(key, Definition::generated("def", meta, clauses));
        Ok(())
    }
}

pub(super) fn implemented_protocol(payload: &Term) -> Option<&str> {
    meta::get(contract::attribute(payload, "__impl__")?, "protocol").and_then(atom)
}
