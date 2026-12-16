//! Top-level defimpl/3, from the public protocol contract and debug
//! information recorded for implementations of the standard protocols.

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

/// A single implementation with an explicit target. The module takes
/// the line of the macro call, without the column of either alias.
pub(super) fn declaration(meta: &Term, args: &[Term], e: &Env) -> Expanded<Declaration> {
    let [protocol, options, block] = args else {
        return unsupported("defimpl without an explicit target and block");
    };
    let Some([Term::Tuple(option)]) = list(options) else {
        return unsupported("defimpl with options other than for");
    };
    let [key, target] = option.as_slice() else {
        return unsupported("a malformed defimpl option");
    };
    if atom(key) != Some("for") {
        return unsupported("defimpl without for");
    }
    let body =
        do_block(block).ok_or_else(|| Stop::Unsupported("defimpl without a do block".into()))?;
    let name = module_name(protocol, e)?;
    if !matches!(
        name.as_str(),
        "Elixir.String.Chars" | "Elixir.Collectable" | "Elixir.Enumerable"
    ) {
        return unsupported(format!("defimpl for protocol {name}"));
    }
    let target = Term::atom(&module_name(target, e)?);
    let protocol = Term::atom(&name);
    let module = dispatch::concat(&[protocol.clone(), target.clone()])?;
    lexical::kernel_macro("defimpl", 3, e);
    Ok(Declaration {
        meta: Term::keywords(vec![("line", Term::int(meta::line(meta)))]),
        module,
        body: linify(body, meta::line(meta)),
        implementation: Some(Implementation { protocol, target }),
    })
}

impl Implementation {
    /// The two literal signatures of __impl__/1. Protocol supplies the
    /// line for the function types. Atom literals have no position.
    pub(super) fn spec(&self, meta: &Term) -> Term {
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
        let key = Term::tuple(vec![Term::atom("__impl__"), Term::int(1)]);
        let alternatives = Term::list(vec![
            signature("for", self.target.clone()),
            signature("protocol", self.protocol.clone()),
        ]);
        Term::tuple(vec![
            Term::atom("attribute"),
            line,
            Term::atom("spec"),
            Term::tuple(vec![key, alternatives]),
        ])
    }

    /// The attributes available to functions in the implementation.
    pub(super) fn init(&self, attributes: &mut Attributes) {
        attributes.implicit("protocol", self.protocol.clone());
        attributes.implicit("for", self.target.clone());
    }

    /// The two entries Elixir persists in the module's debug information.
    pub(super) fn attributes(&self) -> Term {
        let info = Term::keywords(vec![
            ("protocol", self.protocol.clone()),
            ("for", self.target.clone()),
        ]);
        Term::keywords(vec![
            ("behaviour", self.protocol.clone()),
            ("__impl__", info),
        ])
    }

    /// Protocol reflection exposes both the protocol and its target.
    /// Clauses are stored here in the order of the debug information.
    pub(super) fn define(&self, meta: &Term, definitions: &mut Definitions) -> Expanded<()> {
        let key = ("__impl__".to_owned(), 1);
        if definitions.stored.contains_key(&key) {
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
            .insert(key, Definition::generated("def", meta, clauses));
        Ok(())
    }
}
